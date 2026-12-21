use super::{
    App,
    look::{Icon, Look, paint_icon},
    tr,
};
use crate::{
    native::{Job, TransferKind},
    plugins::FormTarget,
    screens::{Screen, Section},
};
use eframe::egui;
use serde_json::json;
use std::path::PathBuf;

const WIDTH: f32 = 740.;
pub(super) mod automation;
mod device;
pub(super) mod layout;
mod navigation;

impl App {
    /// Shows a section of the settings; coming from the keys, the drafts start from what the
    /// runtime last published.
    pub(super) fn open_settings(&mut self, mut section: Section) {
        if section != Section::Updates && self.key_form_open() {
            if self.navigation.screen() != Screen::Keys {
                self.leave_settings();
                if self.navigation.screen() != Screen::Keys {
                    return;
                }
            }
            self.leave_key_form();
            if self.key_form_open() {
                if self.connected {
                    return;
                }
                section = Section::Updates;
            }
        }
        if self.navigation.screen() == Screen::Settings(Section::Updates)
            && section != Section::Updates
            && !self.updates.leave()
        {
            return;
        }
        if self.navigation.screen() == Screen::Keys {
            self.custom_sleep = false;
            self.settings = self.status["settings"].clone();
            self.global_permissions = json!({"own":self.status["global_permissions"]});
        }
        if section == Section::Updates
            && self.navigation.screen() != Screen::Settings(Section::Updates)
        {
            self.updates.enter();
            self.update_outcome_asked = false;
        }
        if self.navigation.screen() != Screen::Settings(section) {
            self.recent_log.dismiss();
        }
        self.navigation.open(section);
    }
    pub(super) fn general_unapplied(&self) -> bool {
        !self.status["settings"].is_null() && self.settings != self.status["settings"]
    }
    pub(super) fn permissions_unapplied(&self) -> bool {
        self.global_permissions_unapplied() || self.exceptions.dirty()
    }
    fn global_permissions_unapplied(&self) -> bool {
        !self.status["global_permissions"].is_null()
            && self.global_permissions["own"] != self.status["global_permissions"]
    }
    pub(super) fn plugin_settings_unapplied(&self) -> bool {
        let settings = matches!(self.plugins.form, Some((FormTarget::Settings(_), _)));
        (settings && self.plugins.form_edited())
            || ((settings || self.plugins.dependency_credentials.is_some())
                && self.credentials.editing())
    }
    pub(super) fn settings_unapplied(&self) -> bool {
        self.general_unapplied() || self.permissions_unapplied() || self.plugin_settings_unapplied()
    }
    pub(super) fn escape_settings(&mut self) {
        if let Screen::Settings(section) = self.navigation.screen() {
            if self.navigation.asking(self.settings_unapplied()) || self.leaving_plugin() {
                self.navigation.open(section);
                self.form_leave.reset();
            } else if section == Section::Backup && self.restore_token.is_some() {
                self.restore_token = None;
            } else if section == Section::Plugins && self.plugins.page_id().is_some() {
                self.close_plugin_page();
            } else {
                self.leave_settings();
            }
        }
    }
    fn leaving_plugin(&self) -> bool {
        self.navigation.screen() == Screen::Settings(Section::Plugins)
            && self.form_leave.asking(self.plugin_settings_unapplied())
    }
    pub(super) fn leave_settings(&mut self) {
        if self.navigation.screen() == Screen::Settings(Section::Updates) {
            if self.updates.relaying() {
                return;
            }
            if self.updates.installation() == &crate::updates::Installation::Confirming {
                self.updates.cancel_confirmation();
                return;
            }
        }
        let unapplied = self.settings_unapplied();
        if self.navigation.back(unapplied) {
            self.settings_closed();
        }
    }
    fn discard_settings(&mut self) {
        self.navigation.discard();
        self.settings_closed();
    }
    fn settings_closed(&mut self) {
        self.updates.leave();
        self.update_outcome_asked = false;
        self.settings = self.status["settings"].clone();
        self.global_permissions = json!({"own":self.status["global_permissions"]});
        self.exceptions = Default::default();
        self.discard_plugin_page();
    }
    pub(super) fn settings_screen(&mut self, ui: &mut egui::Ui, look: &Look) {
        self.settings_bar(ui, look);
        if self.restore_token.is_some()
            && matches!(self.navigation.screen(),Screen::Settings(section) if section != Section::Backup)
        {
            self.pending_restore(ui, look);
        }
        let Screen::Settings(section) = self.navigation.screen() else {
            return;
        };
        let leaving = self.navigation.asking(self.settings_unapplied());
        if leaving || self.leaving_plugin() {
            egui::Panel::top("settings-discard")
                .frame(look.panel(look.surface, 10))
                .show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.colored_label(look.warn, tr(self.es, "Some changes are not applied"));
                        if ui.button(tr(self.es, "Keep editing")).clicked() {
                            self.navigation.open(section);
                            self.form_leave.reset();
                        }
                        if ui.add(look.dangerous(tr(self.es, "Discard"))).clicked() {
                            if leaving {
                                self.discard_settings();
                            } else {
                                self.discard_plugin_page();
                            }
                        }
                    });
                });
        }
        if self.prepare_status(ui) {
            egui::Panel::bottom("status")
                .frame(
                    look.panel(look.surface, 4)
                        .inner_margin(egui::Margin::symmetric(14, 5)),
                )
                .show_separator_line(false)
                .show(ui, |ui| self.status_line(ui, look));
        }
        let width = ui.available_width();
        self.settings_navigation(ui, look, section);
        let Screen::Settings(section) = self.navigation.screen() else {
            return;
        };
        egui::CentralPanel::default()
            .frame(look.panel(look.background, 0))
            .show(ui, |ui| {
                let top = if width <= 850. || ui.available_height() < 600. {
                    15.
                } else if ui.available_height() < 760. {
                    28.
                } else {
                    (ui.available_height() * 0.05).clamp(32., 64.)
                };
                let ratio = if width <= 935. {
                    0.91
                } else if width <= 1150. {
                    0.87
                } else {
                    0.79
                };
                let page = if section == Section::Plugins {
                    self.plugins.page_id()
                } else {
                    None
                };
                egui::ScrollArea::vertical()
                    .id_salt(("preferences", section, page))
                    .auto_shrink(false)
                    .show(ui, |ui| {
                        ui.add_space(top);
                        let rect = ui.available_rect_before_wrap();
                        let body_width = (rect.width() * ratio).min(WIDTH);
                        let body = rect.shrink2(egui::vec2((rect.width() - body_width) * 0.5, 0.));
                        ui.scope_builder(egui::UiBuilder::new().max_rect(body), |ui| {
                            ui.set_width(body_width);
                            self.section_title(ui, look, section);
                            ui.add_space(if top < 20. { 6. } else { 17. });
                            self.settings_section(ui, look, section);
                            ui.add_space(26.);
                        });
                    });
            });
        if !matches!(section, Section::Plugins | Section::Updates)
            && !self.credentials.editing()
            && self.plugins.dependency_credentials.take().is_some()
        {
            self.credentials.clear();
        }
    }
    fn section_title(&mut self, ui: &mut egui::Ui, look: &Look, section: Section) {
        let save_label = match section {
            Section::General if self.general_unapplied() => Some("Save settings"),
            Section::Automation
                if self.global_permissions_unapplied()
                    && !self.permission_save.busy()
                    && !self.transfer_active =>
            {
                Some("Apply global permissions")
            }
            _ => None,
        };
        let narrow = ui.available_width() < 465.;
        let rtl = egui::Layout::right_to_left(egui::Align::Center);
        ui.allocate_ui_with_layout(
            egui::vec2(ui.available_width(), 42.),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.set_min_height(42.);
                look.heading(ui, self.section_name(section), 26.);
                if !narrow && let Some(label) = save_label {
                    ui.with_layout(rtl, |ui| self.section_actions(ui, look, section, label));
                }
            },
        );
        if narrow && let Some(label) = save_label {
            ui.allocate_ui_with_layout(egui::vec2(ui.available_width(), 36.), rtl, |ui| {
                self.section_actions(ui, look, section, label);
            });
        }
    }

    fn section_actions(&mut self, ui: &mut egui::Ui, look: &Look, section: Section, label: &str) {
        ui.spacing_mut().interact_size.y = 36.;
        let permissions = section == Section::Automation;
        if self.connected && ui.add(look.primary(tr(self.es, label))).clicked() {
            if permissions {
                self.save_permissions(
                    "global".into(),
                    serde_json::from_value(self.global_permissions.clone())
                        .expect("permissions draft"),
                );
            } else {
                self.send(crate::Request::SetSettings {
                    changes: serde_json::from_value(self.settings.clone()).expect("settings draft"),
                });
            }
        }
        if !self.navigation.asking(self.settings_unapplied())
            && ui
                .add(egui::Button::new(tr(self.es, "Discard")).frame_when_inactive(false))
                .clicked()
        {
            if permissions {
                self.global_permissions = json!({"own":self.status["global_permissions"]});
            } else {
                self.settings = self.status["settings"].clone();
                self.custom_sleep = false;
            }
        }
    }

    fn settings_section(&mut self, ui: &mut egui::Ui, look: &Look, section: Section) {
        ui.add_enabled_ui(
            self.connected || matches!(section, Section::Application | Section::Updates),
            |ui| match section {
                Section::General => self.device(ui, look),
                Section::Application => self.application(ui, look),
                Section::Plugins => self.plugin_settings(ui, look),
                Section::Backup => self.backup(ui, look),
                Section::Automation => {
                    if (self.permission_save.reading()
                        || !self.status["global_permissions"].is_object())
                        && !self.worker.busy()
                        && !self.overview_due
                        && ui.button(tr(self.es, "Read permissions again")).clicked()
                    {
                        self.overview_due = true;
                    }
                    ui.add_enabled_ui(
                        !self.permission_save.busy() && !self.transfer_active,
                        |ui| self.automation(ui, look),
                    );
                }
                Section::Updates => self.updates_view(ui, look),
            },
        );
    }

    fn automation(&mut self, ui: &mut egui::Ui, look: &Look) {
        use crate::commands::{PermissionField, permission_change};
        ui.label(look.muted_text(tr(self.es, "Choose what scripts can do. Individual keys and actions can have their own permissions.")));
        if !self.global_permissions["own"].is_object() {
            return;
        }
        ui.add_space(6.);
        layout::card(ui, look, |ui| {
            for (field, key, title, help, icon) in [
                (
                    PermissionField::Consult,
                    "consult",
                    "Consult",
                    "Read the deck configuration.",
                    "eye",
                ),
                (
                    PermissionField::Modify,
                    "modify",
                    "Modify",
                    "Change keys, actions and folders.",
                    "pencil",
                ),
                (
                    PermissionField::Execute,
                    "execute",
                    "Execute",
                    "Run key actions.",
                    "play",
                ),
            ] {
                if key != "consult" {
                    layout::divider(ui, look);
                }
                let title = tr(self.es, title);
                let enabled = self.global_permissions["own"][key] == true;
                layout::row(
                    ui,
                    look,
                    Some(Icon::Phosphor(icon)),
                    title,
                    tr(self.es, help),
                    39.,
                    |ui| {
                        if layout::toggle(ui, look, title, enabled) {
                            self.global_permissions =
                                permission_change(&self.global_permissions, field, !enabled);
                        }
                    },
                );
            }
        });
        self.automation_exceptions(ui, look);
    }
    fn can_export(&self) -> bool {
        self.connected && self.recovery.is_normal() && !self.transfer_active && !self.updates.busy()
    }
    fn export_backup(&mut self, path: Option<PathBuf>) {
        if !self.can_export() {
            return;
        }
        if self.update_drafts() {
            self.warn(tr(
                self.es,
                "Save pending changes before exporting a backup.",
            ));
            return;
        }
        let job = match path {
            Some(path) => Job::Transfer {
                path,
                kind: TransferKind::Export,
            },
            None => Job::ExportBackup,
        };
        if self.command(job) {
            self.transfer_active = true;
            self.say("");
        }
    }
    pub(super) fn backup_field(&mut self, ui: &mut egui::Ui, look: &Look) -> Option<PathBuf> {
        let hint = self
            .exported_backup
            .as_ref()
            .and_then(|path| path.file_name()?.to_str())
            .unwrap_or(tr(self.es, "/path/to/backup.rad"));
        ui.add(
            look.field(&mut self.backup_path, hint)
                .margin(egui::vec2(10., 9.))
                .desired_width(f32::INFINITY),
        );
        let entered = self.backup_path.trim();
        if entered.is_empty() {
            self.exported_backup.clone()
        } else {
            Some(PathBuf::from(entered))
        }
    }
    fn backup(&mut self, ui: &mut egui::Ui, look: &Look) {
        let available = self.can_export();
        let drafts = self.update_drafts();
        let export = available && !drafts;
        let title = tr(self.es, "Export Backup");
        layout::card(ui, look, |ui| {
            layout::row(
                ui,
                look,
                Some(Icon::Phosphor("file-archive")),
                title,
                tr(
                    self.es,
                    "Saves your keys, folders and images to one file. Credentials and plugin programs are not included.",
                ),
                150.,
                |ui| {
                    if export && ui.add(look.primary(title)).clicked() {
                        self.export_backup(None);
                    }
                },
            );
        });
        ui.add_space(4.);
        if available && drafts {
            ui.colored_label(
                look.warn,
                tr(self.es, "Save pending changes before exporting a backup."),
            );
        }
        ui.label(
            look.muted_text(tr(
                self.es,
                "One-click backups are saved in RAD Backups in your home folder.",
            ))
            .size(13.),
        );
        layout::heading(ui, look, tr(self.es, "Choose a file"));
        ui.label(look.muted_text(tr(
            self.es,
            "Enter a destination or choose a backup to restore.",
        )));
        let restore_path = self.backup_field(ui, look);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().interact_size.y = 36.;
            let has_path = !self.backup_path.trim().is_empty();
            if export
                && ui
                    .add_enabled(
                        has_path,
                        egui::Button::new(tr(self.es, "Export to this file")),
                    )
                    .clicked()
            {
                self.export_backup(Some(PathBuf::from(self.backup_path.trim())));
            }
            if ui
                .add_enabled(
                    !self.transfer_active && restore_path.is_some(),
                    egui::Button::new(tr(self.es, "Restore from this file…")),
                )
                .clicked()
                && let Some(path) = restore_path
                && self.command(Job::Transfer {
                    path,
                    kind: TransferKind::Restore,
                })
            {
                self.transfer_active = true;
            }
        });
        self.restore_confirmation(ui, look);
    }
    fn pending_restore(&mut self, ui: &mut egui::Ui, look: &Look) {
        use crate::recovery::{Action, Mode};
        let review = self.connected
            && match &self.recovery {
                Mode::Normal => true,
                Mode::Active(screen) => screen.offers(Action::Restore),
                Mode::Asking => false,
            };
        egui::Panel::top("restore-pending")
            .frame(
                look.panel(look.surface, 0)
                    .inner_margin(egui::Margin::symmetric(22, 8)),
            )
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.colored_label(
                        look.sub,
                        tr(self.es, "A restore is waiting for confirmation."),
                    );
                    if review && ui.button(tr(self.es, "Review restore")).clicked() {
                        self.updates.cancel_confirmation();
                        if self.recovery.is_normal() {
                            self.open_settings(Section::Backup);
                        } else {
                            self.leave_settings();
                        }
                    }
                    if ui
                        .add(
                            egui::Button::new(tr(self.es, "Cancel restore"))
                                .frame_when_inactive(false),
                        )
                        .clicked()
                    {
                        self.restore_token = None;
                    }
                });
            });
    }
    pub(super) fn restore_confirmation(&mut self, ui: &mut egui::Ui, look: &Look) {
        if let Some(token) = self.restore_token.clone() {
            ui.add_space(4.);
            ui.label(look.muted_text(&self.restore_summary));
            ui.horizontal_wrapped(|ui| {
                if ui
                    .add(look.dangerous(tr(self.es, "Confirm replace all")))
                    .clicked()
                {
                    self.send(crate::Request::RestoreCommit {
                        transfer_id: token,
                        confirm_replace: true,
                    });
                    self.restore_token = None;
                }
                if ui.button(tr(self.es, "Cancel")).clicked() {
                    self.restore_token = None;
                }
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct InMemoryUpdates {
        outcome: Option<rad_update::coordinator::OperationResult>,
    }
    impl crate::updates::Backend for InMemoryUpdates {
        fn check(&self, _: &rad_update::Cancellation) -> Result<rad_update::CheckResult, String> {
            panic!("checking was not requested")
        }
        fn prepare(
            &self,
            _: &rad_update::Candidate,
            _: &rad_update::Cancellation,
            _: &rad_update::Progress,
        ) -> Result<rad_update::Prepared, String> {
            panic!("preparation was not requested")
        }
        fn handoff(&self, _: &rad_update::Prepared) -> Result<(), String> {
            panic!("handoff was not requested")
        }
        fn discard(&self, _: &rad_update::Prepared) {
            panic!("no prepared update exists")
        }
        fn outcome(&self) -> Result<Option<rad_update::coordinator::OperationResult>, String> {
            Ok(self.outcome.clone())
        }
    }
    fn app() -> App {
        let root = std::env::temp_dir().join(format!("rad-backup-ui-{}", std::process::id()));
        let mut app = App::with_preferences_path(root.clone(), None);
        app.connected = true;
        app.es = crate::preferences::Language::En;
        app.updates =
            crate::updates::Controller::new(std::sync::Arc::new(InMemoryUpdates::default()));
        app
    }
    fn finish_job(app: &mut App) {
        let ctx = egui::Context::default();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
        while app.worker.busy() {
            let _ = app.pump_replies(&ctx);
            assert!(std::time::Instant::now() < deadline);
            std::thread::yield_now();
        }
    }
    fn texts(app: &mut App, section: Section) -> Vec<String> {
        app.open_settings(section);
        let ctx = egui::Context::default();
        ctx.run_ui(Default::default(), |ui| {
            app.settings_screen(ui, &Look::new(&Default::default()))
        })
        .shapes
        .iter()
        .filter_map(|shape| {
            if let egui::epaint::Shape::Text(text) = &shape.shape {
                Some(text.galley.job.text.clone())
            } else {
                None
            }
        })
        .collect()
    }
    fn click(app: &mut App, label: &str) {
        click_in(&egui::Context::default(), app, label);
    }
    fn click_in(ctx: &egui::Context, app: &mut App, label: &str) -> Vec<String> {
        super::super::clipboard_tests::click_view(ctx, app, label, App::settings_screen)
    }

    #[test]
    fn failed_update_diagnostic_excludes_private_command_output() {
        let mut app = app();
        app.updates = crate::updates::Controller::new(std::sync::Arc::new(InMemoryUpdates {
            outcome: Some(rad_update::coordinator::OperationResult {
                success: false,
                details: "pacman exit Some(1)\nfile /home/private/conflict".into(),
            }),
        }));
        texts(&mut app, Section::Updates);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
        while app.updates.busy() {
            app.updates.poll();
            assert!(std::time::Instant::now() < deadline);
            std::thread::yield_now();
        }
        let ctx = egui::Context::default();
        assert!(click_in(&ctx, &mut app, "View details").is_empty());
        let copied = click_in(&ctx, &mut app, "Copy diagnostic");
        assert_eq!(copied.len(), 1);
        assert!(
            !copied[0].contains("pacman") && !copied[0].contains("/home/"),
            "{copied:?}"
        );
        let release = rad_update::current_release().unwrap();
        assert!(copied[0].contains(&format!("RAD {}-{}", release.version, release.pkgrel)));
        assert!(copied[0].contains("update"));
    }

    #[test]
    fn plugin_diagnostics_copy_only_the_failure_on_request() {
        let mut app = app_with_logs();
        let ctx = egui::Context::default();
        app.open_settings(Section::Plugins);
        app.copied_key = Some("b2".into());
        assert!(click_in(&ctx, &mut app, "First").is_empty());
        assert!(click_in(&ctx, &mut app, "View log").is_empty());
        finish_job(&mut app);
        assert!(click_in(&ctx, &mut app, "View details").is_empty());
        assert_eq!(app.copied_key.as_deref(), Some("b2"));
        let copied = click_in(&ctx, &mut app, "Copy diagnostic");
        assert_eq!(copied.len(), 1);
        for detail in [
            "org.test.one",
            "1.1.0",
            "1.0.0",
            "failed",
            "unsupported_version",
        ] {
            assert!(copied[0].contains(detail), "{copied:?}");
        }
        assert!(!copied[0].contains("first log"));
        assert!(app.copied_key.is_none());
        app.escape_settings();
        click_in(&ctx, &mut app, "Second");
        let labels = texts(&mut app, Section::Plugins);
        for hidden in ["View details", "Maintenance", "org.test.two"] {
            assert!(
                !labels.iter().any(|label| label.contains(hidden)),
                "{labels:?}"
            );
        }
    }

    #[test]
    fn replacing_the_same_plugin_invalidates_its_current_and_pending_log() {
        for action in ["Update", "Reinstall", "Rollback"] {
            for pending in [false, true] {
                let mut app = app_with_logs();
                let ctx = egui::Context::default();
                app.open_settings(Section::Plugins);
                click_in(&ctx, &mut app, "First");
                click_in(&ctx, &mut app, "View log");
                let first_log = String::from("first log");
                if !pending {
                    finish_job(&mut app);
                    assert!(texts(&mut app, Section::Plugins).contains(&first_log));
                }
                if action != "Update" {
                    click_in(&ctx, &mut app, "Maintenance");
                }
                click_in(&ctx, &mut app, action);
                finish_job(&mut app);
                let labels = texts(&mut app, Section::Plugins);
                assert!(
                    labels
                        .iter()
                        .any(|label| label == "Preparing — not yet activated"),
                    "{action}: {labels:?}"
                );
                assert!(
                    !labels.contains(&first_log),
                    "{action}, pending={pending}: {labels:?}"
                );
            }
        }
    }

    #[test]
    fn a_new_version_for_the_same_plugin_drops_the_old_log() {
        use crate::app::reload_tests::{event, worker};
        let mut app = app_with_logs();
        app.open_settings(Section::Plugins);
        click(&mut app, "First");
        click(&mut app, "View log");
        finish_job(&mut app);
        let first = String::from("first log");
        assert!(texts(&mut app, Section::Plugins).contains(&first));
        let mut status = app.plugins.status.clone();
        status["items"][0]["selected"]["major"] = json!(2);
        app.worker = worker(move |job| {
            assert!(matches!(job, Job::Plugins));
            event(Ok(crate::native::Reply::Plugins {
                catalog: Vec::new(),
                status: status.clone(),
            }))
        });
        assert!(app.command(Job::Plugins));
        finish_job(&mut app);
        let labels = texts(&mut app, Section::Plugins);
        assert!(labels.iter().any(|label| label == "2.1.0"));
        assert!(!labels.contains(&first), "{labels:?}");
    }

    #[test]
    fn a_log_error_that_disconnects_the_editor_belongs_only_to_its_original_page() {
        use crate::app::reload_tests::{event, worker};
        for left in [false, true] {
            let mut app = app_with_logs();
            app.worker = worker(|job| {
                assert!(matches!(
                    job,
                    Job::Request(crate::Request::PluginLog { .. })
                ));
                let mut result = event(Err(crate::session::Error::protocol()));
                result.connected = false;
                result
            });
            app.open_settings(Section::Plugins);
            click(&mut app, "First");
            click(&mut app, "View log");
            assert!(app.worker.busy());
            if left {
                app.escape_settings();
                click(&mut app, "Second");
            }
            finish_job(&mut app);
            assert!(!app.connected && app.reconnect_needed);
            let labels = texts(&mut app, Section::Plugins);
            assert_eq!(
                labels
                    .iter()
                    .any(|label| label == "That request is not valid"),
                !left,
                "{labels:?}"
            );
            assert_eq!(labels.iter().any(|label| label == "View details"), !left);
        }
    }

    fn app_with_logs() -> App {
        use crate::app::reload_tests::{event, worker};
        use crate::{Request, native::Reply};
        use rad_api::{PluginLogView, ResponseData, RuntimeLogView};

        let mut app = app();
        app.plugins.status = json!({"state":"idle", "items":[
            {"id":"org.test.one","name":"First","host":"failed","diagnostic":"unsupported_version",
             "source":"https://github.com/example/one","source_trusted":true,
             "selected":{"major":1,"minor":1,"patch":0},"previous":{"major":1,"minor":0,"patch":0}},
            {"id":"org.test.two","name":"Second","host":"ready"}
        ]});
        app.worker = worker(|job| {
            let Job::Request(request) = job else {
                panic!("expected a request")
            };
            let operation = request.operation().as_str().to_owned();
            let data = match request {
                Request::PluginAdmin {
                    plugin_id: Some(id),
                    ..
                } if id == "org.test.one" => {
                    ResponseData::PluginAdministration(rad_api::PluginAdministration {
                        operation_id: "27".into(),
                        state: rad_api::PluginAdminState::Preparing,
                    })
                }
                Request::PluginLog { plugin_id } if plugin_id == "org.test.one" => {
                    ResponseData::PluginLog(PluginLogView {
                        plugin_id,
                        lines: vec!["first log".into()],
                    })
                }
                Request::PluginLog { plugin_id } if plugin_id == "org.test.two" => {
                    return event(Err(crate::session::Error::protocol()));
                }
                Request::RuntimeLog {} => ResponseData::RuntimeLog(RuntimeLogView {
                    entries: vec![],
                    dropped: "42".into(),
                }),
                _ => panic!("unexpected log source"),
            };
            event(Ok(Reply::Response {
                operation,
                response: rad_api::Response {
                    v: 1,
                    id: None,
                    session_id: None,
                    status: rad_api::Status::Ok,
                    error: None,
                    data,
                },
            }))
        });
        app
    }
    #[test]
    fn log_replies_stay_on_the_page_that_requested_them() {
        let mut app = app_with_logs();
        let first_log = String::from("first log");
        app.open_settings(Section::Plugins);
        click(&mut app, "First");
        click(&mut app, "View log");
        assert!(app.worker.busy());
        app.escape_settings();
        click(&mut app, "Second");
        finish_job(&mut app);
        assert!(!texts(&mut app, Section::Plugins).contains(&first_log));

        click(&mut app, "View log");
        assert!(app.worker.busy());
        app.escape_settings();
        click(&mut app, "First");
        finish_job(&mut app);
        assert!(app.message.is_empty());
        assert!(!texts(&mut app, Section::Plugins).contains(&first_log));

        click(&mut app, "View log");
        finish_job(&mut app);
        assert!(texts(&mut app, Section::Plugins).contains(&first_log));

        app.open_settings(Section::Application);
        click(&mut app, "View log");
        assert!(app.worker.busy());
        app.open_settings(Section::Plugins);
        app.open_settings(Section::Application);
        finish_job(&mut app);
        let labels = texts(&mut app, Section::Application);
        assert!(
            !labels
                .iter()
                .any(|label| label == "42 older messages were discarded")
        );
        click(&mut app, "View log");
        finish_job(&mut app);
        let labels = texts(&mut app, Section::Application);
        assert!(
            labels
                .iter()
                .any(|label| label == "42 older messages were discarded")
        );
    }
    #[test]
    fn a_late_restore_preview_requires_confirmation_in_backups() {
        use crate::app::reload_tests::{event, worker};
        let mut app = app();
        app.worker = worker(|job| {
            assert!(matches!(
                job,
                Job::Transfer {
                    kind: TransferKind::Restore,
                    ..
                }
            ));
            event(Ok(crate::native::Reply::TransferFinished {
                image_token: None,
                path: None,
                kind: TransferKind::Restore,
                data: json!({"transfer_id":"preview","summary":{"plugins_count":1}}),
            }))
        });
        app.open_settings(Section::Backup);
        assert!(app.command(Job::Transfer {
            kind: TransferKind::Restore,
            path: "manual.rad".into()
        }));
        app.open_settings(Section::Updates);
        finish_job(&mut app);
        let updates = texts(&mut app, Section::Updates);
        assert!(app.update_pending());
        assert!(updates.iter().any(|label| label == "Review restore"));
        assert!(updates.iter().any(|label| label == "Cancel restore"));
        assert!(!updates.iter().any(|label| label == "Confirm replace all"));
        let backups = texts(&mut app, Section::Backup);
        assert!(backups.iter().any(|label| label == "Confirm replace all"));
        app.escape_settings();
        assert!(!app.update_pending());
    }
    #[test]
    fn back_protects_unapplied_automation_permissions_across_sections() {
        let mut app = app();
        app.status = json!({"global_permissions": {"consult":true,"modify":false,"execute":false}});
        app.open_settings(Section::Automation);
        app.global_permissions["own"]["execute"] = json!(true);
        app.open_settings(Section::Application);
        app.leave_settings();
        assert_eq!(
            app.navigation.screen(),
            Screen::Settings(Section::Application)
        );
        assert!(app.navigation.asking(app.settings_unapplied()));
        assert_eq!(app.global_permissions["own"]["execute"], true);
        app.discard_settings();
        assert_eq!(app.navigation.screen(), Screen::Keys);
        assert!(
            !app.update_drafts(),
            "discard should also release the update blocker"
        );
        assert_eq!(app.status["global_permissions"]["execute"], false);
    }
    fn new_form() -> crate::plugins::LoadedForm {
        let definition = serde_json::from_value(json!({
            "id":"sample","label":"Sample","credential_slots":[],
            "schema":{"version":1,"fields":[{"id":"style","label":"Style","required":false,
                "kind":{"type":"choice","options":["text","bar"]}}]}
        }))
        .unwrap();
        crate::plugins::LoadedForm {
            type_key: "org.rad.sample:sample".into(),
            id: None,
            form: Some(crate::plugins::FormDraft::new(definition)),
            original: Vec::new(),
        }
    }
    #[test]
    fn back_from_plugin_details_preserves_an_unapplied_form_until_discard() {
        use crate::app::reload_tests::{event, worker};
        let mut app = app();
        app.worker = worker(|job| {
            let Job::PluginForm { key, target, .. } = job else {
                panic!("expected settings form")
            };
            let mut loaded = new_form();
            loaded.type_key = key;
            loaded.form.as_mut().unwrap().settings = true;
            event(Ok(crate::native::Reply::PluginForm { target, loaded }))
        });
        app.open_settings(Section::Plugins);
        let plugin = "org.rad.sample";
        app.open_plugin_form(plugin, None, FormTarget::Settings(plugin.into()));
        finish_job(&mut app);
        assert!(!app.plugin_settings_unapplied() && !app.update_drafts());
        let loaded = &mut app.plugins.form.as_mut().unwrap().1;
        let form = loaded.form.as_mut().unwrap();
        assert!(form.publish().unwrap().is_some());
        form.set(0, Some("bar".into()));
        app.close_plugin_page();
        assert!(app.plugin_settings_unapplied());
        assert!(app.form_leave.asking(app.plugin_settings_unapplied()));
        assert!(!app.navigation.asking(app.settings_unapplied()));
        app.discard_settings();
        assert!(app.plugins.form.is_none());
        assert!(!app.update_drafts());
    }
    #[test]
    fn entering_settings_protects_the_key_form_without_blocking_offline_updates() {
        let mut app = app();
        app.draft.text = "Editing".into();
        app.plugins.form = Some((FormTarget::Action("action".into()), new_form()));
        app.open_settings(Section::General);
        assert_eq!(app.navigation.screen(), Screen::Keys);
        assert!(app.key_form_open() && app.form_leave.asking(true));
        app.connected = false;
        app.open_settings(Section::General);
        assert_eq!(app.navigation.screen(), Screen::Settings(Section::Updates));
        app.leave_settings();
        app.open_settings(Section::Updates);
        assert_eq!(app.navigation.screen(), Screen::Settings(Section::Updates));
        assert!(app.key_form_open() && app.update_drafts());
        app.connected = true;
        app.open_settings(Section::Plugins);
        assert_eq!(app.navigation.screen(), Screen::Keys);
        assert!(app.key_form_open() && app.form_leave.asking(true));
        app.plugins.clear_form();
        app.open_settings(Section::General);
        assert_eq!(app.navigation.screen(), Screen::Settings(Section::General));
        app.leave_settings();
        assert_eq!(app.draft.text, "Editing");
    }
    #[test]
    fn copy_and_restore_use_the_completed_export_without_exposing_its_path() {
        use crate::app::reload_tests::{event, worker};
        use crate::native::Reply;
        const FILE: &str = "/synthetic/RAD Backups/finished-2.rad";
        for automatic in [true, false] {
            let mut app = app();
            let ctx = egui::Context::default();
            let (sent, received) = std::sync::mpsc::channel();
            let mut finished = false;
            app.worker = worker(move |job| {
                if finished && matches!(job, Job::ExportBackup) {
                    let mut failed = event(Err(crate::session::Error::protocol()));
                    failed.transfer_job = true;
                    return failed;
                }
                let kind = match job {
                    Job::ExportBackup if automatic => TransferKind::Export,
                    Job::Transfer {
                        kind: TransferKind::Export,
                        ..
                    } if !automatic => TransferKind::Export,
                    Job::Transfer {
                        kind: TransferKind::Restore,
                        path,
                    } => {
                        sent.send(path).unwrap();
                        TransferKind::Restore
                    }
                    _ => panic!("unexpected transfer"),
                };
                finished = true;
                event(Ok(Reply::TransferFinished {
                    image_token: None,
                    path: (kind == TransferKind::Export).then(|| FILE.into()),
                    kind,
                    data: json!({"transfer_id":"preview"}),
                }))
            });
            app.open_settings(Section::Backup);
            app.backup_path = "/synthetic/requested.rad".into();
            let action = if automatic {
                "Export Backup"
            } else {
                "Export to this file"
            };
            assert!(click_in(&ctx, &mut app, action).is_empty());
            finish_job(&mut app);
            let labels = texts(&mut app, Section::Backup);
            assert!(
                labels.iter().any(|label| label == "Export finished"),
                "{labels:?}"
            );
            assert!(
                !labels
                    .iter()
                    .any(|label| label.contains("/synthetic/") || label == "View details"),
                "{labels:?}"
            );
            assert_eq!(click_in(&ctx, &mut app, "Copy path"), [FILE]);
            app.backup_path = "/synthetic/another.rad".into();
            assert_eq!(click_in(&ctx, &mut app, "Copy path"), [FILE]);
            app.backup_path.clear();
            click_in(&ctx, &mut app, "Export Backup");
            finish_job(&mut app);
            let labels = texts(&mut app, Section::Backup);
            assert!(
                labels.iter().any(|label| label == "View details"),
                "{labels:?}"
            );
            assert!(
                !labels
                    .iter()
                    .any(|label| label == "Copy path" || label == "Export finished"),
                "{labels:?}"
            );
            click_in(&ctx, &mut app, "Restore from this file…");
            finish_job(&mut app);
            assert_eq!(received.try_recv().unwrap(), PathBuf::from(FILE));
            assert!(
                texts(&mut app, Section::Backup)
                    .iter()
                    .any(|label| label == "Confirm replace all")
            );
        }
    }

    #[test]
    fn one_click_export_is_explicit_and_blocks_duplicates_and_unsaved_drafts() {
        let mut app = app();
        let (sent, received) = std::sync::mpsc::channel();
        app.worker = crate::worker::Worker::spawn(move |job| {
            sent.send(format!("{job:?}")).unwrap();
            crate::native::Event {
                paste: false,
                plugin_apply: false,
                plugin_admin: false,
                plugin_manifest: false,
                plugin_dependencies: false,
                plugin_form: false,
                plugin_visual: false,
                background: false,
                connected: true,
                transfer_job: true,
                result: Ok(crate::native::Reply::TransferProgress(0)),
            }
        });
        let _ = texts(&mut app, Section::Backup);
        assert!(
            received.try_recv().is_err(),
            "entry must not start a backup"
        );
        app.export_backup(None);
        assert!(
            app.transfer_active,
            "the explicit click must reserve its transfer"
        );
        assert_eq!(
            received
                .recv_timeout(std::time::Duration::from_secs(2))
                .unwrap(),
            "ExportBackup"
        );
        app.export_backup(None);
        assert!(
            received.try_recv().is_err(),
            "a second click must not export twice"
        );
        app.transfer_active = false;
        app.status = serde_json::json!({"settings":{"brightness_percent":10}});
        app.settings = serde_json::json!({"brightness_percent":20});
        app.export_backup(None);
        app.export_backup(Some("manual.rad".into()));
        assert!(
            !app.transfer_active,
            "unpublished drafts must be resolved first"
        );
        assert!(received.try_recv().is_err());
    }
}
