use super::{
    App, MessageKind,
    clipboard::{copy_button, diagnostic},
    look::{Icon, Look, icon_button, paint_icon, state_pill},
    string, tr,
};
use crate::service::Action;
use eframe::egui;

pub(super) const HEIGHT: f32 = 64.;

impl App {
    pub(super) fn bar(&mut self, ui: &mut egui::Ui, look: &Look) {
        self.header(ui, look, false);
    }
    pub(super) fn settings_bar(&mut self, ui: &mut egui::Ui, look: &Look) {
        self.header(ui, look, true);
    }

    fn header(&mut self, ui: &mut egui::Ui, look: &Look, settings: bool) {
        let gap = ui.spacing().item_spacing.y;
        ui.spacing_mut().item_spacing.y = 0.;
        let header = look
            .panel(look.surface, 0)
            .inner_margin(egui::Margin::symmetric(26, 0))
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = gap;
                ui.allocate_ui_with_layout(
                    egui::vec2(ui.available_width(), HEIGHT),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        ui.set_min_height(HEIGHT);
                        let layer =
                            egui::LayerId::new(ui.layer_id().order, ui.id().with("identity"));
                        ui.ctx().set_sublayer(ui.layer_id(), layer);
                        ui.scope_builder(egui::UiBuilder::new().layer_id(layer), |ui| {
                            self.identity(ui, look)
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            self.navigation_button(ui, look, settings);
                        });
                    },
                );
                if !settings {
                    self.notices_bar(ui, look);
                }
            })
            .response
            .rect;
        ui.spacing_mut().item_spacing.y = gap;
        ui.painter().hline(
            header.x_range(),
            header.bottom() - 0.5,
            egui::Stroke::new(1., look.line),
        );
    }
    fn identity(&self, ui: &mut egui::Ui, look: &Look) {
        ui.spacing_mut().item_spacing.x = 10.;
        let (brand, _) = ui.allocate_exact_size(egui::Vec2::splat(26.), egui::Sense::hover());
        paint_icon(ui.painter(), brand.center(), Icon::Brand, look.text);
        let mut brand = egui::text::LayoutJob::simple_singleline(
            tr(self.es, "RAD").to_owned(),
            egui::FontId::proportional(19.),
            look.text,
        );
        brand.sections[0].format.extra_letter_spacing = 1.5;
        look.heading_label(ui, ui.painter().layout_job(brand));
        ui.add_space(12.);
        let (divider, _) = ui.allocate_exact_size(egui::vec2(1., 22.), egui::Sense::hover());
        ui.painter().rect_filled(divider, 0., look.border);
        ui.add_space(12.);
        let (device, _) = ui.allocate_exact_size(egui::Vec2::splat(20.), egui::Sense::hover());
        paint_icon(ui.painter(), device.center(), Icon::Deck, look.sub);
        let xl = self
            .board
            .as_ref()
            .is_some_and(|b| b.grid == crate::session::Grid::XL)
            || crate::session::Grid::from_status(&self.status) == Ok(crate::session::Grid::XL);
        ui.label(
            egui::RichText::new(tr(
                self.es,
                if xl { "Stream Deck XL" } else { "Stream Deck" },
            ))
            .size(13.5),
        );
        if self.connected {
            let (dot, label) = match self.status["deck_state"].as_str() {
                Some("connected") => (look.ok, "Connected"),
                Some("disconnected") => (look.warn, "Disconnected"),
                Some("disabled") => (look.muted, "Disabled"),
                Some("inaccessible") => (look.warn, "No access"),
                _ => (look.muted, "Deck state unknown"),
            };
            ui.add_space(4.);
            state_pill(ui, look, dot, tr(self.es, label))
                .on_hover_text(crate::status::deck_label(&self.status, self.es));
        }
    }
    fn navigation_button(&mut self, ui: &mut egui::Ui, look: &Look, settings: bool) {
        let (icon, text) = if settings {
            ("arrow-left", "Back to keys")
        } else {
            ("gear", "Settings")
        };
        let title = tr(self.es, text);
        let galley = ui.painter().layout_no_wrap(
            title.to_owned(),
            egui::FontId::proportional(14.),
            look.sub,
        );
        let size = egui::vec2(galley.size().x + 54., 36.);
        let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
        response.widget_info(|| {
            egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), title)
        });
        if response.hovered() || response.has_focus() {
            ui.painter().rect_filled(rect, 9., look.hover);
        }
        let color = if response.hovered() || response.has_focus() {
            look.text
        } else {
            look.sub
        };
        paint_icon(
            ui.painter(),
            rect.left_center() + egui::vec2(22., 0.),
            Icon::Phosphor(icon),
            color,
        );
        ui.painter().galley_with_override_text_color(
            rect.left_center() + egui::vec2(40., -galley.size().y / 2.),
            galley,
            color,
        );
        if response
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked()
        {
            if settings {
                self.leave_settings();
            } else {
                self.open_settings(crate::screens::Section::General);
            }
        }
    }
    pub(super) fn board_heading(&mut self, ui: &mut egui::Ui, look: &Look) {
        let Some(board) = &self.board else { return };
        let title = board.folder["fields"]["name"]
            .as_str()
            .filter(|s| !s.is_empty())
            .unwrap_or(tr(self.es, "Main"))
            .to_owned();
        if let Some(parent) = self.parent_folder()
            && icon_button(
                ui,
                look,
                Icon::Back,
                tr(self.es, "Go back to the parent folder"),
            )
            .clicked()
            && self.can_leave_key()
        {
            self.send(crate::Request::Navigate { folder_id: parent });
        }
        let font = (ui.available_width() * 0.0265).clamp(19., 24.);
        let galley = super::look::single_line(
            ui.painter(),
            &title,
            ui.available_width() - 90.,
            font,
            look.text,
        );
        look.heading_label(ui, galley).on_hover_text(title);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.add_enabled_ui(self.connected, |ui| {
                if icon_button(ui, look, Icon::Redo, tr(self.es, "Redo (Ctrl+Shift+Z)")).clicked() {
                    self.send(crate::Request::Redo {});
                }
                if icon_button(ui, look, Icon::Undo, tr(self.es, "Undo (Ctrl+Z)")).clicked() {
                    self.send(crate::Request::Undo {});
                }
            });
        });
    }
    pub(super) fn can_retry_board(&self) -> bool {
        self.connected
            && !self.force
            && !self.worker.busy()
            && !self.transfer_active
            && self.awaiting_board()
    }
    fn notices_bar(&mut self, ui: &mut egui::Ui, look: &Look) {
        if self.attempted && !self.connected {
            ui.add_space(2.);
            self.service_bar(ui, look);
        }
        if self.can_retry_board() {
            ui.horizontal_wrapped(|ui| {
                ui.colored_label(look.warn, tr(self.es, "Could not read this folder."));
                if ui.button(tr(self.es, "Retry")).clicked() {
                    if self.key_panel.move_destination().is_some() {
                        self.retry_board();
                    } else {
                        self.force = true;
                    }
                }
            });
        }
        self.service_warning_bar(ui, look);
        let attention = crate::status::plugin_attention_states(&self.status);
        if self.connected && !attention.is_empty() {
            ui.horizontal_wrapped(|ui| {
                if ui.button(tr(self.es, "Plugins")).clicked() {
                    self.open_settings(crate::screens::Section::Plugins);
                }
                for state in attention {
                    ui.colored_label(look.warn, state.label(self.es));
                }
            });
        }
        if let Some(notice) = crate::status::recovery_notice(&self.status, self.es) {
            ui.colored_label(look.warn, notice);
        }
        self.previous_exit_notice(ui, look);
    }
    fn previous_exit_notice(&mut self, ui: &mut egui::Ui, look: &Look) {
        let Some((code, at)) = crate::diagnostics::previous_exit(&self.status) else {
            return;
        };
        if !self.connected || self.previous_exit_seen.as_ref() == Some(&(code.clone(), at.clone()))
        {
            return;
        }
        ui.horizontal_wrapped(|ui| {
            ui.colored_label(look.warn, tr(self.es, "RAD restarted after an error"));
            diagnostic(
                ui,
                self.es,
                &mut self.copied_key,
                "previous-exit",
                &crate::diagnostics::previous_exit_details(&code, &at),
            );
            if ui.button(tr(self.es, "Dismiss")).clicked() {
                self.previous_exit_seen = Some((code, at));
            }
        });
    }
    fn service_bar(&mut self, ui: &mut egui::Ui, look: &Look) {
        let Some((kind, code)) = self.service_notice() else {
            ui.colored_label(look.muted, tr(self.es, "Starting RAD…"));
            return;
        };
        ui.horizontal_wrapped(|ui| {
            ui.colored_label(look.warn, tr(self.es, kind.message()));
            for action in kind.actions() {
                match action {
                    Action::Retry => {
                        if ui.add(look.primary(tr(self.es, "Retry"))).clicked() {
                            self.retry_service(&ui.ctx().clone());
                        }
                    }
                    Action::ViewDetails => {
                        diagnostic(
                            ui,
                            self.es,
                            &mut self.copied_key,
                            "service",
                            &super::service::service_diagnostic(code),
                        );
                    }
                }
            }
        });
    }
    pub(super) fn prepare_status(&mut self, ui: &egui::Ui) -> bool {
        if let MessageKind::Confirmation { expires_at } = &mut self.message_kind {
            let now = ui.input(|i| i.time);
            let remaining = *expires_at.get_or_insert(now + 10.) - now;
            if remaining <= 0. {
                self.say("");
            } else if remaining <= 1. {
                ui.ctx().request_repaint();
            } else {
                ui.ctx().request_repaint_after_secs((remaining - 1.) as f32);
            }
        }
        !self.message.is_empty()
            || matches!(&self.message_kind, MessageKind::Error(detail) if !detail.is_empty())
            || self.connected
                && self.status["storage_state"]
                    .as_str()
                    .is_some_and(|s| s != "ready" && !s.is_empty())
    }
    pub(super) fn status_line(&mut self, ui: &mut egui::Ui, look: &Look) {
        ui.horizontal_wrapped(|ui| {
            let color = match self.message_kind {
                MessageKind::Error(_) => look.danger,
                MessageKind::Confirmation {
                    expires_at: Some(end),
                } => {
                    let remaining = end - ui.input(|i| i.time);
                    look.muted.gamma_multiply(remaining.clamp(0., 1.) as f32)
                }
                _ => look.muted,
            };
            ui.label(egui::RichText::new(&self.message).color(color).small());
            match &self.message_kind {
                MessageKind::Info | MessageKind::Confirmation { .. } => {}
                MessageKind::Error(detail) => {
                    diagnostic(ui, self.es, &mut self.copied_key, "status", detail)
                }
                MessageKind::Exported => {
                    if let Some(path) = self.exported_backup.as_ref().and_then(|path| path.to_str())
                    {
                        copy_button(ui, &mut self.copied_key, tr(self.es, "Copy path"), path);
                    }
                }
            }
            let storage = string(&self.status["storage_state"]);
            if self.connected && !storage.is_empty() && storage != "ready" {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        egui::RichText::new(crate::status::describe_error(&storage, self.es))
                            .color(look.warn)
                            .small(),
                    );
                });
            }
        });
    }
}
