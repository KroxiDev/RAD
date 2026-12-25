use super::Page;
use crate::{
    app::{
        App, Drag, NewAction,
        look::{Icon, Look, icon_button, paint_icon, single_line},
        string, tr,
    },
    native::Job,
};
use eframe::egui;
use serde_json::Value;

#[derive(Clone, PartialEq, Eq)]
pub(super) enum ActionSource {
    New(ActionFields),
    Existing(String),
}

#[derive(Clone, PartialEq, Eq)]
pub(super) enum ActionFields {
    Wait(String),
    Brightness(rad_api::BrightnessDirection),
    Application(String),
}

impl ActionFields {
    fn title(&self) -> &'static str {
        match self {
            Self::Wait(_) => "Wait",
            Self::Brightness(_) => "Brightness",
            Self::Application(_) => "Open App",
        }
    }
}

pub(super) fn milliseconds(text: &str) -> Option<u64> {
    text.trim()
        .parse::<u64>()
        .ok()
        .filter(|&value| value <= rad_api::MAX_WAIT_MS)
}

struct Step {
    label: String,
    detail: String,
    icon: Icon,
    color: egui::Color32,
    configurable: bool,
}

impl Step {
    fn paint(
        &self,
        ui: &egui::Ui,
        look: &Look,
        frame: &egui::Response,
        row: &egui::Response,
        index: Option<usize>,
    ) {
        let item = row.rect;
        let target = frame
            .dnd_hover_payload::<Drag>()
            .is_some_and(|drag| matches!(*drag, Drag::Reorder(from) if Some(from) != index));
        let painter = ui.painter();
        let hover = row.hovered() || row.has_focus();
        painter.rect(
            frame.rect,
            9.,
            if hover { look.hover } else { look.raised },
            egui::Stroke::new(1., if target { look.accent } else { look.line }),
            egui::StrokeKind::Inside,
        );
        let mut left = item.left_center() + egui::vec2(18., 0.);
        if let Some(display_index) = index {
            if hover {
                paint_icon(painter, left, Icon::Grip, look.muted);
            } else {
                painter.text(
                    left,
                    egui::Align2::CENTER_CENTER,
                    display_index + 1,
                    egui::FontId::proportional(12.),
                    look.muted,
                );
            }
            left.x += 25.;
        }
        paint_icon(painter, left, self.icon, self.color);
        left.x += 21.;
        if self.configurable {
            paint_icon(
                painter,
                item.right_center() - egui::vec2(13., 0.),
                Icon::Phosphor("caret-right"),
                look.muted,
            );
        }
        let width = item.right() - left.x - if self.configurable { 27. } else { 6. };
        let color = if hover && self.configurable {
            look.accent
        } else {
            look.text
        };
        let title = single_line(painter, &self.label, width, 14., color);
        let summary = single_line(painter, &self.detail, width, 12.5, look.sub);
        let y = item.center().y
            - (title.size().y
                + if self.detail.is_empty() {
                    0.
                } else {
                    summary.size().y + 3.
                })
                / 2.;
        if !self.detail.is_empty() {
            painter.galley(
                egui::pos2(left.x, y + title.size().y + 3.),
                summary,
                look.sub,
            );
        }
        look.paint_heading(painter, egui::pos2(left.x, y), title, color);
    }
}

impl App {
    pub(in crate::app) fn action_label(&self, kind: &str) -> String {
        match kind {
            "launcher" => tr(self.es, "Open App").to_owned(),
            "wait" => tr(self.es, "Wait").to_owned(),
            "sleep" => tr(self.es, "Sleep").to_owned(),
            "brightness" => tr(self.es, "Brightness").to_owned(),
            "enter_folder" => tr(self.es, "Open this folder").to_owned(),
            "return" => tr(self.es, "Go back to the parent folder").to_owned(),
            _ => self.plugin_label(kind),
        }
    }

    fn step(&self, look: &Look, action: &Value, index: usize) -> Step {
        let kind = action["fields"]["type"].as_str().unwrap_or("");
        let label = self.action_label(kind);
        let detail = match kind {
            "launcher" => self.application_label(&self.draft.entries[index]),
            "wait" => format!("{} {}", self.draft.waits[index], tr(self.es, "ms")),
            "brightness" => {
                let direction = match self.draft.brightness_directions[index] {
                    rad_api::BrightnessDirection::Increase => "Increase (+10)",
                    rad_api::BrightnessDirection::Decrease => "Decrease (−10)",
                };
                tr(self.es, direction).to_owned()
            }
            _ => self
                .plugins
                .action_detail(kind, &action["fields"]["parameters"], self.es),
        };
        let (icon, color) = match kind {
            "launcher" => (Icon::Phosphor("arrow-square-out"), look.sub),
            "wait" => (Icon::Phosphor("hourglass"), look.accent),
            "sleep" => (
                Icon::Phosphor("moon"),
                egui::Color32::from_rgb(176, 207, 255),
            ),
            "brightness" => (Icon::Phosphor("sun"), look.sub),
            "enter_folder" => (Icon::Phosphor("folder-open"), look.accent),
            "return" => (Icon::Phosphor("arrow-left"), look.sub),
            _ => (
                crate::plugins::plugin_id(kind)
                    .map(crate::app::plugins::plugin_icon)
                    .unwrap_or(Icon::Plug),
                look.sub,
            ),
        };
        let configurable = match kind {
            "launcher" | "wait" | "brightness" => true,
            "sleep" | "return" | "enter_folder" => false,
            _ => self.connected && !self.plugins.form_loading && !self.plugins.form_pending,
        };
        Step {
            label,
            detail,
            icon,
            color,
            configurable,
        }
    }

    pub(super) fn behavior_controls(&mut self, ui: &mut egui::Ui, look: &Look, actions: &[Value]) {
        let choices = crate::plugins::plan_gestures(actions, &self.plugins.catalog);
        if self.draft.gesture != "press"
            || choices
                .iter()
                .any(|gesture| *gesture != rad_api::Gesture::Press)
        {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(tr(self.es, "Gesture")).color(look.sub));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    self.gesture_control(ui, &choices);
                });
            });
        }
        if actions.len() > 1 {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(tr(self.es, "Execution")).color(look.sub));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let label = if self.draft.mode == "parallel" {
                        "Parallel"
                    } else {
                        "Sequential"
                    };
                    egui::ComboBox::from_id_salt("execution")
                        .width(145.)
                        .selected_text(tr(self.es, label))
                        .show_ui(ui, |ui| {
                            ui.selectable_value(
                                &mut self.draft.mode,
                                "sequential".into(),
                                tr(self.es, "Sequential"),
                            )
                            .on_hover_text(tr(self.es, "Each action waits for the previous one"));
                            ui.selectable_value(
                                &mut self.draft.mode,
                                "parallel".into(),
                                tr(self.es, "Parallel"),
                            )
                            .on_hover_text(tr(
                                self.es,
                                "Actions start without waiting for the previous one",
                            ));
                        });
                });
            });
        }
    }

    pub(super) fn action_row(
        &mut self,
        ui: &mut egui::Ui,
        look: &Look,
        action: &Value,
        display_index: usize,
        height: f32,
    ) {
        let kind = action["fields"]["type"].as_str().unwrap_or("");
        let index = self.draft.order[display_index];
        let many = self.draft.order.len() > 1;
        let removable = !matches!(kind, "enter_folder" | "return");
        let step = self.step(look, action, index);
        let (rect, frame) = ui.allocate_exact_size(
            egui::vec2(ui.available_width(), height),
            egui::Sense::hover(),
        );
        let controls = usize::from(removable) + usize::from(display_index > 0);
        let item = rect.with_max_x(rect.right() - 6. - controls as f32 * 28.);
        let mut sense = if many {
            egui::Sense::drag()
        } else {
            egui::Sense::hover()
        };
        if step.configurable {
            sense |= egui::Sense::click();
        }
        let row = ui.interact(item, frame.id.with("content"), sense);
        if many {
            row.dnd_set_drag_payload(Drag::Reorder(display_index));
        }
        step.paint(ui, look, &frame, &row, many.then_some(display_index));
        row.widget_info(|| {
            egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), &step.label)
        });
        if row.clicked() && step.configurable {
            let action_id = string(&action["id"]);
            if matches!(kind, "wait" | "launcher" | "brightness") {
                self.key_panel.page = Page::Action {
                    source: ActionSource::Existing(action_id),
                    change: None,
                };
            } else {
                self.open_plugin_form(
                    kind,
                    Some(action_id.clone()),
                    crate::plugins::FormTarget::Action(action_id),
                );
            }
        }
        if many && row.hover_pos().is_some_and(|p| p.x < item.left() + 32.) {
            row.on_hover_text(tr(self.es, "Drag to reorder"));
        } else if kind == "sleep" {
            row.on_hover_text(tr(
                self.es,
                "Any key wakes the deck without running its action",
            ));
        } else if step.configurable {
            row.on_hover_text(format!("{} · {}", step.label, tr(self.es, "Configure…")));
        }
        let mut buttons = ui.new_child(
            egui::UiBuilder::new()
                .id_salt(frame.id)
                .max_rect(rect.shrink2(egui::vec2(6., 0.)))
                .layout(egui::Layout::right_to_left(egui::Align::Center)),
        );
        buttons.spacing_mut().item_spacing.x = 0.;
        if removable
            && icon_button(
                &mut buttons,
                look,
                Icon::Close,
                tr(self.es, "Remove action"),
            )
            .clicked()
        {
            let id = string(&action["id"]);
            let texts = self.plugins.texts(kind);
            if texts.binds_visual(kind) {
                self.command(Job::LinkedAction(crate::linked_actions::LinkedAction {
                    button: self.draft.id.clone(),
                    type_key: kind.to_owned(),
                    texts,
                    mutation: crate::linked_actions::Mutation::Remove { id },
                }));
            } else {
                self.send(crate::Request::Edit {
                    changes: vec![rad_api::Change::RemoveAction { id }],
                    expected_revision: None,
                });
            }
        }
        if display_index > 0
            && icon_button(
                &mut buttons,
                look,
                Icon::Phosphor("arrow-up"),
                tr(self.es, "Move up"),
            )
            .clicked()
        {
            self.draft.order.swap(display_index, display_index - 1);
        }
        if let Some(payload) = frame.dnd_release_payload::<Drag>()
            && let Drag::Reorder(from) = *payload
            && from < self.draft.order.len()
            && from != display_index
        {
            let moving = self.draft.order.remove(from);
            self.draft.order.insert(display_index, moving);
        }
    }

    pub(in crate::app) fn choose_action(&mut self, position: usize, action: NewAction) {
        let fields = match action {
            NewAction::Wait(ms) => ActionFields::Wait(ms.to_string()),
            NewAction::Brightness(direction) => ActionFields::Brightness(direction),
            _ => return self.place_action(position, &action),
        };
        self.key_panel.page = Page::Action {
            source: ActionSource::New(fields),
            change: None,
        };
    }

    fn action_initial(&self, source: &ActionSource) -> Option<(Option<usize>, ActionFields)> {
        let id = match source {
            ActionSource::New(default) => return Some((None, default.clone())),
            ActionSource::Existing(id) => id,
        };
        let index = self.draft.action_ids.iter().position(|key| key == id)?;
        let view = self.inspection.as_ref().or(self.draft.source.as_ref())?;
        let action = view.actions.get(index)?;
        let fields = match action["fields"]["type"].as_str()? {
            "wait" => ActionFields::Wait(self.draft.waits[index].clone()),
            "launcher" => ActionFields::Application(self.draft.entries[index].clone()),
            "brightness" => ActionFields::Brightness(self.draft.brightness_directions[index]),
            _ => return None,
        };
        Some((Some(index), fields))
    }

    pub(super) fn action_editor(&mut self, ui: &mut egui::Ui, look: &Look, position: usize) {
        let Page::Action { source, change } = &self.key_panel.page else {
            return;
        };
        let Some((index, initial)) = self.action_initial(source) else {
            self.key_panel.page = Page::Key;
            return;
        };
        let mut fields = change.clone().unwrap_or_else(|| initial.clone());
        self.tool_title(ui, look, tr(self.es, fields.title()));
        if !matches!(self.key_panel.page, Page::Action { .. }) {
            return;
        }
        let mut enter = false;
        match &mut fields {
            ActionFields::Application(entry) => {
                if let Some(chosen) = self.application_choice(ui, look, "edit-application", entry) {
                    *entry = chosen.desktop_entry;
                }
            }
            ActionFields::Wait(text) => {
                ui.horizontal(|ui| {
                    ui.label(look.muted_text(tr(self.es, "Duration")));
                    let edit = ui.add(look.field(text, "").desired_width(108.).char_limit(21));
                    enter = edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    ui.label(look.muted_text(tr(self.es, "ms")));
                });
            }
            ActionFields::Brightness(direction) => {
                ui.label(look.muted_text(tr(self.es, "Direction")));
                ui.horizontal_wrapped(|ui| {
                    for (value, label) in [
                        (rad_api::BrightnessDirection::Increase, "Increase (+10)"),
                        (rad_api::BrightnessDirection::Decrease, "Decrease (−10)"),
                    ] {
                        ui.selectable_value(direction, value, tr(self.es, label));
                    }
                });
            }
        }
        let valid = !matches!(&fields,ActionFields::Wait(text) if milliseconds(text).is_none());
        if !valid {
            ui.colored_label(
                look.warn,
                tr(
                    self.es,
                    "A wait is a number of milliseconds, up to 600000 (10 minutes)",
                ),
            );
        }
        ui.add_space(8.);
        let mut apply = enter && valid;
        let mut cancel = false;
        ui.horizontal(|ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let label = if index.is_some() { "Apply" } else { "Add" };
                apply |= ui
                    .add_enabled(
                        valid,
                        look.primary(tr(self.es, label))
                            .min_size(egui::vec2(0., 36.)),
                    )
                    .clicked();
                cancel = ui
                    .add(egui::Button::new(tr(self.es, "Cancel")).frame_when_inactive(false))
                    .clicked();
            })
        });
        if !apply && !cancel {
            if let Page::Action { change, .. } = &mut self.key_panel.page {
                *change = (fields != initial).then_some(fields);
            }
            return;
        }
        self.key_panel.leave.reset();
        self.key_panel.page = Page::Key;
        if apply {
            match (index, fields) {
                (Some(i), ActionFields::Wait(text)) => self.draft.waits[i] = text,
                (Some(i), ActionFields::Brightness(direction)) => {
                    self.draft.brightness_directions[i] = direction
                }
                (Some(i), ActionFields::Application(entry)) => self.draft.entries[i] = entry,
                (None, ActionFields::Wait(text)) => {
                    if let Some(ms) = milliseconds(&text) {
                        self.place_action(position, &NewAction::Wait(ms));
                    }
                }
                (None, ActionFields::Brightness(direction)) => {
                    self.place_action(position, &NewAction::Brightness(direction))
                }
                (None, ActionFields::Application(_)) => {}
            }
        }
    }

    fn gesture_control(&mut self, ui: &mut egui::Ui, allowed: &[rad_api::Gesture]) {
        let choices = [
            ("press", "Press", rad_api::Gesture::Press),
            ("hold", "Hold", rad_api::Gesture::Hold),
            ("long_press", "Long press", rad_api::Gesture::LongPress),
        ];
        let current_label = choices
            .iter()
            .find(|(key, _, _)| *key == self.draft.gesture)
            .map(|(_, label, _)| *label)
            .unwrap_or("Press");
        if allowed.is_empty() {
            ui.label(tr(self.es, current_label));
            return;
        }
        egui::ComboBox::from_id_salt("button-gesture")
            .width(145.)
            .selected_text(tr(self.es, current_label))
            .show_ui(ui, |ui| {
                for (key, label, gesture) in choices {
                    if allowed.contains(&gesture) {
                        ui.selectable_value(
                            &mut self.draft.gesture,
                            key.into(),
                            tr(self.es, label),
                        );
                    }
                }
            });
    }
}
