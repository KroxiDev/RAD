use super::{App, look::Look, tr};
use crate::{
    native::{Job, TransferKind},
    recovery::{Action, Mode, Screen},
};
use eframe::egui;
use serde_json::Value;

const WIDTH: f32 = 440.;

impl App {
    pub(super) fn enter_recovery(&mut self) {
        if !self.recovery.is_normal() {
            return;
        }
        self.icon_library.reset();
        self.recent_log.dismiss();
        self.pending_paste = None;
        self.recovery = Mode::Asking;
        self.recovery_due = true;
        self.recovery_reset_confirm = false;
        self.restore_token = None;
        self.force = false;
        self.overview_due = false;
        self.result_due = false;
        self.inspect_needed = false;
        self.catalog_due = None;
        self.catalog_read = None;
        self.app_picker = Default::default();
        self.machine_due = false;
        if self.navigation.screen()
            != crate::screens::Screen::Settings(crate::screens::Section::Updates)
        {
            self.navigation.discard();
        }
        self.say("");
    }
    pub(super) fn leave_recovery(&mut self, message: &str) {
        self.recovery = Mode::Normal;
        self.recovery_due = false;
        self.recovery_reset_confirm = false;
        self.restore_token = None;
        self.restore_summary.clear();
        self.transfer_active = false;
        self.plugins.reconnect();
        self.credentials.clear();
        self.status = Value::Null;
        self.board = None;
        self.machine = None;
        self.force = true;
        self.overview_due = true;
        self.catalog_due = Some(0);
        self.machine_due = true;
        self.confirm(message);
    }
    pub(super) fn recovery_response(
        &mut self,
        operation: &str,
        response: &rad_client::response::Response,
    ) -> bool {
        let applied = response.status == rad_client::response::Status::Applied;
        match operation {
            "recovery" => {
                if let Ok(view) = serde_json::to_value(&response.data) {
                    self.recovery = Mode::Active(Screen::from_value(&view));
                }
            }
            "recovery_reset" if applied => {
                self.leave_recovery(tr(self.es, "Started with an empty configuration"));
            }
            "restore_commit" if applied && !self.recovery.is_normal() => {
                self.leave_recovery(tr(self.es, "Configuration restored"));
            }
            _ => return false,
        }
        true
    }
    pub(super) fn recovery_view(&mut self, ui: &mut egui::Ui, look: &Look) {
        egui::Panel::top("bar")
            .frame(look.panel(look.surface, 10))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new(tr(self.es, "RAD")).heading());
                    if ui.button(tr(self.es, "Updates")).clicked() {
                        self.open_settings(crate::screens::Section::Updates);
                    }
                });
            });
        egui::Panel::bottom("status")
            .frame(
                look.panel(look.surface, 4)
                    .inner_margin(egui::Margin::symmetric(14, 5)),
            )
            .show_separator_line(false)
            .show(ui, |ui| {
                if self.prepare_status(ui) {
                    self.status_line(ui, look);
                }
            });
        egui::CentralPanel::default()
            .frame(look.panel(look.background, 24))
            .show(ui, |ui| {
                ui.vertical_centered(|ui| match self.recovery.clone() {
                    Mode::Active(screen) => {
                        ui.set_max_width(WIDTH);
                        self.recovery_screen(ui, look, &screen);
                    }
                    _ => {
                        ui.spinner();
                    }
                })
            });
    }
    fn recovery_screen(&mut self, ui: &mut egui::Ui, look: &Look, screen: &Screen) {
        ui.label(egui::RichText::new(screen.title(self.es)).heading());
        ui.add_space(12.);
        if screen.offers(Action::Restore) {
            let restore_path = self.backup_field(ui, look);
            let restore = ui.add_enabled(
                !self.transfer_active && restore_path.is_some(),
                look.primary(Action::Restore.label(self.es)),
            );
            if restore.clicked()
                && let Some(path) = restore_path
                && self.command(Job::Transfer {
                    path,
                    kind: TransferKind::Restore,
                })
            {
                self.transfer_active = true;
            }
            self.restore_confirmation(ui, look);
            ui.add_space(8.);
        }
        if screen.offers(Action::Reset) {
            if self.recovery_reset_confirm {
                ui.label(look.muted_text(tr(
                    self.es,
                    "This starts again with an empty configuration. The damaged file is kept aside.",
                )));
                ui.horizontal(|ui| {
                    if ui
                        .add(look.dangerous(tr(self.es, "Yes, start over")))
                        .clicked()
                    {
                        self.send(crate::Request::RecoveryReset { confirm: true });
                        self.recovery_reset_confirm = false;
                    }
                    if ui.button(tr(self.es, "Cancel")).clicked() {
                        self.recovery_reset_confirm = false;
                    }
                });
            } else if ui
                .add(look.dangerous(Action::Reset.label(self.es)))
                .clicked()
            {
                self.recovery_reset_confirm = true;
            }
            ui.add_space(8.);
        }
        if screen.offers(Action::Details) {
            super::clipboard::diagnostic(
                ui,
                self.es,
                &mut self.copied_key,
                "recovery",
                &screen.details(self.es),
            );
        }
    }
}
