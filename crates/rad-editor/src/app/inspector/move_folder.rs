use super::{App, Icon, KeyPanel, Look, Page, labeled_button, tr};
use crate::{
    app::{FolderMove, folder_picker},
    commands,
    native::Job,
    preferences::Language,
    session::Board,
};
use eframe::egui;
use serde_json::Value;

impl KeyPanel {
    pub(in crate::app) fn move_destination(&self) -> Option<&str> {
        match &self.page {
            Page::MoveFolder { destination, .. } => Some(destination),
            _ => None,
        }
    }
}

impl App {
    pub(super) fn moving_selected(&self) -> bool {
        self.control
            .selected()
            .is_some_and(|id| self.moving_keys.contains_key(id))
    }

    pub(super) fn move_folder_button(&mut self, ui: &mut egui::Ui, look: &Look, source: &str) {
        let Some(board) = self
            .board
            .as_ref()
            .filter(|board| self.ahead.follows(board))
        else {
            return;
        };
        if labeled_button(
            ui,
            Icon::Phosphor("folders"),
            tr(self.es, "Move folder"),
            look.sub,
            false,
            0.,
        )
        .clicked()
        {
            self.key_panel.page = Page::MoveFolder {
                revision: super::string(&board.folder["view_revision"]),
                path: folder_picker::MovePath::new(source),
                destination: super::string(&board.folder["id"]),
                position: None,
            };
        }
    }

    pub(super) fn move_folder_panel(&mut self, ui: &mut egui::Ui, look: &Look, actions: &[Value]) {
        let es = self.es;
        self.tool_title(ui, look, tr(es, "Move folder"));
        let retry_here = !self.awaiting_board() && !self.worker.busy() && !self.force;
        let Page::MoveFolder {
            revision,
            path,
            destination,
            position,
        } = &mut self.key_panel.page
        else {
            return;
        };
        let source = commands::folder_destination(actions);
        let Some(active) = self.board.as_ref().filter(|board| {
            self.connected
                && self.ahead.follows(board)
                && board.folder["view_revision"] == *revision
                && source == Some(path.source.as_str())
                && source != Some(destination.as_str())
        }) else {
            self.key_panel.page = Page::Key;
            self.warn(tr(es, "The deck changed. Choose the destination again."));
            return;
        };
        let Some(board) = self.ahead.folder(active, destination) else {
            if retry_here && self.ahead.attempted_folder(destination) {
                ui.colored_label(look.warn, tr(es, "Could not read this folder."));
                if ui.button(tr(es, "Retry")).clicked() {
                    self.retry_board();
                }
            }
            return;
        };
        ui.label(look.muted_text(tr(es, "Destination folder")));
        if let Some(next) = folder_picker::choose(ui, look, es, board, &self.ahead, Some(path)) {
            *destination = next;
            *position = None;
            ui.ctx().request_repaint();
            return;
        }
        if retry_here && self.ahead.incomplete(board) {
            ui.colored_label(look.warn, tr(es, "Some keys could not be read."));
            if ui.button(tr(es, "Retry")).clicked() {
                self.retry_board();
                return;
            }
        }
        ui.add_space(4.);
        free_positions(ui, look, es, board, position);
        let job = position.and_then(|slot| {
            Some(Job::MoveFolder {
                revision: revision.clone(),
                request: commands::move_folder(actions, destination, slot)?,
            })
        });
        ui.add_space(8.);
        ui.allocate_ui_with_layout(
            egui::vec2(ui.available_width(), 36.),
            egui::Layout::right_to_left(egui::Align::Center),
            |ui| {
                if let Some(job) = job
                    && ui
                        .add(look.primary(tr(es, "Move")).min_size(egui::vec2(90., 36.)))
                        .clicked()
                    && self.command(job)
                {
                    self.moving_keys
                        .insert(self.draft.id.clone(), FolderMove::Submitted);
                    self.force = true;
                    self.key_panel.page = Page::Key;
                }
                if ui
                    .add(egui::Button::new(tr(es, "Cancel")).frame_when_inactive(false))
                    .clicked()
                {
                    self.leave_inspector();
                }
            },
        );
    }
}

fn free_positions(
    ui: &mut egui::Ui,
    look: &Look,
    es: Language,
    board: &Board,
    position: &mut Option<usize>,
) {
    let columns = board.grid.columns();
    let slots = &board.folder["fields"]["slots"];
    let free = |index| slots.get(index).is_some_and(Value::is_null);
    *position = position.filter(|&index| index < board.grid.key_count() && free(index));
    if !(0..board.grid.key_count()).any(free) {
        ui.label(tr(es, "No free positions in this folder."));
        return;
    }
    ui.label(look.muted_text(tr(es, "Choose an empty key for the folder")));
    let gap = 5.;
    let side = ((ui.available_width() + gap) / columns as f32 - gap).floor();
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing = egui::Vec2::splat(gap);
        ui.spacing_mut().button_padding = egui::Vec2::splat(2.);
        for row in 0..board.grid.rows() {
            ui.horizontal(|ui| {
                for col in 0..columns {
                    let index = row * columns + col;
                    let size = egui::Vec2::splat(side);
                    if free(index) {
                        let number = (index + 1).to_string();
                        let button = if *position == Some(index) {
                            look.primary(&number)
                        } else {
                            egui::Button::new(number)
                        };
                        if ui.add_sized(size, button).clicked() {
                            *position = Some(index);
                        }
                    } else {
                        let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
                        ui.painter().rect_filled(rect, 8., look.field);
                        ui.painter().circle_filled(rect.center(), 3., look.border);
                    }
                }
            });
        }
    });
}
