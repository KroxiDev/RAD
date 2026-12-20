use crate::{
    app::{App, look::Look, tr},
    commands,
};
use eframe::egui;
use serde_json::Value;

impl App {
    pub(super) fn advanced(&mut self, ui: &mut egui::Ui, look: &Look, id: &str, actions: &[Value]) {
        let es = self.es;
        ui.label(look.muted_text(tr(es, "Name")))
            .on_hover_text(tr(es, "Shown on the key while it has no text of its own"));
        ui.add(
            look.field(&mut self.draft.name, "")
                .desired_width(f32::INFINITY),
        );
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
        for (index, action) in actions.iter().enumerate() {
            if action["fields"]["type"] == "launcher" {
                ui.label(look.muted_text(tr(es, "Application ID")));
                ui.add(
                    look.field(&mut self.draft.entries[index], "")
                        .desired_width(f32::INFINITY),
                );
            }
        }
        ui.label(look.muted_text(tr(es, "Image reference")));
        ui.add(
            look.field(&mut self.draft.image, "")
                .desired_width(f32::INFINITY),
        );
        if ui.button(tr(es, "Reload draft")).clicked() {
            self.inspect_needed = true;
        }
    }
}
