use super::{ahead::Ahead, look::Look, settings::layout, tr};
use crate::{preferences::Language, session::Board};
use eframe::egui;
use serde_json::Value;

#[derive(PartialEq, Eq)]
pub(super) struct MovePath {
    pub source: String,
    labels: Vec<String>,
}

impl MovePath {
    pub(super) fn new(source: &str) -> Self {
        Self {
            source: source.to_owned(),
            labels: Vec::new(),
        }
    }
}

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
    mut moving: Option<&mut MovePath>,
) -> Option<String> {
    let exclude = moving.as_ref().map(|path| path.source.as_str());
    let parent = board.folder["fields"]["parent_id"]
        .as_str()
        .filter(|id| Some(*id) != exclude);
    let name = moving
        .as_ref()
        .and_then(|path| path.labels.last().cloned())
        .unwrap_or_else(|| {
            board.folder["fields"]["name"]
                .as_str()
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| tr(es, if parent.is_some() { "Folder" } else { "Main" }))
                .to_owned()
        });
    let children = board
        .buttons
        .iter()
        .filter_map(|key| {
            let view = ahead.inspection(board, key.entity["id"].as_str()?)?;
            let child = crate::commands::folder_destination(&view.actions)?;
            (Some(child) != exclude).then(|| (child, key_label(&key.entity)))
        })
        .collect::<Vec<_>>();
    if parent.is_none() && children.is_empty() {
        ui.add(egui::Label::new(&name).truncate())
            .on_hover_text(name);
        return None;
    }
    let mut next = None;
    layout::combo("browse-folder", ui.available_width(), look)
        .selected_text(&name)
        .show_ui(ui, |ui| {
            if let Some(parent) = parent
                && ui
                    .selectable_label(false, tr(es, "Go back to the parent folder"))
                    .clicked()
            {
                if let Some(path) = moving.as_deref_mut() {
                    path.labels.pop();
                }
                next = Some(parent.to_owned());
            }
            for (child, label) in children {
                if ui.selectable_label(false, &label).clicked() {
                    if let Some(path) = moving.as_deref_mut() {
                        path.labels.push(label);
                    }
                    next = Some(child.to_owned());
                }
            }
        })
        .response
        .on_hover_text(name);
    next
}
