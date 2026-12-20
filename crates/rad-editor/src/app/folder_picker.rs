use super::{ahead::Ahead, look::Look, settings::layout, tr};
use crate::{preferences::Language, session::Board};
use eframe::egui;
use serde_json::Value;

pub(super) fn key_label(entity: &Value) -> String {
    let name = entity["fields"]["name"].as_str().unwrap_or_default();
    let Some(position) = entity["fields"]["position"]
        .as_u64()
        .and_then(|p| p.checked_add(1))
    else {
        return name.to_owned();
    };
    if name.is_empty() {
        position.to_string()
    } else {
        format!("{position} · {name}")
    }
}

pub(super) fn choose(
    ui: &mut egui::Ui,
    look: &Look,
    es: Language,
    board: &Board,
    ahead: &Ahead,
) -> Option<String> {
    let name = board.folder["fields"]["name"]
        .as_str()
        .filter(|s| !s.is_empty())
        .unwrap_or(tr(es, "Main"));
    let parent = board.folder["fields"]["parent_id"].as_str();
    let children = board
        .buttons
        .iter()
        .filter_map(|key| {
            let view = ahead.inspection(board, key.entity["id"].as_str()?)?;
            let child = crate::commands::folder_destination(&view.actions)?;
            Some((child, key_label(&key.entity)))
        })
        .collect::<Vec<_>>();
    if parent.is_none() && children.is_empty() {
        ui.add(egui::Label::new(name).truncate())
            .on_hover_text(name);
        return None;
    }
    let mut next = None;
    layout::combo("browse-folder", ui.available_width(), look)
        .selected_text(name)
        .show_ui(ui, |ui| {
            if let Some(parent) = parent
                && ui
                    .selectable_label(false, tr(es, "Go back to the parent folder"))
                    .clicked()
            {
                next = Some(parent.to_owned());
            }
            for (child, label) in children {
                if ui.selectable_label(false, label).clicked() {
                    next = Some(child.to_owned());
                }
            }
        })
        .response
        .on_hover_text(name);
    next
}
