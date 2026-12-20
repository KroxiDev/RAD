use super::string;
use crate::{
    native::PictureRead,
    session::{Board, Inspection, coherent},
};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default)]
pub(super) struct Ahead {
    revision: String,
    browsing: Option<String>,
    inspections: BTreeMap<String, Inspection>,
    folders: BTreeMap<String, Board>,
    asked_keys: BTreeSet<String>,
    asked_folders: BTreeSet<String>,
}
impl Ahead {
    pub(super) fn follow(&mut self, board: &Board) {
        let revision = string(&board.folder["view_revision"]);
        if revision != self.revision {
            self.inspections.retain(|_, view| coherent(board, view));
            *self = Self {
                revision,
                inspections: std::mem::take(&mut self.inspections),
                ..Self::default()
            };
        }
    }
    pub(super) fn forget_inspections(&mut self) {
        self.inspections.clear();
        self.asked_keys.clear();
    }
    pub(super) fn forget_inspection(&mut self, id: &str) {
        self.inspections.remove(id);
        self.asked_keys.remove(id);
    }
    pub(super) fn inspection(&self, board: &Board, id: &str) -> Option<&Inspection> {
        self.inspections
            .get(id)
            .filter(|inspection| coherent(board, inspection))
    }
    pub(super) fn keep_inspection(&mut self, board: &Board, inspection: &Inspection) {
        if coherent(board, inspection) {
            self.inspections
                .insert(string(&inspection.button["id"]), inspection.clone());
        }
    }
    pub(super) fn keep_folder(&mut self, folder: Board) {
        if folder.folder["view_revision"] == self.revision.as_str() {
            self.folders.insert(string(&folder.folder["id"]), folder);
        }
    }
    pub(super) fn follows(&self, board: &Board) -> bool {
        board.folder["view_revision"] == self.revision
    }
    pub(super) fn folder<'a>(&'a self, active: &'a Board, id: &str) -> Option<&'a Board> {
        if !self.follows(active) {
            return None;
        }
        if active.folder["id"] == id {
            Some(active)
        } else {
            self.folders
                .get(id)
                .filter(|board| board.folder["view_revision"] == active.folder["view_revision"])
        }
    }
    pub(super) fn attempted_folder(&self, id: &str) -> bool {
        self.asked_folders.contains(id)
    }
    pub(super) fn incomplete(&self, board: &Board) -> bool {
        board
            .buttons
            .iter()
            .filter_map(|key| key.entity["id"].as_str())
            .any(|id| self.inspection(board, id).is_none())
    }
    pub(super) fn retry_missing(&mut self) {
        self.asked_keys
            .retain(|id| self.inspections.contains_key(id));
        self.asked_folders
            .retain(|id| self.folders.contains_key(id));
    }
    pub(super) fn browse(&mut self, board: &Board, folder: Option<&str>) {
        let folder = folder.filter(|id| board.folder["id"] != *id);
        if self.browsing.as_deref() == folder {
            return;
        }
        self.browsing = folder.map(str::to_owned);
        let on_board = |key: &String| {
            board
                .buttons
                .iter()
                .any(|button| button.entity["id"] == key.as_str())
        };
        self.inspections.retain(|key, _| on_board(key));
        self.asked_keys.retain(on_board);
        let nearby = self.nearby_folders(board);
        let wanted = |id: &String| Some(id.as_str()) == folder || nearby.contains(id);
        self.folders.retain(|id, _| wanted(id));
        self.asked_folders.retain(wanted);
    }
    pub(super) fn due_inspection(&self, board: &Board, selected: Option<&str>) -> Option<String> {
        self.browsing
            .as_ref()
            .and_then(|id| self.folders.get(id))
            .into_iter()
            .chain([board])
            .flat_map(|board| &board.buttons)
            .map(|key| string(&key.entity["id"]))
            .find(|id| {
                Some(id.as_str()) != selected
                    && !self.inspections.contains_key(id)
                    && !self.asked_keys.contains(id)
            })
    }
    pub(super) fn asked_inspection(&mut self, id: &str) {
        self.asked_keys.insert(id.to_owned());
    }
    pub(super) fn due_folder(&self, board: &Board) -> Option<String> {
        self.browsing
            .iter()
            .cloned()
            .chain(self.nearby_folders(board))
            .find(|id| !self.folders.contains_key(id) && !self.asked_folders.contains(id))
    }
    pub(super) fn asked_folder(&mut self, id: &str) {
        self.asked_folders.insert(id.to_owned());
    }
    fn nearby_folders(&self, board: &Board) -> Vec<String> {
        let entered = board.buttons.iter().filter_map(|key| {
            let inspection = self.inspections.get(key.entity["id"].as_str()?)?;
            crate::commands::folder_destination(&inspection.actions)
        });
        let mut folders: Vec<String> = Vec::new();
        for folder in board.folder["fields"]["parent_id"]
            .as_str()
            .into_iter()
            .chain(entered)
        {
            if folder != board.folder["id"] && !folders.iter().any(|f| f == folder) {
                folders.push(folder.to_owned());
            }
        }
        folders
    }
    pub(super) fn nearby_pictures(&self, board: &Board) -> Vec<PictureRead> {
        self.nearby_folders(board)
            .iter()
            .filter_map(|id| self.folders.get(id))
            .flat_map(board_pictures)
            .collect()
    }
}
pub(super) fn board_pictures(board: &Board) -> Vec<PictureRead> {
    board
        .buttons
        .iter()
        .flat_map(|key| {
            let refs = key.appearance["image"].as_str().into_iter().chain(
                key.appearance["states"]
                    .as_object()
                    .into_iter()
                    .flat_map(|s| s.values())
                    .filter_map(|f| f["image"].as_str()),
            );
            refs.map(|reference| PictureRead {
                button: string(&key.entity["id"]),
                reference: reference.to_owned(),
                revision: string(&key.entity["view_revision"]),
            })
            .collect::<Vec<_>>()
        })
        .collect()
}
