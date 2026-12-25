use super::{Authority, BTreeMap, EntityIdentity, ExecutionId, StorageState};
use rad_core::configuration::ActionKind;
use rad_core::identity::Binding;
use rad_core::input::KEY_COUNT;

const PRESS_VISIBLE_MS: u64 = 120;
const FAILURE_VISIBLE_MS: u64 = 2_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct KeyFeedback {
    pub pressed: bool,
    pub failed: bool,
}
#[derive(Clone, Copy)]
struct Press {
    button: Binding,
    until: u64,
}
#[derive(Default)]
pub(super) struct Feedback {
    presses: [Option<Press>; KEY_COUNT],
    failures: BTreeMap<EntityIdentity, u64>,
    changed: bool,
}
impl Feedback {
    pub(super) fn next_deadline(&self, held: &[Option<Binding>; KEY_COUNT]) -> Option<u64> {
        self.presses
            .iter()
            .zip(held)
            .filter_map(|(press, held)| press.filter(|p| *held != Some(p.button)))
            .map(|press| press.until)
            .chain(self.failures.values().copied())
            .min()
    }
}
impl Authority {
    pub fn key_feedback(&self) -> [KeyFeedback; KEY_COUNT] {
        std::array::from_fn(|key| {
            let Some(button) = self.input.buttons()[key] else {
                return KeyFeedback::default();
            };
            KeyFeedback {
                pressed: self.feedback.presses[key].is_some_and(|p| p.button == button),
                failed: self.feedback.failures.contains_key(&button.identity()),
            }
        })
    }
    pub fn take_feedback_change(&mut self) -> bool {
        std::mem::take(&mut self.feedback.changed)
    }
    pub(super) fn note_presses(&mut self, before: &[Option<Binding>; KEY_COUNT]) {
        let until = self.now.saturating_add(PRESS_VISIBLE_MS);
        let presses = *self.input.presses();
        for (key, button) in presses.into_iter().enumerate() {
            let Some(button) = button.filter(|_| before[key].is_none()) else {
                continue;
            };
            let cleared = self.feedback.failures.remove(&button.identity()).is_some();
            let shown = !self.navigates(button);
            if shown {
                self.feedback.presses[key] = Some(Press { button, until });
            }
            self.feedback.changed |= cleared || shown;
            if self.state != StorageState::Ready {
                self.note_failure(button.identity());
            }
        }
    }
    fn navigates(&self, button: Binding) -> bool {
        self.published
            .configuration()
            .data()
            .buttons
            .iter()
            .find(|b| b.binding == button)
            .is_some_and(|b| {
                b.actions
                    .iter()
                    .any(|a| matches!(a.kind, ActionKind::EnterFolder(_) | ActionKind::Return))
            })
    }
    pub(super) fn settle_feedback(&mut self) {
        let (held, buttons) = (self.input.presses(), self.input.buttons());
        for (key, press) in self.feedback.presses.iter_mut().enumerate() {
            let Some(Press { button, until }) = *press else {
                continue;
            };
            if buttons[key] != Some(button) || held[key] != Some(button) && until <= self.now {
                *press = None;
                self.feedback.changed = true;
            }
        }
        let shown = self.feedback.failures.len();
        self.feedback.failures.retain(|_, until| *until > self.now);
        self.feedback.changed |= self.feedback.failures.len() != shown;
    }
    pub(super) fn clear_feedback(&mut self) {
        self.feedback = Feedback {
            changed: true,
            ..Feedback::default()
        };
    }
    pub(super) fn note_failure(&mut self, button: EntityIdentity) {
        if self.asleep {
            return;
        }
        let failures = &mut self.feedback.failures;
        if failures.len() >= KEY_COUNT
            && !failures.contains_key(&button)
            && let Some(oldest) = failures
                .iter()
                .min_by_key(|(_, until)| **until)
                .map(|(button, _)| *button)
        {
            failures.remove(&oldest);
        }
        failures.insert(button, self.now.saturating_add(FAILURE_VISIBLE_MS));
        self.feedback.changed = true;
    }
    pub(super) fn note_execution_failure(&mut self, execution: ExecutionId) {
        if let Some(run) = self.physical.get_mut(&execution)
            && !std::mem::replace(&mut run.failed, true)
        {
            let button = run.button;
            self.note_failure(button);
        }
    }
    pub(super) fn note_timeouts(&mut self) {
        let expired: Vec<_> = self
            .physical
            .iter()
            .filter(|(_, run)| !run.failed)
            .map(|(id, _)| *id)
            .filter(|id| self.engine.timed_out(*id))
            .collect();
        for execution in expired {
            self.note_execution_failure(execution);
        }
    }
}
