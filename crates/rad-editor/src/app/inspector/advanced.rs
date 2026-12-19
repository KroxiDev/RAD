use crate::{
    app::{App, Draft, look::Look, string, tr},
    commands,
};
use eframe::egui;
use serde_json::{Value, json};

fn permissions(value: &Value) -> rad_api::LocalPermissions {
    if value["inherit"] == true {
        rad_api::LocalPermissions::Inherit(true)
    } else {
        let own = &value["own"];
        rad_api::LocalPermissions::Own(rad_api::Permissions {
            consult: own["consult"].as_bool().unwrap_or(true),
            modify: own["modify"].as_bool().unwrap_or(true),
            execute: own["execute"].as_bool().unwrap_or(false),
        })
    }
}

impl Draft {
    fn pending_permissions(&self) -> impl Iterator<Item = (&str, &Value)> {
        self.source
            .iter()
            .flat_map(|source| {
                let key = std::iter::once((
                    self.id.as_str(),
                    &self.permissions,
                    &source.button["fields"]["permissions"],
                ));
                let actions = self
                    .action_ids
                    .iter()
                    .zip(&self.action_permissions)
                    .zip(&source.actions)
                    .map(|((id, edited), published)| {
                        (id.as_str(), edited, &published["fields"]["permissions"])
                    });
                key.chain(actions)
            })
            .filter_map(|(id, edited, published)| {
                (edited != published && permissions(edited) != permissions(published))
                    .then_some((id, edited))
            })
    }

    pub(super) fn permissions_changed(&self) -> bool {
        self.pending_permissions().next().is_some()
    }

    pub(in crate::app) fn retain_permissions(&mut self, edited: &Self) {
        if self.id != edited.id {
            return;
        }
        for (id, value) in edited.pending_permissions() {
            if id == self.id {
                self.permissions = value.clone();
            } else if let Some(index) = self.action_ids.iter().position(|key| key == id) {
                self.action_permissions[index] = value.clone();
            }
        }
    }
}

impl App {
    pub(super) fn advanced(&mut self, ui: &mut egui::Ui, look: &Look, id: &str, actions: &[Value]) {
        let es = self.es;
        ui.label(look.muted_text(tr(es, "Name")))
            .on_hover_text(tr(es, "Shown on the key while it has no text of its own"));
        ui.add(
            look.field(&mut self.draft.name, "")
                .desired_width(f32::INFINITY),
        );
        ui.label(look.muted_text(tr(es, "Automation may")))
            .on_hover_text(tr(es, "What rad-cli and scripts may do with this key"));
        let published = self
            .inspection
            .as_ref()
            .map(|view| &view.button["fields"]["permissions"])
            .unwrap_or(&Value::Null);
        if let Some(request) = permission_ui(ui, id, &mut self.draft.permissions, published, es) {
            self.send(request);
        }
        ui.separator();
        look.heading(ui, tr(es, "Copy or move"), 15.);
        ui.horizontal_wrapped(|ui| {
            ui.label(look.muted_text(tr(es, "to folder ID")));
            ui.add(look.field(&mut self.move_folder, "").desired_width(72.));
            ui.label(look.muted_text(tr(es, "key")));
            let mut key = self.move_position + 1;
            ui.add(egui::DragValue::new(&mut key).range(1..=32));
            self.move_position = key - 1;
        });
        ui.horizontal_wrapped(|ui| {
            if ui.button(tr(es, "Duplicate")).clicked() {
                self.send(crate::Request::Duplicate {
                    id: id.into(),
                    folder_id: self.move_folder.clone(),
                    position: self.move_position,
                    replace: false,
                });
            }
            if let Some(request) =
                commands::move_folder(actions, &self.move_folder, self.move_position)
                && ui.button(tr(es, "Move folder")).clicked()
            {
                self.send(request);
            }
        });
        ui.separator();
        ui.collapsing(tr(es, "Identifiers and action permissions"), |ui| {
            let copy = |ui: &mut egui::Ui, label: &str, value: &str| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(look.muted_text(label));
                    ui.monospace(value);
                    if ui.small_button(tr(es, "Copy")).clicked() {
                        ui.ctx().copy_text(value.to_owned());
                    }
                });
            };
            copy(ui, tr(es, "Key"), id);
            copy(ui, tr(es, "Folder"), &self.folder().unwrap_or_default());
            for (index, action) in actions.iter().enumerate() {
                let action_id = string(&action["id"]);
                ui.separator();
                copy(ui, tr(es, "Action"), &action_id);
                if action["fields"]["type"] == "launcher" {
                    ui.label(look.muted_text(tr(es, "Application ID")));
                    ui.add(
                        look.field(&mut self.draft.entries[index], "")
                            .desired_width(f32::INFINITY),
                    );
                }
                if let Some(request) = permission_ui(
                    ui,
                    &action_id,
                    &mut self.draft.action_permissions[index],
                    &action["fields"]["permissions"],
                    es,
                ) {
                    self.send(request);
                }
            }
            ui.separator();
            ui.label(look.muted_text(tr(es, "Image reference")));
            ui.add(
                look.field(&mut self.draft.image, "")
                    .desired_width(f32::INFINITY),
            );
            if ui.button(tr(es, "Reload draft")).clicked() {
                self.inspect_needed = true;
            }
        });
    }
}

fn permission_ui(
    ui: &mut egui::Ui,
    target: &str,
    value: &mut Value,
    published: &Value,
    es: crate::preferences::Language,
) -> Option<crate::Request> {
    let mut inherit = value["inherit"] == true;
    let mut next = value.clone();
    let mut changed = false;
    let mut apply = false;
    ui.horizontal(|ui| {
        changed = ui.checkbox(&mut inherit, tr(es, "Inherit")).changed();
        if permissions(value) != permissions(published) {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                apply = ui.small_button(tr(es, "Apply permissions")).clicked();
            });
        }
    });
    ui.horizontal_wrapped(|ui| {
        for (field, key, en) in [
            (commands::PermissionField::Consult, "consult", "Consult"),
            (commands::PermissionField::Modify, "modify", "Modify"),
            (commands::PermissionField::Execute, "execute", "Execute"),
        ] {
            let mut enabled = next["own"][key].as_bool().unwrap_or(key != "execute");
            if ui
                .add_enabled(!inherit, egui::Checkbox::new(&mut enabled, tr(es, en)))
                .changed()
            {
                next = commands::permission_change(&next, field, enabled);
                changed = true;
            }
        }
    });
    if changed {
        *value = if inherit {
            json!({"inherit":true})
        } else if next["own"].is_object() {
            next
        } else {
            json!(permissions(&Value::Null))
        };
    }
    apply.then(|| crate::Request::SetPermissions {
        target: target.to_owned(),
        value: permissions(value),
    })
}
