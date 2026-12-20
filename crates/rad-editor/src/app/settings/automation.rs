use super::{App, Icon, Look, Screen, Section, layout, tr};
use crate::app::{ahead::Ahead, folder_picker};
use crate::{
    Request,
    commands::PermissionField,
    native::Reply,
    preferences::Language,
    session::{Board, Error, Inspection},
};
use eframe::egui;
use rad_api::{LocalPermissions, Permissions};
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Default)]
pub(in crate::app) enum PermissionSave {
    #[default]
    Idle,
    Sending {
        ticket: u64,
        target: String,
    },
    ReadingGlobal {
        confirmed: bool,
    },
}

impl PermissionSave {
    pub(super) fn busy(&self) -> bool {
        !matches!(self, Self::Idle)
    }

    pub(super) fn reading(&self) -> bool {
        matches!(self, Self::ReadingGlobal { .. })
    }

    pub(in crate::app) fn connected(&mut self) {
        if !self.busy() {
            *self = Self::ReadingGlobal { confirmed: false };
        }
    }

    pub(in crate::app) fn lost(&mut self) {
        if let Self::Sending { target, .. } = self {
            *self = if target == "global" {
                Self::ReadingGlobal { confirmed: false }
            } else {
                Self::Idle
            };
        }
    }
}

#[derive(Default)]
pub(in crate::app) struct Exceptions {
    open: bool,
    retried_mismatch: bool,
    folder: Option<String>,
    key: Option<String>,
    changes: BTreeMap<String, LocalPermissions>,
}

impl Exceptions {
    pub(in crate::app) fn browsing(&self, screen: Screen) -> Option<&str> {
        if self.open && screen == Screen::Settings(Section::Automation) {
            self.folder.as_deref()
        } else {
            None
        }
    }

    fn select_target(
        &mut self,
        ui: &mut egui::Ui,
        look: &Look,
        es: Language,
        board: &Board,
        ahead: &Ahead,
    ) -> bool {
        let mut next = None;
        let enabled = !self.dirty();
        let mut folder = |ui: &mut egui::Ui| {
            copy_id(
                ui,
                look,
                es,
                tr(es, "Folder"),
                board.folder["id"].as_str().unwrap_or_default(),
            );
            ui.add_enabled_ui(enabled, |ui| {
                next = folder_picker::choose(ui, look, es, board, ahead, None);
            });
        };
        let mut key = |ui: &mut egui::Ui| {
            ui.horizontal(|ui| {
                ui.set_min_height(ui.spacing().interact_size.y);
                ui.strong(tr(es, "Key"));
            });
            ui.add_enabled_ui(enabled, |ui| self.choose_key(ui, look, es, board));
        };
        layout::card(ui, look, |ui| {
            ui.add_space(12.);
            if ui.available_width() >= 460. {
                ui.spacing_mut().item_spacing.x = 16.;
                ui.columns(2, |columns| {
                    folder(&mut columns[0]);
                    key(&mut columns[1]);
                });
            } else {
                folder(ui);
                ui.add_space(8.);
                key(ui);
            }
            ui.add_space(12.);
        });
        if let Some(folder) = next {
            self.folder = Some(folder);
            self.key = None;
            ui.ctx().request_repaint();
            return true;
        }
        false
    }

    fn choose_key(&mut self, ui: &mut egui::Ui, look: &Look, es: Language, board: &Board) {
        let chosen = board
            .buttons
            .iter()
            .find(|key| key.entity["id"].as_str() == self.key.as_deref());
        if board.buttons.is_empty() {
            ui.label(look.muted_text(tr(es, "No keys in this folder")));
            return;
        }
        let label = chosen
            .map(|key| folder_picker::key_label(&key.entity))
            .unwrap_or_else(|| tr(es, "Choose a key").to_owned());
        layout::combo("automation-key", ui.available_width(), look)
            .selected_text(&label)
            .show_ui(ui, |ui| {
                for key in &board.buttons {
                    let id = key.entity["id"].as_str();
                    if ui
                        .selectable_label(
                            id == self.key.as_deref(),
                            folder_picker::key_label(&key.entity),
                        )
                        .clicked()
                    {
                        self.key = id.map(str::to_owned);
                    }
                }
            })
            .response
            .on_hover_text(&label);
    }

    pub(super) fn dirty(&self) -> bool {
        !self.changes.is_empty()
    }

    fn missing(&mut self, ui: &mut egui::Ui, look: &Look, es: Language, view: Option<&Inspection>) {
        let present = |id: &str| {
            view.is_some_and(|view| {
                view.button["id"] == id
                    || view.actions.iter().any(|action| {
                        action["id"] == id && action["fields"]["parent_id"] == view.button["id"]
                    })
            })
        };
        if self.changes.keys().any(|id| !present(id)) {
            ui.horizontal_wrapped(|ui| {
                ui.colored_label(look.warn, tr(es, "The key or action is no longer here."));
                if ui.add(look.dangerous(tr(es, "Discard"))).clicked() {
                    self.changes.retain(|id, _| present(id));
                }
            });
        }
    }

    fn controls(
        &mut self,
        ui: &mut egui::Ui,
        look: &Look,
        es: Language,
        entity: &Value,
        label: &str,
        parent: Permissions,
    ) -> Option<(String, LocalPermissions)> {
        let id = entity["id"].as_str()?;
        let fields = &entity["fields"];
        let published: LocalPermissions =
            serde_json::from_value(fields["permissions"].clone()).ok()?;
        let effective: Permissions =
            serde_json::from_value(fields["effective_permissions"].clone()).ok()?;
        let draft = self.changes.get(id).unwrap_or(&published);
        let mut inherit = matches!(draft, LocalPermissions::Inherit(true));
        ui.add_space(12.);
        copy_id(ui, look, es, label, id);
        let binding = if fields["parent_id"].is_string() {
            tr(es, "Use key permissions")
        } else {
            tr(es, "Use global permissions")
        };
        let inline = ui.available_width() >= 500.;
        if !inline {
            ui.checkbox(&mut inherit, binding);
        }
        let shown = ui
            .horizontal_wrapped(|ui| {
                if inline {
                    let response = ui.checkbox(&mut inherit, binding);
                    ui.add_space((200. - response.rect.width()).max(8.));
                    ui.spacing_mut().item_spacing.x = 20.;
                }
                let mut shown = match (inherit, draft) {
                    (true, _) if matches!(published, LocalPermissions::Own(_)) => parent,
                    (false, LocalPermissions::Own(own)) => *own,
                    _ => effective,
                };
                for (field, en, value) in [
                    (PermissionField::Consult, "Consult", shown.consult),
                    (PermissionField::Modify, "Modify", shown.modify),
                    (PermissionField::Execute, "Execute", shown.execute),
                ] {
                    let mut enabled = value;
                    if ui
                        .add_enabled(!inherit, egui::Checkbox::new(&mut enabled, tr(es, en)))
                        .changed()
                    {
                        field.set(&mut shown, enabled);
                    }
                }
                shown
            })
            .inner;
        let draft = if inherit {
            LocalPermissions::Inherit(true)
        } else {
            LocalPermissions::Own(shown)
        };
        let mut request = None;
        if draft == published {
            self.changes.remove(id);
        } else {
            self.changes.insert(id.to_owned(), draft.clone());
            ui.add_space(6.);
            ui.horizontal_wrapped(|ui| {
                if ui.add(look.primary(tr(es, "Apply permissions"))).clicked() {
                    request = Some((id.to_owned(), draft));
                }
                if ui.button(tr(es, "Discard")).clicked() {
                    self.changes.remove(id);
                }
            });
        }
        ui.add_space(12.);
        request
    }
}

fn copy_id(ui: &mut egui::Ui, look: &Look, es: Language, title: &str, id: &str) {
    ui.horizontal_wrapped(|ui| {
        ui.label(egui::RichText::new(title).strong());
        ui.label(look.muted_text(id).monospace());
        if ui.small_button(tr(es, "Copy")).clicked() {
            ui.ctx().copy_text(id.to_owned());
        }
    });
}

impl App {
    pub(in crate::app) fn permission_result(&mut self, ticket: u64, result: &Result<Reply, Error>) {
        let PermissionSave::Sending {
            ticket: sent,
            target,
        } = &self.permission_save
        else {
            return;
        };
        if ticket != *sent {
            return;
        }
        if matches!(result, Err(error) if error.unknown) {
            self.permission_save.lost();
            self.ahead.forget_inspections();
            self.inspect_needed = self.selected().is_some();
            return;
        }
        if matches!(result, Ok(Reply::Response { response, .. }) if response.status == rad_api::Status::Applied)
        {
            if target == "global" {
                self.permission_save = PermissionSave::ReadingGlobal { confirmed: true };
                return;
            }
            self.exceptions.changes.remove(target);
        }
        self.permission_save = PermissionSave::Idle;
    }

    pub(in crate::app) fn refresh_permissions(&mut self, published: &Value, has_board: bool) {
        if !published.is_object() {
            return;
        }
        if matches!(
            self.permission_save,
            PermissionSave::ReadingGlobal { confirmed: true }
        ) || self.global_permissions["own"] == self.status["global_permissions"]
        {
            self.global_permissions["own"] = published.clone();
        }
        if self.permission_save.reading() {
            self.permission_save = PermissionSave::Idle;
            if !has_board
                && (self.exceptions.open || self.exceptions.dirty())
                && self
                    .board
                    .as_ref()
                    .is_none_or(|board| !self.ahead.follows(board))
            {
                self.retry_automation_board();
            }
        }
    }

    pub(super) fn save_permissions(&mut self, target: String, value: LocalPermissions) {
        if self.permission_save.busy() {
            return;
        }
        let request = Request::SetPermissions {
            target: target.clone(),
            value,
        };
        let ticket = self.save_ticket;
        self.save_ticket = self.save_ticket.wrapping_add(1);
        if self.command(crate::native::Job::Save { ticket, request }) {
            self.permission_save = PermissionSave::Sending { ticket, target };
        }
    }

    fn retry_automation(&mut self) {
        self.overview_due = true;
        self.retry_automation_board();
    }

    fn retry_automation_board(&mut self) {
        self.force = true;
        self.inspect_needed |= self.control.selected().is_some_and(|key| {
            self.board
                .as_ref()
                .is_none_or(|board| self.ahead.inspection(board, key).is_none())
        });
        self.ahead.retry_missing();
    }

    fn automation_views_ready(&mut self, ui: &mut egui::Ui, look: &Look) -> bool {
        if self.permission_save.reading() {
            return false;
        }
        let active = self
            .board
            .as_ref()
            .filter(|board| self.ahead.follows(board));
        if active.is_some_and(|board| self.status["view_revision"] == board.folder["view_revision"])
        {
            self.exceptions.retried_mismatch = false;
            return true;
        }
        if self.connected
            && !self.worker.busy()
            && !self.force
            && !self.overview_due
            && !self.permission_save.busy()
        {
            if active.is_some() && !self.exceptions.retried_mismatch {
                self.exceptions.retried_mismatch = true;
                self.force = true;
                self.overview_due = true;
            } else {
                ui.colored_label(
                    look.warn,
                    tr(self.es, "Could not read the current permissions."),
                );
                if ui.button(tr(self.es, "Retry")).clicked() {
                    self.retry_automation();
                }
            }
        }
        false
    }

    pub(super) fn automation_exceptions(&mut self, ui: &mut egui::Ui, look: &Look) {
        let es = self.es;
        ui.add_space(14.);
        if crate::app::actions::header(
            ui,
            look,
            tr(es, "Exceptions and IDs"),
            Icon::Phosphor("faders-horizontal"),
            self.exceptions.open,
            true,
        )
        .clicked()
        {
            self.exceptions.open = !self.exceptions.open;
        }
        if !self.exceptions.open {
            if self.exceptions.dirty() {
                ui.colored_label(look.warn, tr(es, "Some changes are not applied"));
            }
            return;
        }
        if !self.automation_views_ready(ui, look) {
            return;
        }
        if self.exceptions.folder.is_none() {
            self.exceptions.folder = self.folder();
            self.exceptions.key = self.selected();
        }
        let Some(active) = self.board.as_ref() else {
            return;
        };
        let Some(folder) = self.exceptions.folder.as_deref() else {
            return;
        };
        let Some(board) = self.ahead.folder(active, folder) else {
            if !self.worker.busy() && self.ahead.attempted_folder(folder) {
                ui.colored_label(look.warn, tr(es, "Could not read this folder."));
                ui.horizontal_wrapped(|ui| {
                    if ui.button(tr(es, "Retry")).clicked() {
                        self.retry_automation();
                    }
                    let back = if self.exceptions.dirty() {
                        ui.add(look.dangerous(tr(es, "Discard")))
                    } else {
                        ui.button(tr(es, "Back to the active folder"))
                    };
                    if back.clicked() {
                        self.exceptions = Exceptions {
                            open: true,
                            ..Default::default()
                        };
                    }
                });
            }
            return;
        };
        let Ok(global) = serde_json::from_value(self.status["global_permissions"].clone()) else {
            return;
        };
        if self
            .exceptions
            .select_target(ui, look, es, board, &self.ahead)
        {
            return;
        }
        if !self.worker.busy() && self.ahead.incomplete(board) {
            ui.colored_label(look.warn, tr(es, "Some keys could not be read."));
            if ui.button(tr(es, "Retry")).clicked() {
                self.retry_automation();
                return;
            }
        }
        let Some(key) = self.exceptions.key.clone() else {
            return;
        };
        if !board.buttons.iter().any(|item| item.entity["id"] == key) {
            self.exceptions.missing(ui, look, es, None);
            if !self.exceptions.dirty() {
                self.exceptions.key = None;
            }
            return;
        }
        let Some(view) = self
            .ahead
            .inspection(board, &key)
            .filter(|v| v.button["fields"]["folder_id"] == board.folder["id"])
        else {
            return;
        };
        self.exceptions.missing(ui, look, es, Some(view));
        let Ok(parent) =
            serde_json::from_value(view.button["fields"]["effective_permissions"].clone())
        else {
            return;
        };
        let mut apply = None;
        ui.push_id(&key, |ui| {
            layout::card(ui, look, |ui| {
                apply = self
                    .exceptions
                    .controls(ui, look, es, &view.button, tr(es, "Key"), global);
            });
        });
        for (index, action) in view.actions.iter().enumerate() {
            let Some(kind) = action["fields"]["type"].as_str() else {
                continue;
            };
            if action["fields"]["parent_id"] != key {
                continue;
            }
            let title = format!(
                "{} {} · {}",
                tr(es, "Action"),
                index + 1,
                self.action_label(kind)
            );
            ui.push_id(action["id"].as_str(), |ui| {
                layout::card(ui, look, |ui| {
                    if let Some(request) = self
                        .exceptions
                        .controls(ui, look, es, action, &title, parent)
                    {
                        apply = Some(request);
                    }
                });
            });
        }
        if let Some((id, value)) = apply {
            self.save_permissions(id, value);
        }
    }
}
