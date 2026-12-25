use super::{Authority, BTreeMap, EntityIdentity, ExecutionId, StorageState};
use rad_core::configuration::ActionKind;
use rad_core::identity::Binding;
use rad_core::input::KEY_COUNT;

const PRESS_VISIBLE_MS: u64 = 120;
const FAILURE_VISIBLE_MS: u64 = 2_000;
const SYMBOL_VISIBLE_MS: u64 = 3_000;
const SYMBOL_FADE_STEPS: u64 = 5;
const SYMBOL_FADE_STEP_MS: u64 = 50;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct KeyFeedback {
    pub pressed: bool,
    pub failed: bool,
    pub symbol_percent: u8,
}
#[derive(Clone, Copy)]
struct Press {
    button: Binding,
    until: u64,
}
#[derive(Clone, Copy, PartialEq, Eq)]
struct Symbol {
    fades_at: Option<u64>,
    steps_left: u64,
}
impl Symbol {
    const HELD: Self = Self {
        fades_at: None,
        steps_left: SYMBOL_FADE_STEPS,
    };
    fn settle(&mut self, held: bool, now: u64) {
        if held {
            *self = Self::HELD;
            return;
        }
        let fades_at = *self
            .fades_at
            .get_or_insert(now.saturating_add(SYMBOL_VISIBLE_MS));
        self.steps_left =
            SYMBOL_FADE_STEPS.saturating_sub(now.saturating_sub(fades_at) / SYMBOL_FADE_STEP_MS);
    }
    fn next_step(&self) -> Option<u64> {
        let taken = SYMBOL_FADE_STEPS - self.steps_left;
        self.fades_at
            .map(|at| at.saturating_add((taken + 1) * SYMBOL_FADE_STEP_MS))
    }
}
#[derive(Default)]
pub(super) struct Feedback {
    presses: [Option<Press>; KEY_COUNT],
    failures: BTreeMap<EntityIdentity, u64>,
    symbols: BTreeMap<EntityIdentity, Symbol>,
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
            .chain(self.symbols.values().filter_map(Symbol::next_step))
            .min()
    }
}
fn make_room<T>(
    shown: &mut BTreeMap<EntityIdentity, T>,
    button: EntityIdentity,
    ends: impl Fn(&T) -> u64,
) {
    if shown.len() >= KEY_COUNT
        && !shown.contains_key(&button)
        && let Some(oldest) = shown
            .iter()
            .min_by_key(|(_, effect)| ends(effect))
            .map(|(button, _)| *button)
    {
        shown.remove(&oldest);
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
                symbol_percent: self
                    .feedback
                    .symbols
                    .get(&button.identity())
                    .map_or(0, |symbol| {
                        (symbol.steps_left * 100 / SYMBOL_FADE_STEPS) as u8
                    }),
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
            if self.unusable(button.identity()) {
                self.show_symbol(button.identity());
            } else if self.state != StorageState::Ready {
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
        let mut failures = std::mem::take(&mut self.feedback.failures);
        let shown = failures.len();
        failures.retain(|button, until| *until > self.now && !self.unusable(*button));
        self.feedback.changed |= failures.len() != shown;
        self.feedback.failures = failures;
        let mut symbols = std::mem::take(&mut self.feedback.symbols);
        let mut changed = false;
        symbols.retain(|button, symbol| {
            let before = symbol.steps_left;
            let mut held = self.input.presses().iter().flatten();
            symbol.settle(held.any(|b| b.identity() == *button), self.now);
            let keep = symbol.steps_left > 0 && self.unusable(*button);
            changed |= !keep || symbol.steps_left != before;
            keep
        });
        self.feedback.symbols = symbols;
        self.feedback.changed |= changed;
    }
    fn show_symbol(&mut self, button: EntityIdentity) {
        let ends = |symbol: &Symbol| symbol.fades_at.unwrap_or(u64::MAX);
        make_room(&mut self.feedback.symbols, button, ends);
        self.feedback.symbols.insert(button, Symbol::HELD);
        self.feedback.changed = true;
    }
    pub(super) fn installed_changed(&mut self) {
        self.settle_feedback();
        self.feedback.changed = true;
    }
    pub(super) fn clear_feedback(&mut self) {
        self.feedback = Feedback {
            changed: true,
            ..Feedback::default()
        };
    }
    pub(super) fn note_failure(&mut self, button: EntityIdentity) {
        if self.asleep || self.unusable(button) {
            return;
        }
        make_room(&mut self.feedback.failures, button, |until| *until);
        self.feedback
            .failures
            .insert(button, self.now.saturating_add(FAILURE_VISIBLE_MS));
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
