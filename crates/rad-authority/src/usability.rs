use crate::{ActionType, Authority, ButtonView, EntityIdentity, EntityView, Origin, Visible};
use rad_core::{
    configuration::{Mode, VisualSource},
    identity::ShortId,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Usability {
    #[default]
    Usable,
    Partial,
    Unusable,
}

impl ButtonView {
    fn usability(&self, unavailable_plugin: Option<&str>) -> Usability {
        let actions = || {
            self.actions.iter().filter_map(|action| match action {
                Visible::Visible(action) => Some(action),
                Visible::Restricted => None,
            })
        };
        if actions().any(|action| !action.executor_installed) {
            return Usability::Unusable;
        }
        let Some(plugin) = unavailable_plugin else {
            return Usability::Usable;
        };
        let mut unavailable_steps = actions()
            .filter(|action| action.kind != ActionType::Wait)
            .map(|action| matches!(&action.kind, ActionType::External(key) if key.plugin() == plugin));
        let nothing_works = match self.mode {
            Mode::Sequential => unavailable_steps.next().unwrap_or(true),
            Mode::Parallel => unavailable_steps.all(|unavailable| unavailable),
        };
        if nothing_works {
            Usability::Unusable
        } else {
            Usability::Partial
        }
    }
}
impl Authority {
    pub fn usability(&self, button: &ButtonView) -> Usability {
        button.usability(self.unavailable_source(button.binding.short()))
    }
    fn source_unavailable(&self, button: ShortId) -> bool {
        self.unavailable_source(button).is_some()
    }
    pub fn settle_source(&mut self, button: ShortId, unavailable: bool) -> bool {
        if self.source_unavailable(button) == unavailable {
            return false;
        }
        let buttons = &self.published.configuration().data().buttons;
        let settled = buttons.iter().filter_map(|b| {
            let VisualSource::External { type_key, .. } = &b.visual else {
                return None;
            };
            let short = b.binding.short();
            let keep = if short == button {
                unavailable
            } else {
                self.unavailable_sources.get(&short) == Some(type_key)
            };
            keep.then(|| (short, type_key.clone()))
        });
        self.unavailable_sources = settled.collect();
        self.settle_feedback();
        self.source_unavailable(button) == unavailable
    }
    fn unavailable_source(&self, button: ShortId) -> Option<&str> {
        let known = self.unavailable_sources.get(&button)?;
        self.published
            .configuration()
            .data()
            .buttons
            .iter()
            .find(|b| b.binding.short() == button)
            .is_some_and(
                |b| matches!(&b.visual, VisualSource::External { type_key, .. } if type_key == known),
            )
            .then(|| known.plugin())
    }
    pub(super) fn unusable(&self, button: EntityIdentity) -> bool {
        self.published
            .configuration()
            .data()
            .buttons
            .iter()
            .find(|b| b.binding.identity() == button)
            .and_then(|b| self.get(Origin::Editor, b.binding.short()))
            .is_some_and(|view| {
                matches!(view, EntityView::Button(button) if self.usability(&button) == Usability::Unusable)
            })
    }
}
