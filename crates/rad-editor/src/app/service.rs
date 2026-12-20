use super::{App, look::Look, tr};
use crate::{
    service::{FailureKind, Job, Outcome, UNIT},
    worker::Polled,
};
use eframe::egui;

#[derive(Default)]
pub(super) struct ServiceUi {
    tried: bool,
    /// The next failed connection asks systemd why.
    inspect_due: bool,
    waiting: bool,
    failure: Option<(FailureKind, &'static str)>,
    /// Autostart needs attention even if the runtime is already connected.
    warning: bool,
}

pub(super) fn service_diagnostic(code: &'static str) -> String {
    format!("{UNIT} · {code}")
}

impl App {
    pub(super) fn bootstrap_service(&mut self) {
        if self.service.tried {
            return;
        }
        if self
            .service_worker
            .as_mut()
            .is_some_and(|worker| worker.submit(Job::Start).is_ok())
        {
            self.service = ServiceUi {
                tried: true,
                waiting: true,
                ..Default::default()
            };
        }
    }

    /// Starts the service when the runtime does not answer, at most once per attempt, and
    /// asks systemd why when it still does not. Called every turn; it sleeps when idle.
    pub(super) fn pump_service(&mut self, ctx: &egui::Context) {
        if self.connected {
            self.service = ServiceUi {
                tried: true,
                warning: self.service.warning,
                ..Default::default()
            };
        }
        let Some(worker) = self.service_worker.as_mut() else {
            return;
        };
        match worker.poll() {
            Polled::Ready(outcome) => self.service_done(ctx, outcome),
            Polled::Failed { .. } | Polled::Closed { .. } => {
                self.service_worker = None;
                if self.machine_pending.is_some() {
                    self.machine_pending = Some(super::machine::Pending::Unresolved);
                }
                self.service.waiting = false;
                self.service.failure = Some((FailureKind::CouldNotStart, "service_worker_stopped"));
            }
            Polled::Pending => {}
        }
        if self.updates.installation() == &crate::updates::Installation::Ready {
            return;
        }
        let service_idle = self.service_worker.as_ref().is_some_and(|w| !w.busy());
        let silent = self.attempted
            && !self.connected
            && !self.worker.busy()
            && !self.reconnect_needed
            && !self.worker_respawn.gave_up();
        if !(service_idle && silent) {
            return;
        }
        let job = if !self.service.tried {
            Job::Start
        } else if self.service.inspect_due {
            Job::Inspect
        } else {
            return;
        };
        let submitted = self
            .service_worker
            .as_mut()
            .is_some_and(|w| w.submit(job).is_ok());
        if submitted {
            self.service.tried = true;
            self.service.inspect_due = false;
            self.service.waiting = true;
        }
    }
    pub(super) fn retry_service(&mut self, ctx: &egui::Context) {
        let Some(worker) = self.service_worker.as_mut() else {
            return self.reconnect(ctx);
        };
        if worker.submit(Job::Retry).is_ok() {
            self.service = ServiceUi {
                tried: true,
                waiting: true,
                ..Default::default()
            };
        }
    }
    fn service_done(&mut self, ctx: &egui::Context, outcome: Outcome) {
        ctx.request_repaint();
        if outcome.failure.is_none() && outcome.job != Job::Inspect {
            self.service.warning = outcome.warning.is_some();
        }
        if matches!(outcome.job, Job::SetAutostart(_)) {
            return self.machine_autostart_done(outcome.failure.is_none());
        }
        match outcome.failure {
            Some(failure) => {
                let code = match (failure.kind, outcome.job) {
                    (FailureKind::StoppedByError, _) => "service_start_limit_hit",
                    (_, Job::Inspect) => "service_unavailable",
                    (_, Job::Retry) => "service_retry_failed",
                    _ => "service_start_failed",
                };
                self.service.failure = Some((failure.kind, code));
                self.service.waiting = false;
            }
            None if outcome.job == Job::Inspect || self.connected => {
                self.service.waiting = false;
            }
            None => {
                self.service.inspect_due = true;
                if self.updates.installation() == &crate::updates::Installation::Ready {
                    self.reconnect_needed = true;
                } else {
                    self.reconnect(ctx);
                }
            }
        }
    }

    pub(super) fn service_warning_bar(&mut self, ui: &mut egui::Ui, look: &Look) {
        if !self.service.warning {
            return;
        }
        ui.horizontal_wrapped(|ui| {
            ui.colored_label(
                look.warn,
                tr(
                    self.es,
                    "Could not change whether RAD starts with the computer",
                ),
            );
            super::clipboard::diagnostic(
                ui,
                self.es,
                &mut self.copied_key,
                "autostart",
                &service_diagnostic("autostart_migration_failed"),
            );
            if ui.button(tr(self.es, "Dismiss")).clicked() {
                self.service.warning = false;
            }
        });
    }

    /// What the bar says while the runtime does not answer: `None` means "starting".
    pub(super) fn service_notice(&self) -> Option<(FailureKind, &'static str)> {
        self.service.failure.or_else(|| {
            (!self.service.waiting && !self.worker.busy())
                .then_some((FailureKind::CouldNotStart, "service_no_response"))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        service::{Answer, AutostartWarning, Failure, Service, Systemctl, Unavailable},
        worker::Worker,
    };

    #[test]
    fn service_diagnostics_exclude_private_command_output() {
        use super::super::{clipboard_tests::click_view, machine::Pending};
        let root = std::env::temp_dir().join(format!("rad-service-copy-{}", std::process::id()));
        let mut app = App::with_preferences_path(root, None);
        app.es = crate::preferences::Language::En;
        app.attempted = true;
        let failure = Failure {
            kind: FailureKind::CouldNotStart,
            details: "systemctl: /home/private/.config/systemd".into(),
        };
        let ctx = egui::Context::default();
        let check = |app: &mut App, draw| {
            assert!(click_view(&ctx, app, "View details", draw).is_empty());
            let copied = click_view(&ctx, app, "Copy diagnostic", draw);
            assert_eq!(copied.len(), 1);
            assert!(!copied[0].contains("private"), "{copied:?}");
            assert!(copied[0].contains(UNIT));
        };
        app.service_done(
            &ctx,
            Outcome {
                job: Job::Start,
                failure: Some(failure.clone()),
                warning: None,
            },
        );
        check(&mut app, App::bar);
        app.connected = true;
        app.service_done(
            &ctx,
            Outcome {
                job: Job::Start,
                failure: None,
                warning: Some(AutostartWarning {
                    details: failure.details.clone(),
                }),
            },
        );
        check(&mut app, App::bar);
        for pending in [
            Pending::Autostart(crate::machine::Change::start_with_session(true)),
            Pending::Restoring,
        ] {
            app.machine_pending = Some(pending);
            app.service_done(
                &ctx,
                Outcome {
                    job: Job::SetAutostart(true),
                    failure: Some(failure.clone()),
                    warning: None,
                },
            );
            check(&mut app, App::status_line);
        }
    }

    #[test]
    fn autostart_migration_warning_remains_visible_after_connecting() {
        struct MigrationFails;
        impl Systemctl for MigrationFails {
            fn run(&self, args: &[&str]) -> Result<Answer, Unavailable> {
                Ok(Answer {
                    code: Some(i32::from(args[0] == "reenable")),
                    stdout: if args[0] == "show" {
                        "ActiveState=active\nResult=success\nExecMainStatus=0\n".into()
                    } else {
                        String::new()
                    },
                    stderr: "synthetic migration error".into(),
                })
            }
        }

        let root =
            std::env::temp_dir().join(format!("rad-autostart-warning-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let units = root.join("units");
        std::fs::create_dir_all(units.join("default.target.wants")).unwrap();
        std::fs::write(root.join("rad-runtime"), b"").unwrap();
        std::os::unix::fs::symlink(
            units.join(UNIT),
            units.join("default.target.wants").join(UNIT),
        )
        .unwrap();
        let mut app = App::with_preferences_path(root.clone(), None);
        app.connected = true;
        app.service_worker = Some(crate::service::worker(Ok(Service::new(
            MigrationFails,
            units,
            root.join("rad-editor"),
        ))));
        app.worker = Worker::spawn(|job| {
            assert!(matches!(job, crate::native::Job::Connect));
            super::super::reload_tests::event(Ok(crate::native::Reply::Connected))
        });
        let ctx = egui::Context::default();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
        app.bootstrap_service();
        while app.service_worker.as_ref().unwrap().busy() {
            app.pump_service(&ctx);
            assert!(
                std::time::Instant::now() < deadline,
                "service never settled"
            );
            std::thread::yield_now();
        }
        app.worker.submit(crate::native::Job::Connect).unwrap();
        while app.worker.busy() {
            let _ = app.pump_replies(&ctx);
            assert!(
                std::time::Instant::now() < deadline,
                "connection never settled"
            );
            std::thread::yield_now();
        }
        app.pump_service(&ctx);
        assert!(app.connected);

        for language in [
            crate::preferences::Language::En,
            crate::preferences::Language::Es,
        ] {
            app.es = language;
            let output = ctx.run_ui(Default::default(), |ui| {
                app.bar(ui, &super::super::look::Look::new(&Default::default()));
            });
            let text: Vec<_> = output
                .shapes
                .iter()
                .filter_map(|shape| match &shape.shape {
                    egui::epaint::Shape::Text(text) => Some(text.galley.job.text.as_str()),
                    _ => None,
                })
                .collect();
            assert!(text.contains(&super::super::tr(
                language,
                "Could not change whether RAD starts with the computer"
            )));
            assert!(text.contains(&super::super::tr(language, "View details")));
            assert!(text.contains(&super::super::tr(language, "Dismiss")));
            assert!(!text.contains(&super::super::tr(language, "RAD could not start")));
            assert!(
                !text
                    .iter()
                    .any(|line| line.contains("synthetic migration error")),
                "technical details must stay collapsed"
            );
        }
    }
}
