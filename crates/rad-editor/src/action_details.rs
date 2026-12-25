use crate::{
    Request,
    options::{ListState, fixed, parse_list},
    plugins::{FormDraft, PluginTexts},
    preferences::Language,
    session::Error,
};
use rad_plugin_contract::{ChoiceList, ChoiceOption, Definition, Field, FieldKind, MAX_CHOICES};
use serde_json::Value;
use std::{
    collections::{BTreeMap, VecDeque},
    time::{Duration, Instant},
};

const FRESH: Duration = Duration::from_secs(30);
const FRESH_EMPTY: Duration = Duration::from_secs(5);
const MAX_LISTS: usize = 64;

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Question {
    type_key: String,
    field: String,
    context: BTreeMap<String, String>,
}

impl Question {
    fn new<'a>(
        type_key: &str,
        definition: &Definition,
        index: usize,
        value: impl Fn(usize) -> Option<&'a str>,
    ) -> Option<Self> {
        let fields = &definition.schema.fields;
        let FieldKind::DynamicChoice { depends_on } = &fields[index].kind else {
            return None;
        };
        let mut context = BTreeMap::new();
        for dependency in depends_on {
            let at = fields.iter().position(|field| &field.id == dependency)?;
            match value(at) {
                Some(value) => {
                    context.insert(dependency.clone(), value.to_owned());
                }
                None if fields[at].required => return None,
                None => {}
            }
        }
        Some(Self {
            type_key: type_key.to_owned(),
            field: fields[index].id.clone(),
            context,
        })
    }
    fn request(&self) -> Request {
        Request::Options {
            id: None,
            type_key: Some(self.type_key.clone()),
            field: self.field.clone(),
            cursor: None,
            context: (!self.context.is_empty()).then(|| self.context.clone()),
        }
    }
    fn plugin(&self) -> Option<&str> {
        crate::plugins::plugin_id(&self.type_key)
    }
}

struct Names {
    asked: Instant,
    labels: BTreeMap<String, String>,
}

impl Names {
    fn fresh(&self) -> Duration {
        if self.labels.is_empty() {
            FRESH_EMPTY
        } else {
            FRESH
        }
    }
}

#[derive(Default)]
pub(crate) struct ActionDetails {
    lists: BTreeMap<Question, Names>,
    waiting: VecDeque<Question>,
    asking: Option<Question>,
    due: bool,
}

impl ActionDetails {
    pub(crate) fn opened(&mut self) {
        self.due = true;
        self.waiting.clear();
    }
    pub(crate) fn retry(&mut self) {
        self.lists.retain(|_, names| !names.labels.is_empty());
        self.opened();
    }
    pub(crate) fn due(&self) -> bool {
        self.due
    }
    pub(crate) fn show(&mut self, questions: Vec<Question>) {
        self.due = false;
        self.waiting.clear();
        for question in questions {
            let recent = self
                .lists
                .get(&question)
                .is_some_and(|names| names.asked.elapsed() < names.fresh());
            if !recent
                && self.asking.as_ref() != Some(&question)
                && !self.waiting.contains(&question)
            {
                self.waiting.push_back(question);
            }
        }
    }
    pub(crate) fn next(&mut self) -> Option<Request> {
        let question = self.waiting.pop_front()?;
        let request = question.request();
        self.asking = Some(question);
        Some(request)
    }
    pub(crate) fn accept(&mut self, answer: Result<Value, Error>) {
        let Some(question) = self.asking.take() else {
            return;
        };
        let list = match answer {
            Ok(data) => parse_list(&data, &question.field),
            Err(_) => {
                self.waiting
                    .retain(|waiting| waiting.plugin() != question.plugin());
                None
            }
        };
        match list {
            Some(ChoiceList::Available { options }) => self.remember(question, &options),
            _ => self.remember(question, &[]),
        }
    }
    pub(crate) fn learn(&mut self, type_key: &str, form: &FormDraft) {
        for index in 0..form.fields.len() {
            if let Some(ListState::Answered(ChoiceList::Available { options })) = form.list(index)
                && let Some(question) = Question::new(type_key, &form.definition, index, |at| {
                    fixed(&form.fields[at])
                })
            {
                self.remember(question, options);
            }
        }
    }
    fn remember(&mut self, question: Question, options: &[ChoiceOption]) {
        if !self.lists.contains_key(&question)
            && self.lists.len() >= MAX_LISTS
            && let Some(oldest) = self
                .lists
                .iter()
                .min_by_key(|(_, names)| names.asked)
                .map(|(question, _)| question.clone())
        {
            self.lists.remove(&oldest);
        }
        let asked = Instant::now();
        let names = self.lists.entry(question).or_insert_with(|| Names {
            asked,
            labels: BTreeMap::new(),
        });
        names.asked = asked;
        if names.labels.len() + options.len() > 2 * MAX_CHOICES {
            names.labels.clear();
        }
        names.labels.extend(
            options
                .iter()
                .filter(|option| option.label != option.value)
                .map(|option| (option.value.clone(), option.label.clone())),
        );
    }
    pub(crate) fn describe(
        &self,
        type_key: &str,
        texts: &PluginTexts,
        parameters: &Value,
        language: Language,
    ) -> String {
        let Some(definition) = readable(type_key, texts, parameters) else {
            return String::new();
        };
        let value = |index: usize| chosen(definition, parameters, index);
        let fields = &definition.schema.fields;
        let absent = |field: &Field| {
            !field.required && parameters["values"].get(field.id.as_str()).is_none()
        };
        let labels: Vec<_> = (0..fields.len())
            .filter_map(|index| match &fields[index].kind {
                FieldKind::Choice { options } => match value(index) {
                    Some(value) => options.iter().find(|option| option.value == value),
                    None if absent(&fields[index]) => options.first(),
                    None => None,
                }
                .map(|option| option.label.as_str()),
                FieldKind::DynamicChoice { .. } => self
                    .lists
                    .get(&Question::new(type_key, definition, index, value)?)?
                    .labels
                    .get(value(index)?)
                    .map(String::as_str),
                FieldKind::Boolean | FieldKind::Integer { .. } | FieldKind::Text { .. } => None,
            })
            .map(|label| texts.get(language, label))
            .collect();
        labels.join(" · ")
    }
}

pub(crate) fn questions(type_key: &str, texts: &PluginTexts, parameters: &Value) -> Vec<Question> {
    let Some(definition) = readable(type_key, texts, parameters) else {
        return Vec::new();
    };
    let value = |index: usize| chosen(definition, parameters, index);
    (0..definition.schema.fields.len())
        .filter(|&index| value(index).is_some())
        .filter_map(|index| Question::new(type_key, definition, index, value))
        .collect()
}

fn readable<'a>(
    type_key: &str,
    texts: &'a PluginTexts,
    parameters: &Value,
) -> Option<&'a Definition> {
    texts
        .action_definition(type_key)
        .filter(|definition| parameters["schema_version"] == definition.schema.version)
}

fn chosen<'a>(definition: &Definition, parameters: &'a Value, index: usize) -> Option<&'a str> {
    parameters["values"][definition.schema.fields[index].id.as_str()]
        .as_str()
        .filter(|value| !value.is_empty())
}
