use super::{App, FolderMove, PendingIndicator, string, tr, visual_type};
use crate::{
    native::{Job, PictureImage, Reply, TransferKind},
    worker::Polled,
};
use eframe::egui;
use serde_json::{Value, json};
use std::ops::ControlFlow;

impl App {
    pub(super) fn pump_replies(&mut self, ctx: &egui::Context) -> ControlFlow<()> {
        let polled = self.worker.poll();
        match &polled {
            Polled::Failed { unsent } => self.worker_lost(ctx, true, *unsent),
            Polled::Closed { unsent } => self.worker_lost(ctx, false, *unsent),
            Polled::Ready(_) | Polled::Pending => {}
        }
        if let Polled::Ready(mut event) = polled {
            let mut indicator_save = false;
            if let Ok(Reply::Saved { ticket, result }) = event.result {
                self.permission_result(ticket, &result);
                if let Some(pending) = self.pending_history.remove(&ticket) {
                    match &*result {
                        Ok(Reply::Response { response, .. })
                            if response.status == rad_api::Status::Applied =>
                        {
                            self.apply_history(pending);
                        }
                        Err(error) if error.unknown => self.history_unknown(pending),
                        _ => {}
                    }
                }
                if let Some(save) = self.saves.remove(&ticket)
                    && self.current_save(&save.key).is_some()
                {
                    indicator_save = save.indicator;
                    match &*result {
                        Ok(Reply::Response { response, .. })
                            if response.status == rad_api::Status::Applied =>
                        {
                            self.readback_base = None;
                            self.saved_draft = Some(save);
                            self.unknown_saves.clear();
                        }
                        Err(error) if error.unknown => self.unknown_saves.push(save),
                        Err(error)
                            if error.code == "cursor_expired" || self.readback_base.is_some() =>
                        {
                            self.retain_rejected_save(save.key.1);
                        }
                        _ => {}
                    }
                }
                event.result = *result;
            }
            let key_created = matches!(event.result, Ok(Reply::IndicatorAssignment(_)));
            if event.plugin_form
                && matches!(
                    self.pending_indicator,
                    Some(PendingIndicator::LoadingForm(_))
                )
            {
                self.pending_indicator = None;
            }
            if let Ok(Reply::IndicatorAssignment(result)) = event.result {
                self.board_after_creation = true;
                self.force = true;
                event.result = result.map(|(button, response)| {
                    if let Some(PendingIndicator::Creating(slot)) = self.pending_indicator.take() {
                        self.pending_indicator =
                            Some(PendingIndicator::AwaitingBoard { slot, button });
                    }
                    Reply::PluginApplied(response)
                });
            }
            let machine_failed = matches!(&event.result, Ok(Reply::MachineFailed(_)));
            self.finish_application_catalog(&event.result);
            ctx.request_repaint();
            let connection_lost = self.connected && !event.connected;
            let abandoned_log_error = event.result.is_err() && self.recent_log.discard_late_error();
            if !event.connected
                || matches!(event.result, Ok(Reply::Connected | Reply::RecoveryRequired))
            {
                self.recent_log = Default::default();
                if self.key_panel.move_destination().is_some() {
                    self.key_panel = Default::default();
                }
            } else if abandoned_log_error {
                return ControlFlow::Break(());
            }
            if matches!(&event.result, Ok(reply) if !matches!(reply, Reply::Connected)) {
                self.worker_respawn.answered();
            }
            self.connected = event.connected;
            match event.result {
                Ok(Reply::Saved { .. }) => unreachable!("Save result unwrapped above"),
                Ok(Reply::IndicatorAssignment(_)) => unreachable!(),
                Ok(Reply::PluginApplied(r)) => {
                    self.plugins.form_pending = false;
                    if r.status == rad_client::response::Status::Applied {
                        self.plugins.form = None;
                        self.plugins.settings_asked = None;
                        self.force = true;
                        self.inspect_needed = self.selected().is_some();
                        self.confirm(tr(self.es, "Saved"));
                    } else {
                        self.warn(tr(self.es, "Not confirmed — draft retained"));
                    }
                }
                Ok(Reply::PluginCatalog(catalog)) => {
                    self.plugins.catalog = catalog;
                    self.plugins.catalog_loaded = true;
                    self.plugins.details.opened();
                }
                Ok(Reply::Plugins { catalog, status }) => {
                    self.plugins.catalog_loaded = true;
                    self.plugins.catalog = catalog;
                    let selection_changed = self.plugins.status["items"] != status["items"];
                    self.plugins.resources.retain(|id, (version, _)| {
                        status["items"].as_array().is_some_and(|items| {
                            items.iter().any(|item| {
                                item["id"] == *id
                                    && item["selected"]
                                        == serde_json::to_value(*version).expect("version")
                            })
                        })
                    });
                    let previous_version = self.plugins.version_for_log().cloned();
                    self.plugins.status = status;
                    if previous_version.as_ref() != self.plugins.version_for_log() {
                        self.recent_log.dismiss_plugin();
                    }
                    self.plugins.details.opened();
                    if selection_changed {
                        self.plugins.details.retry();
                        self.plugins.dependencies.reset();
                    }
                }
                Ok(Reply::PluginForm { target, loaded }) => {
                    self.plugins.accept_form(target, loaded);
                }
                Ok(Reply::PluginVisuals { revision, visuals }) => {
                    self.accept_plugin_visuals(ctx, &revision, visuals);
                }
                Err(_) if event.background && event.connected => {}
                Ok(Reply::MachineFailed(e)) if e.code == "recovery_required" => {
                    self.machine_request_failed();
                    self.enter_recovery();
                }
                Err(e) | Ok(Reply::MachineFailed(e)) => {
                    if machine_failed {
                        self.machine_request_failed();
                    }
                    if event.paste || !event.connected {
                        self.pending_paste = None;
                    }
                    self.recovery_due = false;
                    if matches!(self.recovery, crate::recovery::Mode::Asking) {
                        self.recovery = Default::default();
                    }
                    if connection_lost {
                        self.reconnect_needed = true;
                        self.force = true;
                        self.overview_due = true;
                        self.inspect_needed = self.selected().is_some();
                    }
                    if event.plugin_dependencies {
                        self.plugins.dependencies.fail(&e);
                        if e.code == "cursor_expired" {
                            return ControlFlow::Break(());
                        }
                    }
                    if e.unknown {
                        self.resolving_unknown = true;
                        self.force = true;
                        if !event.connected {
                            self.reconnect_needed = true;
                        }
                        self.plugins.dependencies.reset();
                        self.plugins.dependency_status_due = true;
                    }
                    if event.plugin_manifest {
                        self.plugins.manifest_pending = None;
                        self.plugins.manifest_invalidated = false;
                    }
                    if event.plugin_admin {
                        self.plugins.admin_pending = false;
                        if let Some(change) = e.source_change.clone() {
                            self.plugins.source_refused(change);
                        }
                    }
                    if event.plugin_apply {
                        self.plugins.form_pending = false;
                        let indicator = self
                            .pending_indicator
                            .take_if(|pending| matches!(pending, PendingIndicator::Creating(..)))
                            .is_some();
                        self.force |= indicator;
                        if (key_created || e.unknown)
                            && (indicator || self.plugins.new_indicator_slot().is_some())
                        {
                            self.selected_slot = None;
                        }
                        if e.unknown
                            && let Some((crate::plugins::FormTarget::Settings(id), _)) =
                                self.plugins.form.as_ref()
                        {
                            self.plugins.settings_reload = Some(id.clone());
                            self.plugins.form = None;
                        }
                    }
                    if event.plugin_form {
                        self.plugins.form_loading = false;
                    }
                    if event.plugin_visual {
                        for face in self.plugins.visuals.values_mut() {
                            face.state = "stale".into();
                        }
                    }
                    if !event.connected {
                        self.plugins.visuals.clear();
                        self.plugins.status = Value::Null;
                        self.plugins.dependencies.reset();
                        self.plugins.dependency_credentials = None;
                        self.credentials.clear();
                    }
                    self.attempted = true;
                    self.pending_action = None;
                    self.icon_candidate = None;
                    self.icon_asked = false;
                    if event.transfer_job || !event.connected {
                        self.transfer_active = false;
                    }
                    if abandoned_log_error {
                        return ControlFlow::Continue(());
                    }
                    if matches!(e.code.as_str(), "not_found" | "result_expired") {
                        self.control.terminal();
                    }
                    let reason = match (event.paste, e.code.as_str(), e.cause.as_deref()) {
                        (true, "not_found", Some("paste_source_missing")) => {
                            tr(self.es, "The copied key no longer exists")
                        }
                        (true, "not_found", Some("paste_destination_missing")) => {
                            tr(self.es, "The destination folder no longer exists")
                        }
                        _ => crate::status::describe_failure(&e, self.es),
                    };
                    if e.unknown {
                        self.say(format!(
                            "{}: {reason}",
                            tr(self.es, "Checking what changed…")
                        ));
                    } else if key_created {
                        self.warn(tr(self.es, "The key was created, but the indicator was not saved. Check the key and try again."));
                    } else if event.plugin_apply && e.code == "cursor_expired" {
                        self.warn(tr(
                            self.es,
                            "The key changed. Your changes are still here. Click Apply to try again.",
                        ));
                    } else if e.code == "cursor_expired"
                        && !event.background
                        && (indicator_save || self.draft.state.is_some())
                    {
                        self.reread_appearance();
                    } else if e.code == "cursor_expired" && self.readback_base.is_some() {
                        self.retry_board();
                        self.warn(tr(self.es, "Not confirmed — draft retained"));
                    } else if e.code == "runtime_unavailable" {
                        self.say("");
                    } else {
                        self.warn(reason);
                    }
                    self.set_failure_detail(&e);
                    if e.code == "runtime_unavailable" || e.code == "deadline_exceeded" {
                        self.connected = false;
                    }
                }
                Ok(Reply::RecoveryRequired) => self.enter_recovery(),
                Ok(Reply::Connected) => {
                    self.permission_save.connected();
                    self.ahead = Default::default();
                    self.inspect_needed = self.selected().is_some();
                    self.recovery = Default::default();
                    self.recovery_due = false;
                    self.machine = None;
                    self.machine_due = true;
                    match self.machine_pending {
                        Some(super::machine::Pending::Saving(_)) => self.machine_request_failed(),
                        Some(
                            super::machine::Pending::Reading | super::machine::Pending::Unresolved,
                        ) => self.reconcile_machine(),
                        _ => {}
                    }
                    self.plugins.reconnect();
                    self.plugins.details.retry();
                    self.credentials.clear();
                    self.attempted = true;
                    self.connected = true;
                    self.force = true;
                    self.overview_due = true;
                    self.catalog_due = Some(0);
                    self.say("");
                }
                Ok(Reply::Refresh(r)) => {
                    if !r.status.is_null() {
                        if self.navigation.screen() == crate::screens::Screen::Keys
                            || self.settings.is_null()
                        {
                            self.settings = r.status["settings"].clone();
                        } else if let Some(settings) = r.status["settings"].as_object() {
                            for (field, value) in settings {
                                if self.settings.get(field) == self.status["settings"].get(field) {
                                    self.settings[field] = value.clone();
                                }
                            }
                        }
                        self.refresh_permissions(
                            &r.status["global_permissions"],
                            r.board.is_some(),
                        );
                        if self.status["view_revision"] != r.status["view_revision"] {
                            self.plugins.dependencies.reset();
                            self.plugins.dependency_status_due = true;
                            self.plugins.catalog_loaded = false;
                        }
                        self.status = r.status;
                    }
                    if let Some(board) = r.board {
                        let recovering_board = self.awaiting_board();
                        self.moving_keys
                            .retain(|_, movement| matches!(movement, FolderMove::Submitted));
                        self.board_after_creation = false;
                        if self.resolving_unknown {
                            self.resolving_unknown = false;
                            self.say(tr(
                                self.es,
                                "State refreshed — check your change before trying again",
                            ));
                        }
                        let changed_folder = self
                            .board
                            .as_ref()
                            .is_none_or(|old| old.folder["id"] != board.folder["id"]);
                        let changed_revision = self.board.as_ref().is_none_or(|old| {
                            old.folder["view_revision"] != board.folder["view_revision"]
                        });
                        self.pictures.changed();
                        if changed_revision || changed_folder {
                            let old = self.board.as_ref();
                            self.plugins.visuals.retain(|id, _| {
                                old.is_some_and(|old| {
                                    visual_type(old, id) == visual_type(&board, id)
                                })
                            });
                        }
                        self.ahead.follow(&board);
                        let board_only = r.inspection.is_none();
                        let fresh = r.inspection.filter(|inspection| {
                            if self.awaiting_previous_selection(inspection) {
                                return false;
                            }
                            self.ahead.keep_inspection(&board, inspection);
                            crate::session::coherent(&board, inspection)
                                && inspection.button["id"].as_str() == self.control.selected()
                        });
                        if let Some(inspection) = fresh {
                            self.adopt_inspection(inspection);
                        } else if self
                            .inspection
                            .as_ref()
                            .map_or(recovering_board, |inspection| {
                                !crate::session::coherent(&board, inspection)
                            })
                        {
                            self.inspection = None;
                            self.inspect_needed = self.control.selected().is_some();
                        } else if board_only && self.inspection.is_some() {
                            self.clear_save_results();
                        }
                        self.board = Some(board);
                        self.follow_selection(changed_folder);
                        self.follow_paste();
                        if let Some((position, action)) = self.pending_action.take()
                            && let Some(id) = self.slot_id(position)
                        {
                            self.select(position, Some(id.clone()));
                            self.add_action(&id, &action);
                        }
                    }
                }
                Ok(Reply::Inspection(v) | Reply::InspectedAhead(v))
                    if self.awaiting_previous_selection(&v) => {}
                Ok(Reply::Inspection(v)) => {
                    let Some(board) = self.board.as_ref() else {
                        return ControlFlow::Break(());
                    };
                    if !crate::session::coherent(board, &v) {
                        self.force = true;
                        return ControlFlow::Break(());
                    }
                    self.ahead.keep_inspection(board, &v);
                    if v.button["id"].as_str() == self.control.selected() {
                        self.adopt_inspection(v);
                    }
                }
                Ok(Reply::InspectedAhead(v)) => {
                    if let Some(board) = &self.board {
                        self.ahead.keep_inspection(board, &v);
                        if self.inspection.is_none()
                            && crate::session::coherent(board, &v)
                            && v.button["id"].as_str() == self.control.selected()
                        {
                            self.adopt_inspection(v);
                            self.inspect_needed = false;
                        }
                    }
                }
                Ok(Reply::FolderBoard(folder)) => self.ahead.keep_folder(folder),
                Ok(Reply::MoveDestinationChanged) => {
                    self.force = true;
                    self.warn(tr(
                        self.es,
                        "The deck changed. Choose the destination again.",
                    ));
                }
                Ok(Reply::Response { operation, .. }) if operation == "launcher_catalog" => {}
                Ok(Reply::Response {
                    operation,
                    response: r,
                }) if operation == "result" => {
                    if let rad_api::ResponseData::Execution(result) = r.data {
                        if result.state != rad_api::ExecutionState::Running {
                            self.control.terminal();
                        }
                        self.say_run(result);
                    }
                }
                Ok(Reply::NoAppIcon) => {
                    if std::mem::take(&mut self.icon_asked) {
                        self.say(tr(
                            self.es,
                            "This application has no PNG or JPEG icon to use",
                        ));
                    }
                }
                Ok(Reply::Response {
                    operation,
                    response: r,
                }) => {
                    self.icon_asked = false;
                    if operation == "plugin_manifest" {
                        if let rad_api::ResponseData::PluginManifest(view) = r.data
                            && let Err(error) = self.plugins.accept_manifest(view)
                        {
                            self.warn(crate::status::describe_failure(&error, self.es));
                            self.set_failure_detail(&error);
                        }
                        return ControlFlow::Break(());
                    }
                    if matches!(operation.as_str(), "plugin_log" | "runtime_log") {
                        self.recent_log.accept(r.data);
                        return ControlFlow::Break(());
                    }
                    if operation == "plugin_dependencies" {
                        if let Err(error) = self.plugins.dependencies.accept(
                            serde_json::to_value(r.data).expect("typed dependency projection"),
                        ) && error.code != "cursor_expired"
                        {
                            self.warn(crate::status::describe_failure(&error, self.es));
                            self.set_failure_detail(&error);
                        }
                        return ControlFlow::Break(());
                    }
                    if self.recovery_response(&operation, &r)
                        || self.machine_response(&operation, &r)
                    {
                        return ControlFlow::Break(());
                    }
                    if operation == "restore_commit" && self.plugins.restore_result(r.status) {
                        self.credentials.clear();
                        self.recent_log.dismiss();
                        self.navigation.open(crate::screens::Section::Plugins);
                        self.confirm(tr(self.es, "Configuration restored"));
                        self.force = true;
                        self.inspect_needed = self.selected().is_some();
                        return ControlFlow::Break(());
                    }
                    if operation == "plugin_retry" {
                        self.plugins.dependency_status_due = true;
                        self.confirm(tr(self.es, "Plugin will retry when needed"));
                        return ControlFlow::Break(());
                    }
                    if operation == "plugin_admin" {
                        self.plugins.admin_pending = false;
                        self.plugins.dependency_status_due = true;
                        self.plugins.status["state"] = json!("preparing");
                        self.say(tr(self.es, "Preparing — not yet activated"));
                        return ControlFlow::Break(());
                    }
                    if operation == "add_action"
                        && let Some((button, application)) = self.icon_candidate.take()
                    {
                        let _ = self.worker.enqueue(Job::AppIcon {
                            button,
                            application: Some(application),
                        });
                    }
                    if r.status == rad_client::response::Status::Admitted
                        && let rad_api::ResponseData::Admitted(data) = &r.data
                    {
                        self.control.admitted(data.execution_id.clone());
                        self.result_due = true;
                    }
                    if event.paste {
                        if r.status == rad_client::response::Status::Applied {
                            if let Some(pending) = self.pending_paste.as_mut() {
                                pending.applied = true;
                            }
                            self.say("");
                        } else {
                            self.pending_paste = None;
                        }
                        self.force = true;
                        self.inspect_needed = self.selected().is_some();
                        return ControlFlow::Continue(());
                    }
                    match r.status {
                        rad_client::response::Status::Admitted => self.say(tr(self.es, "Running…")),
                        rad_client::response::Status::Applied => {
                            if operation == "set_permissions" {
                                self.overview_due = true;
                                self.ahead.forget_inspections();
                            }
                            if operation == "edit" {
                                self.discard_imports();
                            }
                            self.confirm(tr(self.es, "Saved"));
                        }
                        _ => self.confirm(tr(self.es, "Updated")),
                    };
                    self.force = true;
                    self.inspect_needed = self.selected().is_some();
                }
                Ok(Reply::Pictures(read)) => {
                    let now = ctx.input(|i| i.time);
                    for (reference, image) in read {
                        let pixels = match image {
                            PictureImage::Ready(pixels) => pixels,
                            PictureImage::Broken => {
                                self.pictures.failed(reference);
                                continue;
                            }
                            PictureImage::Unread => continue,
                        };
                        let on_show = self.board.as_ref().is_some_and(|board| {
                            board
                                .buttons
                                .iter()
                                .any(|key| key.appearance["image"] == reference.as_str())
                        });
                        let picture = super::pictures::Picture::load(ctx, &reference, &pixels);
                        self.pictures
                            .arrived(reference, picture, on_show.then_some(now));
                    }
                }
                Ok(Reply::ImagesDropped(result)) => self.image_cleanup_result(result),
                Ok(Reply::IconSaved {
                    cleanup,
                    button,
                    ticket,
                    result,
                }) => {
                    self.icon_saved(&button, ticket, result);
                    self.image_cleanup_result(cleanup);
                }
                Ok(Reply::Theme) => {}
                Ok(Reply::TransferProgress(n)) => {
                    self.transfer_active = true;
                    self.say(format!("{} {n}", tr(self.es, "Transferred bytes:")));
                }
                Ok(Reply::TransferFinished {
                    kind,
                    data,
                    path,
                    image_token,
                }) => {
                    self.transfer_active = false;
                    match kind {
                        TransferKind::Image => {
                            if let Some((button, state)) = self.image_target.take()
                                && button == self.draft.id
                            {
                                let image = string(&data["media_ref"]);
                                if let Some(token) = image_token {
                                    self.prepared_imports.push((token, image.clone()));
                                }
                                if state == self.draft.state {
                                    self.draft.image = image;
                                } else if let Some(state) = state {
                                    self.draft.states.entry(state).or_default().image = Some(image);
                                }
                                self.discard_unused_imports();
                                self.say(tr(self.es, "Image prepared: save within 60 seconds"));
                            } else {
                                if let Some(token) = image_token {
                                    self.queue_image_cleanup([token]);
                                }
                                self.warn(tr(
                                    self.es,
                                    "The key changed. The imported image was not used; choose it again if you still need it.",
                                ));
                            }
                            self.image_path.clear();
                        }
                        TransferKind::Restore => {
                            self.restore_token = data["transfer_id"].as_str().map(str::to_owned);
                            let count = data["summary"]["plugins_count"].as_u64();
                            self.restore_summary = match count {
                                Some(count) => format!(
                                    "{} · {count} plugins",
                                    tr(
                                        self.es,
                                        "This backup will replace your current configuration"
                                    )
                                ),
                                None => tr(
                                    self.es,
                                    "This backup will replace your current configuration",
                                )
                                .into(),
                            };
                        }
                        TransferKind::Export => {
                            self.confirm(tr(self.es, "Export finished"));
                            if let Some(path) = path {
                                self.backup_path.clear();
                                self.exported_backup = Some(path);
                                self.message_kind = super::MessageKind::Exported;
                            }
                        }
                    }
                }
            }
        }
        ControlFlow::Continue(())
    }
}
