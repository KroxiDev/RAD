mod appearance;
mod move_folder;
mod steps;

use super::{
    App, Draft, Drag, SaveSnapshot,
    look::{Icon, Look, icon_button, paint_icon, single_line},
    string, tr,
};
use crate::{commands, native::Job};
use eframe::egui;
use serde_json::Value;
use steps::{ActionFields, ActionSource, milliseconds};
const REVEAL_SECONDS: f32 = 0.12;

#[derive(Default)]
pub(super) struct KeyPanel {
    page: Page,
    leave: crate::screens::Leave,
    pub(super) pick: Option<Drag>,
}
pub(super) struct PendingHistory {
    pub(super) key: (u64, Draft),
    action: Option<(ActionSource, ActionFields)>,
    image_generation: u64,
}

#[derive(Default)]
struct KeyChanges {
    name: bool,
    indicator: bool,
    appearance_or_actions: bool,
}
impl KeyChanges {
    fn any(&self) -> bool {
        self.name || self.indicator || self.appearance_or_actions
    }
    fn can_switch_visual(&self) -> bool {
        !self.indicator && !self.appearance_or_actions
    }
}

impl KeyPanel {
    fn action_edit(&self) -> Option<(ActionSource, ActionFields)> {
        match &self.page {
            Page::Action {
                source,
                change: Some(change),
            } => Some((source.clone(), change.clone())),
            _ => None,
        }
    }
}

#[derive(Default, PartialEq, Eq)]
enum Page {
    #[default]
    Key,
    Adding,
    Image,
    Style,
    MoveFolder {
        revision: String,
        path: super::folder_picker::MovePath,
        destination: String,
        position: Option<usize>,
    },
    Action {
        source: ActionSource,
        change: Option<ActionFields>,
    },
}

pub(super) fn padding(ui: &egui::Ui) -> i8 {
    (ui.ctx().content_rect().width() * 0.017)
        .round()
        .clamp(18., 28.) as i8
}

fn labeled_button(
    ui: &mut egui::Ui,
    icon: Icon,
    text: &str,
    color: egui::Color32,
    framed: bool,
    width: f32,
) -> egui::Response {
    let id = ui.next_auto_id().with("icon");
    let mut button = egui::Button::new((
        egui::Atom::custom(id, egui::Vec2::splat(16.)),
        egui::RichText::new(text).size(13.5).color(color),
    ))
    .gap(5.)
    .min_size(egui::vec2(width, if framed { 36. } else { 30. }));
    if !framed {
        button = button.frame_when_inactive(false);
    }
    let result = button.atom_ui(ui);
    if let Some(rect) = result.rect(id) {
        paint_icon(ui.painter(), rect.center(), icon, color);
    }
    result.response
}

pub(super) fn title_bar(ui: &mut egui::Ui, contents: impl FnOnce(&mut egui::Ui)) {
    let height = match ui.available_height() {
        h if h <= 558. => 47.,
        h if h <= 720. => 53.,
        _ => 65.,
    };
    ui.allocate_ui_with_layout(
        egui::vec2(ui.available_width(), height),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.set_min_height(height);
            contents(ui);
        },
    );
}

impl App {
    pub(super) fn key_shortcuts_available(&self) -> bool {
        self.key_panel.page == Page::Key
            && !self.moving_selected()
            && self.key_panel.pick.is_none()
            && !self.key_panel.leave.asking(true)
            && !self.key_form_open()
            && !self.plugins.form_loading
            && self.pending_indicator.is_none()
            && !self.app_picker.open()
            && !self.icon_library.open
            && !self.icon_library.pending()
    }

    pub(super) fn adding_action(&self) -> bool {
        self.key_panel.page == Page::Adding
    }

    pub(super) fn editing_action(&self) -> bool {
        self.app_picker.open() || matches!(self.key_panel.page, Page::Action { .. })
    }

    pub(super) fn can_leave_key(&mut self) -> bool {
        if self.key_form_open() {
            self.leave_key_form();
            if self.key_form_open() {
                return false;
            }
        }
        if self.icon_library.pending() {
            return false;
        }
        if self.icon_library.open {
            self.icon_library.cancel();
        }
        let dirty = self.unsaved();
        if dirty && !self.editing_action() {
            self.key_panel.page = Page::Key;
        }
        self.key_panel.leave.request(dirty)
    }

    pub(super) fn leave_inspector(&mut self) {
        if self.key_panel.leave.asking(true) {
            self.key_panel.leave.reset();
        } else if self.app_picker.open() {
            self.app_picker.cancel();
        } else if self.key_panel.page != Page::Key {
            self.key_panel.page = Page::Key;
        } else if self.can_leave_key() {
            self.deselect();
        }
    }

    pub(super) fn inspector(&mut self, ui: &mut egui::Ui, look: &Look) {
        if self.key_form_open() {
            return self.key_form(ui, look);
        }
        if self.icon_library.open {
            return self.icon_library_panel(ui, look, ui.is_enabled());
        }
        if self.adding_action() {
            return self.actions(ui, look);
        }
        let pad = padding(ui);
        egui::Frame::new()
            .inner_margin(egui::Margin::symmetric(pad, 0))
            .show(ui, |ui| {
                let Some(position) = self.selected_slot else {
                    return;
                };
                let number = format!("{} {}", tr(self.es, "Key"), position + 1);
                let mut close = false;
                title_bar(ui, |ui| {
                    if self.editable_inspection().is_some()
                        && self.key_panel.page == Page::Key
                        && !self.app_picker.open()
                    {
                        ui.add(
                            look.field(&mut self.draft.name, tr(self.es, "Name"))
                                .id_salt(("key-name", self.selection))
                                .font(egui::TextStyle::Heading)
                                .desired_width(ui.available_width() - 112.),
                        )
                        .on_hover_text(tr(self.es, "Name"));
                        ui.label(look.muted_text(&number).size(12.5));
                    } else if self.draft_baseline().is_some() && !self.draft.name.is_empty() {
                        look.heading_label(
                            ui,
                            single_line(
                                ui.painter(),
                                &self.draft.name,
                                ui.available_width() - 124.,
                                18.,
                                look.text,
                            ),
                        );
                        ui.label(look.muted_text(&number).size(12.5));
                    } else {
                        look.heading(ui, &number, 18.);
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        close =
                            icon_button(ui, look, Icon::Close, tr(self.es, "Close editor (Esc)"))
                                .clicked();
                    });
                });
                if close && self.can_leave_key() {
                    return self.deselect();
                }
                if self.key_panel.leave.asking(true) && !self.unsaved() {
                    self.key_panel.leave.reset();
                }
                if self.key_panel.leave.asking(true) {
                    ui.colored_label(look.warn, tr(self.es, "Some changes are not applied"));
                    ui.horizontal(|ui| {
                        if ui.button(tr(self.es, "Keep editing")).clicked() {
                            self.key_panel.leave.reset();
                        }
                        if ui.add(look.dangerous(tr(self.es, "Discard"))).clicked() {
                            self.deselect();
                        }
                    });
                }
                if matches!(self.key_panel.page, Page::Action { .. }) {
                    egui::ScrollArea::vertical()
                        .id_salt(("edit-action", self.selection))
                        .auto_shrink(false)
                        .show(ui, |ui| {
                            self.action_editor(ui, look, position);
                        });
                    return;
                }
                match self.selected() {
                    Some(id) => self.key_editor(ui, look, &id),
                    None if self.selected_slot.is_some() => self.empty_key(ui, look, position),
                    None => {}
                }
            });
    }

    fn empty_key(&mut self, ui: &mut egui::Ui, look: &Look, position: usize) {
        if self.pending_indicator.is_some() {
            self.indicator_progress(ui, look);
            return;
        }
        if self.pending_application_row(ui, look) {
            return;
        }
        let top = ((ui.available_height() - 326.) * 0.5).max(0.);
        egui::ScrollArea::vertical()
            .id_salt("empty-key")
            .auto_shrink(false)
            .show(ui, |ui| {
                ui.add_space(top);
                ui.vertical_centered(|ui| {
                    let (rect, _) =
                        ui.allocate_exact_size(egui::Vec2::splat(92.), egui::Sense::hover());
                    ui.painter().rect(
                        rect,
                        16.,
                        look.field,
                        egui::Stroke::new(1., look.line),
                        egui::StrokeKind::Inside,
                    );
                    for axis in [egui::vec2(10., 0.), egui::vec2(0., 10.)] {
                        ui.painter().line_segment(
                            [rect.center() - axis, rect.center() + axis],
                            egui::Stroke::new(1.6, look.muted),
                        );
                    }
                });
                ui.add_space(12.);
                let size = egui::vec2(ui.available_width(), 38.);
                let name = ui.add(
                    look.field(&mut self.new_name, tr(self.es, "Name (optional)"))
                        .desired_width(f32::INFINITY)
                        .margin(egui::Margin::symmetric(10, 10)),
                );
                if ui
                    .add_sized(size, look.primary(tr(self.es, "Create key")))
                    .clicked()
                    || (name.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)))
                {
                    self.create(position, false);
                }
                if ui
                    .add_sized(size, egui::Button::new(tr(self.es, "Create folder")))
                    .clicked()
                {
                    self.create(position, true);
                }
                if ui
                    .add_sized(
                        size,
                        egui::Button::new(
                            egui::RichText::new(tr(self.es, "Choose action")).color(look.accent),
                        )
                        .frame(false),
                    )
                    .clicked()
                {
                    self.open_action_picker();
                }
            });
    }
    pub(super) fn unsaved(&self) -> bool {
        self.has_new_name()
            || matches!(
                self.key_panel.page,
                Page::Action {
                    change: Some(_),
                    ..
                }
            )
            || self.key_changes().any()
    }
    fn draft_baseline(&self) -> Option<&crate::session::Inspection> {
        self.inspection.as_ref().or_else(|| {
            self.draft.source.as_ref().filter(|source| {
                self.control.selected() == Some(self.draft.id.as_str())
                    && source.button["id"] == self.draft.id
            })
        })
    }
    fn editable_inspection(&self) -> Option<&crate::session::Inspection> {
        self.inspection
            .as_ref()
            .filter(|view| view.button["id"] == self.draft.id && !self.moving_selected())
    }
    fn key_changes(&self) -> KeyChanges {
        let mut changes = KeyChanges {
            appearance_or_actions: self.icon_library.dirty_for(&self.draft.id),
            ..Default::default()
        };
        if let Some(source) = self.draft_baseline() {
            let published = Draft::load(source);
            for (name, before) in self.save_baselines(&published) {
                changes.name |= self.draft.name != name;
                changes.indicator |= self.draft.visual_parameters != before.visual_parameters;
                changes.appearance_or_actions |= self.draft.appearance_or_actions_changed(before);
            }
        }
        changes
    }
    pub(super) fn save(&mut self) {
        if self.icon_library.pending() {
            return;
        }
        let Some(view) = self.editable_inspection() else {
            return;
        };
        let waits: Option<Vec<_>> = view
            .actions
            .iter()
            .zip(&self.draft.waits)
            .filter(|(action, _)| action["fields"]["type"] == "wait")
            .map(|(action, typed)| Some((string(&action["id"]), milliseconds(typed)?)))
            .collect();
        let Some(waits) = waits else {
            return self.warn(tr(
                self.es,
                "A wait is a number of milliseconds, up to 600000 (10 minutes)",
            ));
        };
        let published = Draft::load(view);
        let Some(order) = self.save_order(&published) else {
            self.retry_board();
            return self.warn(tr(self.es, "Checking what changed…"));
        };
        let prior_styles = || {
            self.save_baselines(&published)
                .map(|(_, before)| before.base_style())
        };
        let base_style = self.draft.base_style();
        let text_position = prior_styles()
            .any(|style| base_style.position != style.position)
            .then_some(super::text_style::position_name(base_style.position));
        let launchers: Vec<_> = view
            .actions
            .iter()
            .zip(&self.draft.entries)
            .filter(|(action, _)| action["fields"]["type"] == "launcher")
            .map(|(action, entry)| (string(&action["id"]), entry.clone()))
            .collect();
        let brightness: Vec<_> = view
            .actions
            .iter()
            .zip(&self.draft.brightness_directions)
            .filter(|(action, _)| action["fields"]["type"] == "brightness")
            .map(|(action, direction)| (string(&action["id"]), *direction))
            .collect();
        let mut request = commands::save_button(&commands::KeySave {
            id: &self.draft.id,
            name: &self.draft.name,
            text: &self.draft.text,
            image: (!self.draft.image.is_empty()).then_some(self.draft.image.as_str()),
            text_position,
            mode: &self.draft.mode,
            gesture: &self.draft.gesture,
            order: &order,
            waits: &waits,
            launchers: &launchers,
            brightness: &brightness,
        });
        let dirty = self.key_changes();
        if let crate::Request::Edit {
            changes,
            expected_revision,
        } = &mut request
        {
            if dirty.indicator
                || self.draft.state.is_some()
                || self.icon_library.dirty_for(&self.draft.id)
                || !self.pending_history.is_empty()
                || self.readback_base.is_some()
            {
                let Some(revision) = view.button["view_revision"].as_str() else {
                    return;
                };
                *expected_revision = Some(revision.to_owned());
            }
            if dirty.indicator {
                let parameters = self.draft.visual_parameters.as_ref();
                let Some(entry) = self
                    .indicator_entry()
                    .filter(|entry| entry.indicator_form(parameters).is_some())
                else {
                    return self.warn(tr(self.es, "Incompatible plugin — configuration preserved"));
                };
                if !dirty.name && !dirty.appearance_or_actions {
                    changes.clear();
                }
                changes.push(rad_api::Change::Set {
                    id: self.draft.id.clone(),
                    edit: rad_api::FieldEdit::Visual(rad_api::VisualSource {
                        type_key: entry.type_key.clone(),
                        parameters: self.draft.visual_parameters.clone(),
                    }),
                });
            }
            for change in changes {
                if let rad_api::Change::Set {
                    edit: rad_api::FieldEdit::Appearance(a),
                    ..
                } = change
                {
                    a.text_size = prior_styles()
                        .any(|style| style.size != base_style.size)
                        .then_some(Some(base_style.size));
                    a.text_color = prior_styles()
                        .any(|style| style.color != base_style.color)
                        .then(|| Some(super::text_style::color_string(base_style.color)));
                    a.text_band = prior_styles()
                        .any(|style| style.band != base_style.band)
                        .then_some(Some(base_style.band));
                    a.states = Some(self.draft.state_faces());
                    if self.draft.state.is_some() {
                        a.text = self.draft.base_face.text.clone();
                        a.image = self.draft.base_face.image.clone();
                    }
                }
            }
        }
        if self.icon_library.dirty_for(&self.draft.id) {
            if let Some(mut job) = self.icon_library.save_job(request) {
                if let Job::SaveIcon { state, .. } = &mut job {
                    *state = self.draft.state.clone();
                }
                if self.command(job) {
                    self.icon_library.saving();
                }
            }
        } else if let Some(ticket) = self.queue_edit(request) {
            self.saves.insert(
                ticket,
                SaveSnapshot {
                    key: (self.selection, self.draft.snapshot()),
                    indicator: dirty.indicator,
                    visual_changed: false,
                    actions_changed: false,
                },
            );
        }
    }
    fn key_editor(&mut self, ui: &mut egui::Ui, look: &Look, id: &str) {
        self.prepare_state_tab(ui);
        let view = self.editable_inspection();
        let reveal = ui.ctx().animate_bool_with_time(
            egui::Id::new(("key-reveal", self.selection)),
            view.is_some(),
            REVEAL_SECONDS,
        );
        let Some(view) = view else {
            let (preview, _) = ui.allocate_exact_size(egui::Vec2::splat(80.), egui::Sense::hover());
            self.paint_preview(ui, look, id, preview);
            if self.can_retry_board() {
                return;
            }
            if self.connected && !self.inspect_needed && !self.force && !self.worker.busy() {
                if ui.button(tr(self.es, "Retry")).clicked() {
                    self.retry_board();
                }
                return;
            }
            if self.moving_selected() {
                ui.label(look.muted_text(tr(self.es, "Checking what changed…")));
                return;
            }
            let waited = self.selected_at.elapsed();
            if waited >= super::LOADING_DELAY {
                ui.spinner();
                ui.label(look.muted_text(tr(self.es, "Loading…")));
            } else {
                ui.ctx()
                    .request_repaint_after(super::LOADING_DELAY - waited);
            }
            return;
        };
        let actions = view.actions.clone();
        ui.multiply_opacity(reveal);
        let space = ui.available_height();
        let footer = match self.key_panel.page {
            Page::Key if !self.app_picker.open() => {
                if space < 560. {
                    56.
                } else {
                    68.
                }
            }
            _ => 0.,
        };
        let body = (space - footer - ui.spacing().item_spacing.y).max(24.);
        egui::ScrollArea::vertical()
            .id_salt((
                "key-body",
                self.selection,
                std::mem::discriminant(&self.key_panel.page),
            ))
            .auto_shrink(false)
            .min_scrolled_height(24.)
            .max_height(body)
            .show(ui, |ui| {
                if self.pending_application_row(ui, look) {
                    return;
                }
                ui.spacing_mut().item_spacing.y = if space < 560. { 8. } else { 12. };
                match &self.key_panel.page {
                    Page::Key => self.key_body(ui, look, id, &actions, space),
                    Page::MoveFolder { .. } => self.move_folder_panel(ui, look, &actions),
                    Page::Image | Page::Style => {
                        let image = self.key_panel.page == Page::Image;
                        ui.vertical_centered(|ui| {
                            let (preview, _) = ui.allocate_exact_size(
                                egui::Vec2::splat(if space > 590. { 96. } else { 78. }),
                                egui::Sense::hover(),
                            );
                            self.paint_preview(ui, look, id, preview);
                        });
                        self.tool_title(
                            ui,
                            look,
                            tr(self.es, if image { "Image" } else { "Text style" }),
                        );
                        if image {
                            self.image_editor(ui, look);
                        } else {
                            self.text_style_editor(ui, look);
                        }
                    }
                    Page::Action { .. } => {}
                    Page::Adding => {}
                }
            });
        if footer > 0. {
            self.key_footer(ui, look, &actions, footer);
        }
    }

    fn tool_title(&mut self, ui: &mut egui::Ui, look: &Look, title: &str) {
        ui.horizontal(|ui| {
            if icon_button(
                ui,
                look,
                Icon::Phosphor("arrow-left"),
                tr(self.es, "Back to key (Esc)"),
            )
            .clicked()
            {
                self.leave_inspector();
            }
            ui.add(egui::Label::new(egui::RichText::new(title).size(16.).strong()).truncate());
        });
    }

    fn key_body(
        &mut self,
        ui: &mut egui::Ui,
        look: &Look,
        id: &str,
        actions: &[Value],
        space: f32,
    ) {
        let side = if space < 470. {
            74.
        } else if space < 645. {
            82.
        } else {
            (ui.available_width() * 0.26).clamp(86., 100.)
        };
        let indicator = self.key_appearance(ui, look, id, side);
        ui.separator();
        if indicator && actions.is_empty() {
            if labeled_button(
                ui,
                Icon::Phosphor("plus"),
                tr(self.es, "Add action"),
                look.accent,
                false,
                0.,
            )
            .clicked()
            {
                self.open_action_picker();
            }
            return;
        }
        let nav = actions.iter().any(|a| {
            matches!(
                a["fields"]["type"].as_str(),
                Some("enter_folder" | "return")
            )
        });
        ui.horizontal(|ui| {
            look.heading(ui, tr(self.es, "Actions"), 15.);
            egui::Frame::new()
                .fill(look.hover)
                .corner_radius(10.)
                .inner_margin(egui::Margin::symmetric(7, 3))
                .show(ui, |ui| {
                    ui.label(
                        egui::RichText::new(actions.len().to_string())
                            .size(12.)
                            .color(look.sub),
                    );
                });
            if !nav {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if labeled_button(
                        ui,
                        Icon::Phosphor("plus"),
                        tr(self.es, "Add"),
                        look.accent,
                        false,
                        0.,
                    )
                    .on_hover_text(tr(self.es, "Add action"))
                    .clicked()
                    {
                        self.open_action_picker();
                    }
                });
            }
        });
        if actions.is_empty() {
            ui.label(look.muted_text(tr(self.es, "This key has no actions yet.")));
        }
        let row_height = if space < 510. {
            46.
        } else if space <= 660. {
            52.
        } else {
            57.
        };
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing.y = if space < 560. { 5. } else { 7. };
            for display_index in 0..self.draft.order.len() {
                let index = self.draft.order[display_index];
                self.action_row(ui, look, &actions[index], display_index, row_height);
            }
        });
        self.behavior_controls(ui, look, actions);
    }

    fn open_action_picker(&mut self) {
        self.key_panel.page = Page::Adding;
        if !self.catalog.query.is_empty() {
            self.catalog.query.clear();
            self.catalog.entries.clear();
            self.catalog.next = None;
            self.catalog_more = false;
            self.catalog_due = Some(0);
        }
    }

    fn key_footer(&mut self, ui: &mut egui::Ui, look: &Look, actions: &[Value], height: f32) {
        let dirty = self.key_changes().any();
        let kind = actions.first().and_then(|a| a["fields"]["type"].as_str());
        let top = ui.next_widget_position();
        ui.painter().hline(
            top.x..=top.x + ui.available_width(),
            top.y,
            egui::Stroke::new(1., look.line),
        );
        ui.allocate_ui_with_layout(
            egui::vec2(ui.available_width(), height),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.set_min_height(height);
                ui.spacing_mut().item_spacing.x = 5.;
                ui.spacing_mut().button_padding.x = 8.;
                if kind != Some("return")
                    && icon_button(
                        ui,
                        look,
                        Icon::Phosphor("trash"),
                        tr(self.es, "Delete (Del; Ctrl+Z brings it back)"),
                    )
                    .clicked()
                {
                    self.delete_selected();
                }
                if !dirty && let Some(source) = commands::folder_destination(actions) {
                    self.move_folder_button(ui, look, source);
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if dirty {
                        if ui
                            .add(
                                look.primary(tr(self.es, "Save"))
                                    .min_size(egui::vec2(0., 36.)),
                            )
                            .clicked()
                        {
                            self.save();
                        }
                        if !self.key_panel.leave.asking(true)
                            && ui
                                .add(
                                    egui::Button::new(tr(self.es, "Discard"))
                                        .frame_when_inactive(false),
                                )
                                .clicked()
                        {
                            self.discard_key_changes();
                        }
                    } else if let Some(kind) = kind {
                        let (icon, label) = match kind {
                            "enter_folder" => ("folder-open", "Open folder"),
                            "return" => ("arrow-left", "Back"),
                            _ => ("play", "Try"),
                        };
                        if labeled_button(
                            ui,
                            Icon::Phosphor(icon),
                            tr(self.es, label),
                            look.text,
                            true,
                            0.,
                        )
                        .on_hover_text(tr(self.es, "Run this key now (or double-click it)"))
                        .clicked()
                        {
                            self.try_selected(ui.ctx());
                        }
                    }
                });
            },
        );
    }

    pub(super) fn queue_history(&mut self, request: crate::Request) {
        if let Some(ticket) = self.queue_edit(request) {
            self.pending_history.insert(
                ticket,
                PendingHistory {
                    key: (self.selection, self.draft.snapshot()),
                    action: self.key_panel.action_edit(),
                    image_generation: self.icon_library.generation(),
                },
            );
        }
    }
    pub(super) fn history_unknown(&mut self, pending: PendingHistory) {
        let (selection, previous) = pending.key;
        self.ahead.forget_inspections();
        self.readback_base = if selection == self.selection && previous.id == self.draft.id {
            Some(previous)
        } else {
            self.draft_baseline().map(Draft::load)
        };
    }
    pub(super) fn retain_rejected_save(&mut self, sent: Draft) {
        self.readback_base = Some(match (&self.readback_base, self.draft_baseline()) {
            (Some(base), Some(source)) => {
                let published = Draft::load(source);
                sent.edits_after(self.confirmed_save().unwrap_or(&published), base)
            }
            _ => sent,
        });
    }
    pub(super) fn apply_history(&mut self, pending: PendingHistory) {
        let (selection, previous) = pending.key;
        self.ahead.forget_inspections();
        self.clear_save_results();
        let Some(published) = self.draft_baseline().map(Draft::load) else {
            return;
        };
        if self.selection != selection || previous.id != self.draft.id {
            self.readback_base = Some(published);
            return;
        }
        let current = self.draft.snapshot();
        self.rebase_pending_history(&previous, &published);
        self.draft = current.edits_after(&previous, &published);
        for (selection, sent) in self.saves.values_mut().map(|save| &mut save.key) {
            if *selection == self.selection && sent.id == current.id {
                self.draft = current.edits_after(sent, &self.draft);
                *sent = sent.edits_after(&previous, &published);
            }
        }
        self.readback_base = Some(previous.edits_after(&current, &published));
        if self.key_panel.action_edit() == pending.action {
            self.key_panel = KeyPanel::default();
        }
        if pending.image_generation == self.icon_library.generation() {
            self.discard_image_draft();
            self.icon_library.discard_choice();
        } else {
            self.appearance_retry = None;
            self.discard_unused_imports();
        }
    }
    fn discard_key_changes(&mut self) {
        if self.readback_base.is_some()
            || self.uncertain_saves().next().is_some()
            || self
                .current_saves()
                .any(|save| save.visual_changed || save.actions_changed)
        {
            self.change_selection(self.selected_slot, self.selected());
            self.force = true;
            return;
        }
        let state = self.draft.state.clone();
        self.key_panel = KeyPanel::default();
        self.discard_image_draft();
        self.icon_library.reset();
        self.draft = self
            .confirmed_save()
            .cloned()
            .or_else(|| self.inspection.as_ref().map(Draft::load))
            .unwrap_or_default();
        if let Some(state) = state
            && self.draft.visual_type.is_some()
        {
            self.draft.select_state(state);
            self.draft.state_initialized = true;
        }
        for pending in self.pending_history.values_mut() {
            let (selection, previous) = &mut pending.key;
            if *selection == self.selection && previous.id == self.draft.id {
                *previous = self.draft.snapshot();
            }
        }
    }
}
#[cfg(test)]
mod tests;

#[cfg(test)]
fn brightness_key() -> App {
    use serde_json::json;
    let root =
        std::env::temp_dir().join(format!("rad-brightness-inspector-{}", std::process::id()));
    let mut app = App::with_preferences_path(root, None);
    app.es = crate::preferences::Language::En;
    app.inspection = Some(crate::session::Inspection {
        button: json!({"id":"b2","fields":{"name":"Light","mode":"sequential","gesture":"press"}}),
        appearance: json!({"text":"","image":null,"text_position":"bottom"}),
        actions: vec![
            json!({"id":"a3","fields":{"type":"brightness","parameters":{"direction":"increase"}}}),
        ],
    });
    app.draft = Draft::load(app.inspection.as_ref().unwrap());
    app
}

#[cfg(test)]
mod brightness_tests {
    use super::brightness_key as app;
    use super::*;
    use serde_json::json;
    #[test]
    fn changing_brightness_direction_is_an_unsaved_draft_until_one_atomic_save() {
        let mut app = app();
        assert!(!app.unsaved());
        app.draft.brightness_directions[0] = rad_api::BrightnessDirection::Decrease;
        assert!(app.unsaved());
        let (sent, received) = std::sync::mpsc::channel();
        app.worker = super::super::reload_tests::worker(move |job| {
            if let Job::Request(request) = job {
                sent.send(request.arguments()).unwrap();
            }
            crate::native::Event {
                paste: false,
                plugin_apply: false,
                plugin_admin: false,
                plugin_manifest: false,
                plugin_dependencies: false,
                plugin_form: false,
                plugin_visual: false,
                background: false,
                connected: false,
                transfer_job: false,
                result: Err(crate::session::Error::protocol()),
            }
        });
        assert!(
            received.try_recv().is_err(),
            "a direction draft sends nothing"
        );
        app.save();
        let request = received
            .recv_timeout(std::time::Duration::from_secs(2))
            .unwrap();
        let changes = request["changes"].as_array().unwrap();
        assert_eq!(
            changes
                .iter()
                .filter(|edit| edit["id"] == "a3")
                .collect::<Vec<_>>(),
            vec![
                &json!({"kind":"set","id":"a3","field":"parameters","value":{"direction":"decrease"}})
            ]
        );
        assert!(app.unsaved(), "sending a request is not a publication");
    }
    #[test]
    fn hidden_plugin_text_returns_in_preview_before_saving_and_states_ignore_it() {
        let mut app = app();
        app.plugins.visuals.insert(
            "b2".into(),
            super::super::plugins::Face {
                visual_state: None,
                revision: "1".into(),
                state: "current".into(),
                text: Some(String::new()),
                source_text: Some("Playing".into()),
                style: rad_api::TextStyle {
                    position: Some(rad_api::TextPosition::Hidden),
                    ..Default::default()
                },
                color: None,
                texture: None,
                usability: Default::default(),
                broken_image: false,
            },
        );
        app.draft.style.position = Some(rad_api::TextPosition::Hidden);
        app.draft.text = "Preserved".into();
        assert_eq!(app.draft_resolved_text().text, "");
        assert_eq!(app.draft.text, "Preserved");
        app.draft.style.position = Some(rad_api::TextPosition::Top);
        assert_eq!(app.draft_resolved_text().text, "Playing");
        app.draft.select_state("off".into());
        assert_eq!(app.draft_resolved_text().text, "");
        app.draft.text = "Quiet".into();
        assert_eq!(app.draft_resolved_text().text, "Quiet");
    }
}
