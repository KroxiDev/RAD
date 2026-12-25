//! Declarative drafts over contract A. Unchanged and incompatible bytes are never published.
use crate::options::fixed;
use rad_plugin_contract::{Definition, Document, FieldKind, Parameters};
use serde_json::{Value, json};
#[derive(Clone)]
pub struct FormDraft {
    pub definition: Definition,
    pub original: Vec<u8>,
    pub fields: Vec<Option<String>>,
    pub dirty: bool,
    pub settings: bool,
    /// What the plugin calls its fields and options in other languages.
    pub texts: PluginTexts,
    fresh: bool,
    pub(crate) options: crate::options::OptionLists,
}
impl FormDraft {
    pub fn load(definition: Definition, original: Vec<u8>) -> Self {
        let params = serde_json::from_slice::<Parameters>(&original).ok();
        let fields: Vec<Option<String>> = definition
            .schema
            .fields
            .iter()
            .map(|f| {
                params.as_ref().and_then(|p| p.values.get(&f.id)).map(|v| {
                    v.as_str()
                        .map(str::to_owned)
                        .unwrap_or_else(|| v.to_string())
                })
            })
            .collect();
        let options = crate::options::OptionLists::new(&definition, fields.clone());
        Self {
            definition,
            original,
            fields,
            dirty: false,
            settings: false,
            texts: PluginTexts::default(),
            fresh: false,
            options,
        }
    }
    pub fn new(definition: Definition) -> Self {
        let original =
            serde_json::to_vec(&json!({"schema_version":definition.schema.version,"values":{}}))
                .expect("scalar JSON");
        let mut form = Self::load(definition, original);
        for (field, value) in form.definition.schema.fields.iter().zip(&mut form.fields) {
            if field.required {
                *value = Some(match &field.kind {
                    FieldKind::Boolean => "false".into(),
                    FieldKind::Choice { options } => {
                        options.first().map(|o| o.value.clone()).unwrap_or_default()
                    }
                    _ => String::new(),
                });
            }
        }
        form.fresh = true;
        form.dirty = true;
        form
    }
    pub fn set_texts(&mut self, key: &str, texts: PluginTexts) {
        if let Some(definition) = texts
            .action_definition(key)
            .filter(|d| d.schema == self.definition.schema)
        {
            self.definition.visual = definition.visual.clone();
        }
        self.texts = texts;
    }
    pub fn compatible(&self) -> bool {
        self.fresh
            || Document::new(&self.original)
                .and_then(|d| d.parameters(&self.definition))
                .is_ok()
    }
    pub(crate) fn displayed_value(&self, index: usize) -> Option<&str> {
        self.fields[index].as_deref().or_else(|| {
            let field = &self.definition.schema.fields[index];
            match &field.kind {
                FieldKind::Choice { options } if !field.required => {
                    options.first().map(|option| option.value.as_str())
                }
                _ => None,
            }
        })
    }
    pub(crate) fn restore_implicit_choices(&mut self, original: &rad_api::PluginParameters) {
        for (field, value) in self.definition.schema.fields.iter().zip(&mut self.fields) {
            if !original.values.contains_key(&field.id)
                && let FieldKind::Choice { options } = &field.kind
                && options
                    .first()
                    .is_some_and(|first| value.as_ref() == Some(&first.value))
            {
                *value = None;
            }
        }
    }
    pub fn set(&mut self, index: usize, value: Option<String>) {
        if let Some(field) = self.fields.get_mut(index) {
            if self.definition.schema.fields[index].required && value.is_none() {
                return;
            }
            let changed = fixed(field) != fixed(&value);
            *field = value;
            self.dirty = true;
            if changed {
                self.options.invalidate_dependents(&self.definition, index);
            }
        }
    }
    pub fn publish(&self) -> Result<Option<Value>, &'static str> {
        if !self.dirty {
            return Ok(None);
        }
        if !self.compatible() {
            return Err("incompatible_plugin");
        }
        let mut params: Parameters =
            serde_json::from_slice(&self.original).map_err(|_| "incompatible_plugin")?;
        for (field, input) in self.definition.schema.fields.iter().zip(&self.fields) {
            match input {
                None => {
                    params.values.remove(&field.id);
                }
                Some(text) => {
                    let value = match &field.kind {
                        FieldKind::Boolean => {
                            Value::Bool(text.parse::<bool>().map_err(|_| "invalid_parameters")?)
                        }
                        FieldKind::Integer { .. } => {
                            json!(text.parse::<i64>().map_err(|_| "invalid_parameters")?)
                        }
                        FieldKind::Text { .. }
                        | FieldKind::Choice { .. }
                        | FieldKind::DynamicChoice { .. } => Value::String(text.clone()),
                    };
                    params.values.insert(field.id.clone(), value);
                }
            }
        }
        params
            .validate(&self.definition)
            .map_err(|_| "invalid_parameters")?;
        serde_json::to_value(params)
            .map(Some)
            .map_err(|_| "invalid_parameters")
    }
}

use crate::{
    Request,
    session::{Error, Port, Session},
};
/// An update or reinstall that would replace where a plugin comes from: both origins, as
/// canonical GitHub addresses, so the user sees what changes before agreeing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceChange {
    pub registered: String,
    pub requested: String,
}
impl SourceChange {
    /// The confirmation owed before `requested` may replace `registered`; none when the
    /// plugin has no registered origin or both are the same repository (a tag is not an origin).
    /// An address that is not a GitHub repository is left to the runtime to refuse.
    pub fn between(registered: Option<&str>, requested: &str) -> Option<Self> {
        let registered = registered?;
        let (known, wanted) = (repository(registered)?, repository(requested)?);
        (known != wanted).then(|| Self {
            registered: registered.trim().to_owned(),
            requested: requested.trim().to_owned(),
        })
    }
    /// The two origins the runtime named in a `source_changed` refusal.
    pub fn from_details(details: &Value) -> Option<Self> {
        Some(Self {
            registered: details["registered"].as_str()?.to_owned(),
            requested: details["requested"].as_str()?.to_owned(),
        })
    }
}
fn repository(url: &str) -> Option<(String, String)> {
    let path = url.trim().strip_prefix("https://github.com/")?;
    let mut parts = path.split('/');
    let (owner, repository) = (parts.next()?, parts.next()?);
    let repository = repository.strip_suffix(".git").unwrap_or(repository);
    let valid = |part: &str| {
        !part.is_empty()
            && part
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
    };
    (valid(owner) && valid(repository))
        .then(|| (owner.to_ascii_lowercase(), repository.to_ascii_lowercase()))
}
/// The `plugin_admin` request for `operation`. A confirmed origin change adds the registered
/// origin the user saw, which the runtime checks against what it still has registered.
pub fn admin_request(
    operation: rad_api::PluginOperation,
    plugin_id: Option<String>,
    source: Option<String>,
    trusted: bool,
    confirmed: Option<&SourceChange>,
) -> Request {
    Request::PluginAdmin {
        operation,
        plugin_id,
        source,
        trusted: Some(trusted),
        replaces_source: confirmed.map(|change| change.registered.clone()),
    }
}
#[derive(Debug, Clone)]
pub struct CatalogEntry {
    pub type_key: String,
    pub label: String,
    pub visual: bool,
    pub ready: bool,
    pub gestures: Vec<rad_api::Gesture>,
    pub texts: PluginTexts,
}
impl CatalogEntry {
    pub fn linked_visual(&self) -> bool {
        self.visual
            && self.type_key.split_once('#').is_some_and(|(_, id)| {
                self.texts
                    .0
                    .as_ref()
                    .is_some_and(|m| m.actions.iter().any(|a| a.visual.as_deref() == Some(id)))
            })
    }
    pub(crate) fn is_indicator(&self) -> bool {
        self.visual && !self.linked_visual()
    }
    fn visual_definition(&self) -> Option<&Definition> {
        let (plugin, visual) = self.type_key.split_once('#')?;
        self.texts
            .0
            .as_ref()
            .filter(|m| m.id == plugin)?
            .visuals
            .iter()
            .find(|v| v.id == visual)
    }
    pub(crate) fn initial_indicator(&self) -> Option<rad_api::VisualSource> {
        let definition = self.visual_definition()?;
        if !self.ready
            || !self.is_indicator()
            || !definition.credential_slots.is_empty()
            || definition.schema.fields.iter().any(|field| field.required)
        {
            return None;
        }
        let value = FormDraft::new(definition.clone()).publish().ok()??;
        Some(rad_api::VisualSource {
            type_key: self.type_key.clone(),
            parameters: Some(serde_json::from_value(value).ok()?),
        })
    }
    pub(crate) fn indicator_form(
        &self,
        parameters: Option<&rad_api::PluginParameters>,
    ) -> Option<FormDraft> {
        let definition = self.visual_definition()?;
        if !self.ready
            || !definition.credential_slots.is_empty()
            || !definition
                .schema
                .fields
                .iter()
                .all(|f| matches!(f.kind, FieldKind::Choice { .. }))
        {
            return None;
        }
        let mut form = FormDraft::load(definition.clone(), serde_json::to_vec(parameters?).ok()?);
        form.set_texts(&self.type_key, self.texts.clone());
        form.compatible().then_some(form)
    }
    pub fn states(&self) -> &[rad_plugin_contract::VisualStateDefinition] {
        self.visual_definition()
            .map(|v| v.states.as_slice())
            .unwrap_or_default()
    }

    pub fn shown(&self, language: crate::preferences::Language) -> &str {
        self.texts.get(language, &self.label)
    }
}
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PluginTexts(Option<std::sync::Arc<rad_plugin_contract::Manifest>>);
impl PluginTexts {
    pub(crate) fn credential_slots(&self, plugin: &str) -> Vec<String> {
        self.0
            .as_ref()
            .filter(|manifest| manifest.id == plugin)
            .map(|manifest| {
                manifest
                    .credential_slots()
                    .into_iter()
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default()
    }
    pub(crate) fn action_definition(&self, key: &str) -> Option<&Definition> {
        let (plugin, action) = key.split_once(':')?;
        self.0
            .as_ref()
            .filter(|m| m.id == plugin)?
            .actions
            .iter()
            .find(|d| d.id == action)
    }
    pub fn binds_visual(&self, key: &str) -> bool {
        self.action_definition(key)
            .is_some_and(|d| d.visual.is_some())
    }
    pub fn bound_visual(&self, key: &str, parameters: &Value) -> Option<rad_api::VisualSource> {
        let (plugin, _) = key.split_once(':')?;
        let action = self.action_definition(key)?;
        serde_json::from_value::<Parameters>(parameters.clone())
            .ok()?
            .validate(action)
            .ok()?;
        let manifest = self.0.as_ref()?;
        let visual = action.visual.as_ref()?;
        let definition = manifest.visuals.iter().find(|v| &v.id == visual)?;
        let values = definition
            .schema
            .fields
            .iter()
            .filter_map(|field| {
                parameters["values"]
                    .get(&field.id)
                    .map(|v| (field.id.clone(), v.clone()))
            })
            .collect();
        Some(rad_api::VisualSource {
            type_key: format!("{plugin}#{visual}"),
            parameters: Some(rad_api::PluginParameters {
                schema_version: definition.schema.version,
                values,
            }),
        })
    }

    pub fn get<'a>(&'a self, language: crate::preferences::Language, text: &'a str) -> &'a str {
        match &self.0 {
            Some(manifest) => manifest.translate(language.code(), text),
            None => text,
        }
    }
}
/// Owner of an action (`:`) or visual (`#`) type key; native types have no owner.
pub(crate) fn plugin_id(type_key: &str) -> Option<&str> {
    type_key.split_once([':', '#']).map(|(id, _)| id)
}
/// Physical gestures supported by every action in a button's current plan.
pub fn plan_gestures(actions: &[Value], catalog: &[CatalogEntry]) -> Vec<rad_api::Gesture> {
    use rad_api::Gesture;
    [Gesture::Press, Gesture::Hold, Gesture::LongPress]
        .into_iter()
        .filter(|gesture| {
            if actions.is_empty() {
                return *gesture == Gesture::Press;
            }
            actions.iter().all(|action| {
                let kind = action["fields"]["type"].as_str().unwrap_or("");
                if kind.contains(':') {
                    catalog
                        .iter()
                        .find(|entry| entry.type_key == kind && !entry.visual)
                        .is_some_and(|entry| entry.gestures.contains(gesture))
                } else {
                    matches!(
                        kind,
                        "launcher" | "wait" | "return" | "enter_folder" | "sleep" | "brightness"
                    ) && *gesture != Gesture::Hold
                }
            })
        })
        .collect()
}
pub struct LoadedForm {
    pub type_key: String,
    pub id: Option<String>,
    pub form: Option<FormDraft>,
    pub original: Vec<u8>,
}
pub struct Visual {
    pub state: Option<String>,
    pub id: String,
    pub revision: String,
    pub availability: String,
    pub text: Option<String>,
    pub text_position: String,
    pub source_text: Option<String>,
    pub text_size: u8,
    pub text_color: String,
    pub text_band: bool,
    pub color: Option<[u8; 4]>,
    pub pixels: Option<crate::preview::Pixels>,
    pub has_image: bool,
    pub usability: rad_api::Usability,
    pub broken_image: bool,
    pub fault: bool,
}
fn bad() -> Error {
    Error::protocol()
}
fn decode_hex(s: &str, cap: usize) -> Result<Vec<u8>, Error> {
    if s.len() > cap * 2 || !s.len().is_multiple_of(2) {
        return Err(bad());
    }
    s.as_bytes()
        .as_chunks::<2>()
        .0
        .iter()
        .map(|p| {
            let a = (p[0] as char).to_digit(16).ok_or_else(bad)?;
            let b = (p[1] as char).to_digit(16).ok_or_else(bad)?;
            Ok((a * 16 + b) as u8)
        })
        .collect()
}
impl<P: Port> Session<P> {
    pub fn plugin_catalog(&mut self) -> Result<Vec<CatalogEntry>, Error> {
        let mut entries = vec![];
        let mut cursor = None;
        let mut seen = std::collections::BTreeSet::new();
        loop {
            let rad_api::ResponseData::Catalog(data) =
                self.request(crate::Request::PluginCatalog { cursor })?.data
            else {
                return Err(bad());
            };
            if data.items.len() > 32 {
                return Err(bad());
            }
            for item in data.items {
                if item.type_key.len() > 193 || item.label.len() > 256 {
                    return Err(bad());
                }
                entries.push(CatalogEntry {
                    type_key: item.type_key,
                    label: item.label,
                    visual: item.kind == rad_api::CatalogKind::Visual,
                    ready: item.ready,
                    gestures: item.gestures,
                    texts: PluginTexts::default(),
                });
            }
            if entries.len() > 1024 {
                return Err(bad());
            }
            cursor = data.next_cursor;
            let Some(next) = &cursor else {
                break;
            };
            if !seen.insert(next.clone()) || seen.len() > 64 {
                return Err(bad());
            }
        }
        let mut texts = std::collections::BTreeMap::new();
        for entry in &mut entries {
            let Some(plugin) = plugin_id(&entry.type_key).map(str::to_owned) else {
                continue;
            };
            if !texts.contains_key(&plugin) {
                let manifest = self.plugin_manifest(&plugin)?;
                texts.insert(
                    plugin.clone(),
                    PluginTexts(manifest.map(std::sync::Arc::new)),
                );
            }
            entry.texts = texts[&plugin].clone();
        }
        Ok(entries)
    }
    fn plugin_manifest(
        &mut self,
        plugin_id: &str,
    ) -> Result<Option<rad_plugin_contract::Manifest>, Error> {
        match self.request(Request::PluginManifest {
            plugin_id: plugin_id.into(),
        }) {
            Ok(response) => {
                let rad_api::ResponseData::PluginManifest(view) = response.data else {
                    return Err(bad());
                };
                if view.plugin_id != plugin_id {
                    return Err(bad());
                }
                Ok(serde_json::from_value::<rad_plugin_contract::Manifest>(
                    serde_json::to_value(view.document).map_err(|_| bad())?,
                )
                .ok()
                .filter(|manifest| manifest.id == plugin_id))
            }
            Err(error)
                if error.code == "not_found"
                    || error.code == "plugin_missing"
                    || error.code == "incompatible_plugin" =>
            {
                Ok(None)
            }
            Err(error) => Err(error),
        }
    }
    fn plugin_settings_form(&mut self, plugin_id: &str) -> Result<LoadedForm, Error> {
        let rad_api::ResponseData::PluginSettings(settings) = self
            .request(Request::PluginSettings {
                plugin_id: plugin_id.into(),
            })?
            .data
        else {
            return Err(bad());
        };
        if settings.plugin_id != plugin_id {
            return Err(bad());
        }
        let original = settings
            .hex
            .as_deref()
            .map(|hex| decode_hex(hex, 16384))
            .transpose()?
            .unwrap_or_default();
        let manifest = self.plugin_manifest(plugin_id)?;
        let form = manifest
            .and_then(|manifest| manifest.settings)
            .map(|schema| {
                let definition = Definition {
                    id: "settings".into(),
                    label: "Settings".into(),
                    schema,
                    gestures: rad_plugin_contract::default_gestures(),
                    credential_slots: vec![],
                    states: vec![],
                    visual: None,
                    response_timeout: None,
                };
                let mut form = if settings.hex.is_some() {
                    FormDraft::load(definition, original.clone())
                } else {
                    FormDraft::new(definition)
                };
                form.settings = true;
                form
            });
        Ok(LoadedForm {
            type_key: plugin_id.into(),
            id: None,
            form,
            original,
        })
    }
    pub fn plugin_form(&mut self, key: &str, id: Option<&str>) -> Result<LoadedForm, Error> {
        if id.is_none() && !key.contains([':', '#']) {
            return self.plugin_settings_form(key);
        }
        let mut key = key.to_owned();
        let mut original = vec![];
        if let Some(id) = id {
            let mut cursor = None;
            let mut seen = std::collections::BTreeSet::new();
            loop {
                let rad_api::ResponseData::Configuration(d) = self
                    .request(crate::Request::PluginConfiguration {
                        id: id.into(),
                        cursor,
                    })?
                    .data
                else {
                    return Err(bad());
                };
                if key.is_empty() {
                    key = d.type_key.clone();
                }
                if d.type_key != key || d.items.len() > 32 {
                    return Err(bad());
                }
                for chunk in &d.items {
                    original.extend(decode_hex(chunk, 2048)?);
                }
                if original.len() > 16384 {
                    return Err(bad());
                }
                cursor = d.next_cursor;
                if cursor.is_none() {
                    break;
                }
                if !seen.insert(cursor.as_ref().ok_or_else(bad)?.clone()) || seen.len() > 16 {
                    return Err(bad());
                }
            }
        }
        let mut cursor = None;
        let mut seen = std::collections::BTreeSet::new();
        let mut fields = vec![];
        let mut version = None;
        let mut slots = None;
        loop {
            let d = match self.request(crate::Request::Schema {
                type_key: key.clone(),
                cursor,
            }) {
                Ok(r) => match r.data {
                    rad_api::ResponseData::Schema(data) => data,
                    _ => return Err(bad()),
                },
                Err(e)
                    if id.is_some()
                        && matches!(
                            e.code.as_str(),
                            "not_found" | "executor_unavailable" | "incompatible_plugin"
                        ) =>
                {
                    return Ok(LoadedForm {
                        type_key: key,
                        id: id.map(str::to_owned),
                        form: None,
                        original,
                    });
                }
                Err(e) => return Err(e),
            };
            if d.type_key != key || d.items.len() > 32 {
                return Err(bad());
            }
            let v = d.schema_version.ok_or_else(bad)?;
            let s = d.credential_slots.ok_or_else(bad)?;
            if version.is_some_and(|old| old != v) || slots.as_ref().is_some_and(|old| old != &s) {
                return Err(bad());
            }
            version = Some(v);
            slots = Some(s);
            for f in d.items {
                fields.push(
                    serde_json::from_value(serde_json::to_value(f).map_err(|_| bad())?)
                        .map_err(|_| bad())?,
                );
            }
            if fields.len() > 32 {
                return Err(bad());
            }
            cursor = d.next_cursor;
            if cursor.is_none() {
                break;
            }
            if !seen.insert(cursor.as_ref().ok_or_else(bad)?.clone()) || seen.len() > 32 {
                return Err(bad());
            }
        }
        let name = key.rsplit([':', '#']).next().ok_or_else(bad)?;
        let definition = Definition {
            gestures: rad_plugin_contract::default_gestures(),
            states: vec![],
            visual: None,
            response_timeout: None,
            id: name.into(),
            label: name.into(),
            schema: rad_plugin_contract::Schema {
                version: version.ok_or_else(bad)?,
                fields,
            },
            credential_slots: slots.unwrap_or_default(),
        };
        definition.validate().map_err(|_| bad())?;
        let form = if id.is_some() {
            FormDraft::load(definition, original.clone())
        } else {
            FormDraft::new(definition)
        };
        Ok(LoadedForm {
            type_key: key,
            id: id.map(str::to_owned),
            form: Some(form),
            original,
        })
    }
    pub fn plugin_visuals_since(
        &mut self,
        ids: &[String],
        revisions: &std::collections::BTreeMap<String, String>,
    ) -> Result<Vec<Visual>, Error> {
        if ids.len() > 32 {
            return Err(bad());
        }
        let mut out = vec![];
        for id in ids {
            let rad_api::ResponseData::Visual(d) = self
                .request(crate::Request::PluginVisual { id: id.clone() })?
                .data
            else {
                return Err(bad());
            };
            let availability = match d.availability {
                rad_api::Availability::Current => "current",
                rad_api::Availability::Stale => "stale",
                rad_api::Availability::Unavailable => "unavailable",
            }
            .to_owned();
            let revision = d.revision;
            if revision.len() > 20
                || revision.parse::<u64>().is_err()
                || d.text.as_ref().is_some_and(|s| s.len() > 4096)
            {
                return Err(bad());
            }
            let text = d.text;
            let color = d.color;
            let mut pixels = None;
            let has_image = d.image;
            if has_image && revisions.get(id) != Some(&revision) {
                let mut bytes = vec![];
                loop {
                    let rad_api::ResponseData::VisualChunk(chunk) = self
                        .request(crate::Request::PluginVisualRead {
                            id: id.clone(),
                            revision: revision.clone(),
                            offset: bytes.len().to_string(),
                        })?
                        .data
                    else {
                        return Err(bad());
                    };
                    let part = decode_hex(&chunk.hex, 4096)?;
                    if part.is_empty() || bytes.len() + part.len() > 256 * 1024 {
                        return Err(bad());
                    }
                    bytes.extend(part);
                    if chunk.next_offset.is_none() {
                        break;
                    }
                    if chunk
                        .next_offset
                        .as_deref()
                        .and_then(|s| s.parse::<usize>().ok())
                        != Some(bytes.len())
                        || bytes.is_empty()
                    {
                        return Err(bad());
                    }
                }
                pixels = Some(crate::preview::decode(&bytes)?);
            }
            out.push(Visual {
                state: d.state,
                id: id.clone(),
                revision,
                availability,
                source_text: d.source_text,
                text_size: d.text_size,
                text_color: d.text_color,
                text_band: d.text_band,
                text_position: match d.text_position {
                    rad_api::TextPosition::Hidden => "hidden",
                    rad_api::TextPosition::Top => "top",
                    rad_api::TextPosition::Middle => "middle",
                    rad_api::TextPosition::Bottom => "bottom",
                    rad_api::TextPosition::AboveImage => "above_image",
                    rad_api::TextPosition::BelowImage => "below_image",
                }
                .into(),
                text,
                color,
                pixels,
                has_image,
                usability: d.usability,
                broken_image: d.broken_image,
                fault: false,
            });
        }
        Ok(out)
    }
}
#[derive(Debug, Clone)]
pub struct IndicatorSlot {
    pub folder: String,
    pub position: usize,
    pub name: String,
}
impl IndicatorSlot {
    pub(crate) fn create(&self) -> Request {
        Request::CreateButton {
            folder_id: self.folder.clone(),
            position: self.position,
            name: self.name.clone(),
        }
    }
    fn matches_created_button(&self, key: &crate::session::Inspection) -> bool {
        let fields = &key.button["fields"];
        let face = &key.appearance;
        let style = rad_api::TextStyle::default();
        fields["folder_id"] == self.folder
            && fields["position"] == self.position
            && fields["name"] == self.name
            && fields["mode"] == "sequential"
            && fields["gesture"] == "press"
            && fields["permissions"]["inherit"] == true
            && key.actions.is_empty()
            && face["visual_type"].is_null()
            && face["text"] == ""
            && face["image"].is_null()
            && face["native_icon"].is_null()
            && face["states"] == json!({})
            && face["text_position_automatic"] == true
            && face["text_size"] == style.size
            && face["text_color"] == "#FFFFFF"
            && face["text_band"] == style.band
    }
    pub(crate) fn assign<P: Port>(
        &self,
        session: &mut Session<P>,
        created_revision: &str,
        source: rad_api::VisualSource,
    ) -> Result<(String, rad_api::Response), Error> {
        let changed = || Error {
            code: "cursor_expired".into(),
            ..Error::protocol()
        };
        let board = session.folder_board(&self.folder)?;
        let id = board.folder["fields"]["slots"][self.position]["id"]
            .as_str()
            .filter(|id| !id.is_empty())
            .ok_or_else(changed)?;
        let slot = board
            .buttons
            .iter()
            .find(|button| button.entity["id"] == id)
            .ok_or_else(changed)?;
        let key = session.inspect(id)?;
        if board.folder["id"] != self.folder
            || !crate::session::coherent(&board, &key)
            || slot.entity != key.button
            || slot.appearance != key.appearance
            || !self.matches_created_button(&key)
        {
            return Err(changed());
        }
        let view_revision = key.button["view_revision"].as_str().ok_or_else(changed)?;
        let empty_plan = session.request(Request::Edit {
            expected_revision: Some(view_revision.into()),
            changes: vec![rad_api::Change::Order {
                id: id.into(),
                indices: vec![],
            }],
        })?;
        if empty_plan.status != rad_api::Status::Applied
            || !matches!(empty_plan.data, rad_api::ResponseData::Applied(data)
                if !data.changed && data.revision == created_revision)
        {
            return Err(changed());
        }
        let response = session.request(Request::Edit {
            expected_revision: Some(view_revision.into()),
            changes: vec![rad_api::Change::Set {
                id: id.into(),
                edit: rad_api::FieldEdit::Visual(source),
            }],
        })?;
        if response.status != rad_api::Status::Applied
            || !matches!(&response.data, rad_api::ResponseData::Applied(data) if data.changed)
        {
            return Err(Error::protocol());
        }
        Ok((id.into(), response))
    }
}

#[derive(Debug, Clone)]
pub enum FormTarget {
    Settings(String),
    AddAction(String),
    Action(String),
    Visual(String),
    NewIndicator(IndicatorSlot),
}
impl FormTarget {
    pub fn request(&self, key: &str, value: Value) -> Request {
        match self {
            Self::NewIndicator(slot) => slot.create(),
            Self::Settings(plugin_id) => Request::SetPluginSettings {
                plugin_id: plugin_id.clone(),
                parameters: Some(serde_json::from_value(value).expect("validated settings draft")),
            },
            Self::AddAction(button) => Request::Edit {
                expected_revision: None,
                changes: vec![rad_api::Change::AddAction {
                    button_id: button.clone(),
                    type_key: key.into(),
                    parameters: rad_api::ActionParameters::Plugin(
                        serde_json::from_value(value).expect("validated plugin draft"),
                    ),
                }],
            },
            Self::Action(id) => Request::Edit {
                expected_revision: None,
                changes: vec![rad_api::Change::Set {
                    id: id.clone(),
                    edit: rad_api::FieldEdit::Parameters(rad_api::ActionParameters::Plugin(
                        serde_json::from_value(value).expect("plugin draft"),
                    )),
                }],
            },
            Self::Visual(id) => Request::Edit {
                expected_revision: None,
                changes: vec![rad_api::Change::Set {
                    id: id.clone(),
                    edit: rad_api::FieldEdit::Visual(rad_api::VisualSource {
                        type_key: key.into(),
                        parameters: Some(serde_json::from_value(value).expect("plugin draft")),
                    }),
                }],
            },
        }
    }
}
impl<P: Port> Session<P> {
    pub fn plugin_visuals_isolated(
        &mut self,
        ids: &[String],
        revisions: &std::collections::BTreeMap<String, String>,
    ) -> Result<Vec<Visual>, Error> {
        if ids.len() > 32 {
            return Err(bad());
        }
        let mut out = Vec::with_capacity(ids.len());
        for id in ids {
            match self.plugin_visuals_since(std::slice::from_ref(id), revisions) {
                Ok(v) => out.extend(v),
                Err(e) if !self.is_open() => return Err(e),
                Err(_) => out.push(Visual {
                    state: None,
                    id: id.clone(),
                    revision: String::new(),
                    availability: "unavailable".into(),
                    text: None,
                    text_position: "middle".into(),
                    source_text: None,
                    text_size: 13,
                    text_color: "#FFFFFF".into(),
                    text_band: true,
                    color: None,
                    pixels: None,
                    has_image: false,
                    usability: Default::default(),
                    broken_image: false,
                    fault: true,
                }),
            }
        }
        Ok(out)
    }
}
/// UI affordance guard; Authority still validates the actual add transaction.
pub fn accepts_action(actions: &[Value]) -> bool {
    actions.len() < rad_api::MAX_BUTTON_ACTIONS
        && actions.iter().all(|a| {
            !matches!(
                a["fields"]["type"].as_str(),
                Some("return" | "enter_folder")
            )
        })
}

#[cfg(test)]
mod binding_tests {
    use super::*;
    enum Occupant {
        Restyled,
        Replacement,
        Original,
        Verified,
        UnexpectedChange,
        Unknown,
    }
    impl Port for Occupant {
        fn call(
            &mut self,
            request: Request,
        ) -> Result<rad_api::Response, rad_client::connection::Failure> {
            let button = json!({"visibility":"visible","id":"b9","kind":"button","view_revision":"4","sections":[],
                    "fields":{"gesture":"press","name":"Memory","mode":"sequential","permissions":{"inherit":true},
                    "effective_permissions":{"consult":true,"modify":true,"execute":false},"folder_id":"f1","position":0}});
            let face = if matches!(self, Occupant::Restyled) {
                json!({"text":"","image":null,"states":{},"text_position":"hidden",
                        "text_position_automatic":false,"text_size":22,"text_color":"#112233","text_band":false,"visual_type":null})
            } else {
                json!({"text":"","image":null,"states":{},"text_position":"middle",
                        "text_position_automatic":true,"text_size":13,"text_color":"#FFFFFF","text_band":true,"visual_type":null})
            };
            let mut status = rad_api::Status::Ok;
            let data = match &request {
                Request::Board { folder_id } => {
                    assert_eq!(folder_id.as_deref(), Some("f1"));
                    json!({"view_revision":"4","grid":{"columns":1,"rows":1},
                            "folder":{"visibility":"visible","id":"f1","kind":"folder","view_revision":"4","sections":[],
                                "fields":{"name":"Main","entry_button_id":null,"parent_id":null,
                                "slots":[{"visibility":"visible","id":"b9"}]}},
                            "keys":[{"entity":button,"appearance":face,"visual":null}]})
                }
                Request::Inspector { id } => {
                    assert_eq!(id, "b9");
                    json!({"view_revision":"4","entity":button,"appearance":face,"actions":[],"plugin":null})
                }
                Request::Edit {
                    expected_revision,
                    changes,
                } => {
                    assert_eq!(expected_revision.as_deref(), Some("4"));
                    status = rad_api::Status::Applied;
                    if let [rad_api::Change::Order { id, indices }] = changes.as_slice() {
                        assert_eq!(id, "b9");
                        assert!(indices.is_empty());
                        match self {
                            Occupant::Replacement => json!({"changed":false,"revision":"72"}),
                            Occupant::UnexpectedChange => json!({"changed":true,"revision":"71"}),
                            Occupant::Original => {
                                *self = Occupant::Verified;
                                json!({"changed":false,"revision":"71"})
                            }
                            Occupant::Unknown => {
                                return Err(rad_client::connection::Failure {
                                    code: "io_error",
                                    id: None,
                                    session_id: None,
                                    outcome: Some(rad_api::Outcome::Unknown),
                                });
                            }
                            _ => panic!("unexpected empty plan check"),
                        }
                    } else {
                        assert!(
                            matches!(self, Occupant::Verified),
                            "attempted to overwrite an unverified key"
                        );
                        assert!(matches!(changes.as_slice(),[rad_api::Change::Set {
                            id, edit:rad_api::FieldEdit::Visual(source)
                        }] if id == "b9" && source.type_key == "org.rad.fixture#memory"));
                        json!({"changed":true,"revision":"72"})
                    }
                }
                _ => panic!("attempted to overwrite a key that is no longer empty"),
            };
            Ok(rad_api::Response {
                v: 1,
                id: Some("1".into()),
                session_id: None,
                status,
                error: None,
                data: rad_api::ResponseData::decode(request.operation(), status, data).unwrap(),
            })
        }
    }
    fn assign_indicator(occupant: Occupant) -> Result<rad_api::Response, Error> {
        let slot = IndicatorSlot {
            folder: "f1".into(),
            position: 0,
            name: "Memory".into(),
        };
        let source = rad_api::VisualSource {
            type_key: "org.rad.fixture#memory".into(),
            parameters: Some(rad_api::PluginParameters {
                schema_version: 1,
                values: Default::default(),
            }),
        };
        let (button, response) = slot.assign(&mut Session::new(occupant), "71", source)?;
        assert_eq!(button, "b9");
        Ok(response)
    }

    #[test]
    fn indicator_assignment_refuses_a_key_modified_after_creation() {
        assert_eq!(
            assign_indicator(Occupant::Restyled).unwrap_err().code,
            "cursor_expired"
        );
    }

    #[test]
    fn indicator_assignment_refuses_an_identical_replacement() {
        assert_eq!(
            assign_indicator(Occupant::Replacement).unwrap_err().code,
            "cursor_expired"
        );
    }

    #[test]
    fn indicator_assignment_requires_a_confirmed_creation_revision() {
        assert!(assign_indicator(Occupant::Unknown).unwrap_err().unknown);
        assert!(assign_indicator(Occupant::UnexpectedChange).is_err());
        assert!(matches!(assign_indicator(Occupant::Original).unwrap().data,
            rad_api::ResponseData::Applied(data) if data.changed && data.revision == "72"));
    }

    #[test]
    fn absent_choice_displays_first_option_and_only_publishes_an_explicit_selection() {
        let definition = serde_json::from_value(json!({
            "id":"sample","label":"Sample","credential_slots":[],
            "schema":{"version":1,"fields":[{"id":"style","label":"Style","required":false,
                "kind":{"type":"choice","options":["text","bar"]}}]}
        }))
        .unwrap();
        let mut form = FormDraft::load(definition, br#"{"schema_version":1,"values":{}}"#.to_vec());
        assert_eq!(form.displayed_value(0), Some("text"));
        assert_eq!(form.publish(), Ok(None));
        form.set(0, Some("text".into()));
        assert_eq!(
            form.publish(),
            Ok(Some(json!({"schema_version":1,"values":{"style":"text"}})))
        );
        form.set(0, Some("bar".into()));
        assert_eq!(form.displayed_value(0), Some("bar"));
    }
    #[test]
    fn restored_form_recovers_link_metadata_so_unchanged_action_can_be_saved() {
        let manifest = Document::new(include_bytes!("../../../plugins/audio/manifest.json"))
            .unwrap()
            .manifest(1, "x86_64-unknown-linux-gnu")
            .unwrap();
        let mut definition = manifest.actions[0].clone();
        definition.visual = None;
        let mut form = FormDraft::load(
            definition,
            br#"{"schema_version":1,"values":{"device":"@default","operation":"toggle"}}"#.to_vec(),
        );
        form.set_texts(
            "org.rad.audio:microphone",
            PluginTexts(Some(std::sync::Arc::new(manifest))),
        );
        assert_eq!(form.definition.visual.as_deref(), Some("microphone"));
        form.dirty = form.definition.visual.is_some();
        assert!(form.publish().unwrap().is_some());
    }
    #[test]
    fn credential_slots_are_unique_and_belong_to_the_requested_plugin() {
        let manifest = Document::new(include_bytes!("../../../plugins/obs/manifest.json"))
            .unwrap()
            .manifest(1, "x86_64-unknown-linux-gnu")
            .unwrap();
        let texts = PluginTexts(Some(std::sync::Arc::new(manifest)));
        assert_eq!(texts.credential_slots("org.rad.obs"), ["password"]);
        assert!(texts.credential_slots("other.plugin").is_empty());
        assert!(
            PluginTexts::default()
                .credential_slots("org.rad.obs")
                .is_empty()
        );
    }
    #[test]
    fn action_binding_copies_only_visual_fields_from_its_own_plugin() {
        let manifest = Document::new(include_bytes!("../../../plugins/audio/manifest.json"))
            .unwrap()
            .manifest(1, "x86_64-unknown-linux-gnu")
            .unwrap();
        let texts = PluginTexts(Some(std::sync::Arc::new(manifest)));
        let parameters =
            json!({"schema_version":1,"values":{"device":"chosen-device","operation":"toggle"}});
        let visual = texts
            .bound_visual("org.rad.audio:microphone", &parameters)
            .unwrap();
        assert_eq!(visual.type_key, "org.rad.audio#microphone");
        assert_eq!(
            visual.parameters.unwrap().values,
            [("device".into(), json!("chosen-device"))].into()
        );
        assert!(
            texts
                .bound_visual("other.plugin:microphone", &parameters)
                .is_none()
        );
    }
}
