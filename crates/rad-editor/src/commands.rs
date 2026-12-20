use crate::Request;
use serde_json::{Value, json};
pub struct KeySave<'a> {
    pub id: &'a str,
    pub name: &'a str,
    pub text: &'a str,
    pub image: Option<&'a str>,
    pub text_position: Option<&'a str>,
    pub mode: &'a str,
    pub gesture: &'a str,
    pub order: &'a [usize],
    /// Wait actions of the key, by identifier, with their durations in milliseconds.
    pub waits: &'a [(String, u64)],
    /// Launcher actions and the applications selected for them.
    pub launchers: &'a [(String, String)],
    /// Native Brightness actions and their fixed-step direction.
    pub brightness: &'a [(String, rad_api::BrightnessDirection)],
}
pub fn save_button(save: &KeySave) -> Request {
    use rad_api::{Appearance, Change, FieldEdit, Gesture, Mode, TextPosition};
    let text_position = save.text_position.map(|p| match p {
        "hidden" => Some(TextPosition::Hidden),
        "top" => Some(TextPosition::Top),
        "middle" => Some(TextPosition::Middle),
        "bottom" => Some(TextPosition::Bottom),
        "above_image" => Some(TextPosition::AboveImage),
        "below_image" => Some(TextPosition::BelowImage),
        _ => None,
    });
    let set = |id: &str, edit| Change::Set {
        id: id.into(),
        edit,
    };
    let mut changes = vec![
        set(save.id, FieldEdit::Name(save.name.into())),
        set(
            save.id,
            FieldEdit::Appearance(Appearance {
                states: Default::default(),
                text: save.text.into(),
                image: save.image.map(str::to_owned),
                text_position,
                text_size: None,
                text_color: None,
                text_band: None,
            }),
        ),
        set(
            save.id,
            FieldEdit::Mode(if save.mode == "parallel" {
                Mode::Parallel
            } else {
                Mode::Sequential
            }),
        ),
        set(
            save.id,
            FieldEdit::Gesture(match save.gesture {
                "hold" => Gesture::Hold,
                "long_press" => Gesture::LongPress,
                _ => Gesture::Press,
            }),
        ),
    ];
    changes.extend(
        save.launchers
            .iter()
            .map(|(action, entry)| set(action, FieldEdit::DesktopEntry(entry.clone()))),
    );
    changes.extend(
        save.waits
            .iter()
            .map(|(action, milliseconds)| set(action, FieldEdit::Milliseconds(*milliseconds))),
    );
    changes.extend(save.brightness.iter().map(|(action, direction)| {
        set(
            action,
            FieldEdit::Parameters(rad_api::ActionParameters::Brightness(
                rad_api::BrightnessParameters {
                    direction: *direction,
                },
            )),
        )
    }));
    changes.push(Change::Order {
        id: save.id.into(),
        indices: save.order.to_vec(),
    });
    Request::Edit {
        changes,
        expected_revision: None,
    }
}
pub fn add_action(button: &str, kind: &str, parameters: Value) -> Request {
    Request::AddAction {
        button_id: button.into(),
        type_key: kind.into(),
        parameters: serde_json::from_value(parameters).expect("action draft matches its schema"),
    }
}
#[derive(Clone, Copy)]
pub enum PermissionField {
    Consult,
    Modify,
    Execute,
}
impl PermissionField {
    pub(crate) fn set(self, permissions: &mut rad_api::Permissions, enabled: bool) {
        match self {
            PermissionField::Consult => {
                permissions.consult = enabled;
                if !enabled {
                    permissions.modify = false;
                    permissions.execute = false;
                }
            }
            PermissionField::Modify => {
                permissions.modify = enabled;
                if enabled {
                    permissions.consult = true;
                }
            }
            PermissionField::Execute => {
                permissions.execute = enabled;
                if enabled {
                    permissions.consult = true;
                }
            }
        }
    }
}
pub fn permission_change(value: &Value, field: PermissionField, enabled: bool) -> Value {
    let mut permissions = rad_api::Permissions {
        consult: value["own"]["consult"].as_bool().unwrap_or(true),
        modify: value["own"]["modify"].as_bool().unwrap_or(true),
        execute: value["own"]["execute"].as_bool().unwrap_or(false),
    };
    field.set(&mut permissions, enabled);
    json!({"own":permissions})
}
pub fn folder_destination(actions: &[Value]) -> Option<&str> {
    actions
        .iter()
        .find(|a| a["fields"]["type"] == "enter_folder")
        .and_then(|a| a["fields"]["folder_id"].as_str())
}
pub fn delete_selection(button: &str, actions: &[Value]) -> Request {
    Request::Delete {
        id: folder_destination(actions).unwrap_or(button).into(),
        confirm_contents: true,
    }
}

pub fn move_folder(actions: &[Value], parent: &str, position: usize) -> Option<Request> {
    let folder = folder_destination(actions)?;
    Some(Request::MoveFolder {
        id: folder.into(),
        parent_id: parent.into(),
        position,
    })
}
