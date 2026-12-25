use super::*;
use crate::admin;
use rad_core::configuration::{
    ActionKind, ActionParameters, Appearance, ButtonData, Configuration, ConfigurationError,
    DesktopEntry, Edit, ExternalType, Mode, TextPosition, TextStyle, VisualSource, Wait,
};
use rad_core::identity::EntityIdentity;
pub(super) fn command(request: &rad_api::Request) -> Checked<Command> {
    use rad_api::Request as R;
    match request {
        R::CreateButton {
            folder_id: folder,
            position: pos,
            name,
        }
        | R::CreateFolder {
            parent_id: folder,
            position: pos,
            name,
        } => {
            let folder = parse_id(folder)?;
            if folder.kind() != EntityKind::Folder {
                return Err("invalid_request");
            }
            let position = position(*pos)?;
            let name = name.clone();
            let is_folder = matches!(request, R::CreateFolder { .. });
            Ok(Command::PrepareEdits(vec![Box::new(move |cfg| {
                let folder = resolve(cfg, folder)?;
                Ok(vec![if is_folder {
                    Edit::CreateFolder {
                        parent: folder,
                        position,
                        name,
                    }
                } else {
                    Edit::CreateButton {
                        folder,
                        position,
                        name,
                    }
                }])
            })]))
        }
        R::AddAction {
            button_id,
            type_key,
            parameters,
        } => {
            let id = parse_id(button_id)?;
            let kind = action_kind(type_key, parameters)?;
            Ok(Command::PrepareEdits(vec![Box::new(move |cfg| {
                Ok(vec![Edit::AddAction {
                    button: button(cfg, id)?.binding.identity(),
                    kind,
                }])
            })]))
        }
        R::Edit {
            changes,
            expected_revision,
        } => {
            if changes.is_empty() || changes.len() > 256 {
                return Err("invalid_request");
            }
            let steps = changes
                .iter()
                .map(convert_change)
                .collect::<Checked<Vec<_>>>()?
                .into_iter()
                .map(|change| {
                    Box::new(move |cfg: &Configuration| change.prepare(cfg))
                        as rad_authority::EditPreparation
                })
                .collect();
            Ok(match expected_revision {
                Some(revision) => Command::CheckedEdits {
                    expected_revision: decimal(revision)?,
                    steps,
                },
                None => Command::PrepareEdits(steps),
            })
        }
        _ => admin::command(request),
    }
}
fn action_kind(type_key: &str, parameters: &rad_api::ActionParameters) -> Checked<ActionKind> {
    Ok(match (type_key, parameters) {
        ("sleep", rad_api::ActionParameters::None) => ActionKind::Sleep,
        ("brightness", rad_api::ActionParameters::Brightness(p)) => {
            ActionKind::Brightness(brightness_direction(p.direction))
        }
        ("launcher", rad_api::ActionParameters::Launcher(p)) => {
            ActionKind::Launcher(launcher(&p.desktop_entry)?)
        }
        ("wait", rad_api::ActionParameters::Wait(p)) => {
            ActionKind::Wait(milliseconds(p.milliseconds)?)
        }
        (name, rad_api::ActionParameters::Plugin(p)) => ActionKind::External {
            type_key: external_key(name, ':')?,
            parameters: parameter_bytes(p)?,
        },
        _ => return Err("invalid_request"),
    })
}
pub(super) fn resolve(
    cfg: &Configuration,
    id: ShortId,
) -> Result<EntityIdentity, ConfigurationError> {
    cfg.data()
        .folders
        .iter()
        .map(|f| f.binding)
        .chain(cfg.data().buttons.iter().map(|b| b.binding))
        .chain(
            cfg.data()
                .buttons
                .iter()
                .flat_map(|b| b.actions.iter().map(|a| a.binding)),
        )
        .find(|b| b.short() == id)
        .map(|b| b.identity())
        .ok_or(ConfigurationError::NotFound)
}
pub(super) fn position(position: usize) -> Checked<usize> {
    if position < 32 {
        Ok(position)
    } else {
        Err("invalid_request")
    }
}

pub(super) fn button(cfg: &Configuration, id: ShortId) -> Result<&ButtonData, ConfigurationError> {
    cfg.data()
        .buttons
        .iter()
        .find(|b| b.binding.short() == id)
        .ok_or(ConfigurationError::NotFound)
}
fn launcher(entry: &str) -> Checked<DesktopEntry> {
    DesktopEntry::new(entry.into()).map_err(|_| "invalid_request")
}
fn milliseconds(value: u64) -> Checked<Wait> {
    Wait::new(value).map_err(|_| "invalid_request")
}
fn parameters(value: &rad_api::ActionParameters) -> Checked<ActionParameters> {
    Ok(match value {
        rad_api::ActionParameters::None => return Err("invalid_request"),
        rad_api::ActionParameters::Brightness(p) => {
            ActionParameters::Brightness(brightness_direction(p.direction))
        }
        rad_api::ActionParameters::Plugin(p) => ActionParameters::External(parameter_bytes(p)?),
        rad_api::ActionParameters::Launcher(p) => {
            ActionParameters::Launcher(launcher(&p.desktop_entry)?)
        }
        rad_api::ActionParameters::Wait(p) => ActionParameters::Wait(milliseconds(p.milliseconds)?),
    })
}
enum Change {
    AddAction(ShortId, ActionKind),
    RemoveAction(ShortId),
    Gesture(ShortId, rad_core::configuration::Gesture),
    Name(ShortId, String),
    Visual(ShortId, VisualSource),
    Appearance {
        states: Option<std::collections::BTreeMap<String, rad_core::configuration::StateFace>>,
        id: ShortId,
        text: String,
        image: Option<String>,
        text_position: Option<Option<TextPosition>>,
        text_size: Option<u8>,
        text_color: Option<[u8; 3]>,
        text_band: Option<bool>,
    },
    Mode(ShortId, Mode),
    Parameters(ShortId, ActionParameters),
    Order(ShortId, Vec<usize>),
    Move(ShortId, usize),
    MoveInto(ShortId, ShortId),
}
fn convert_change(change: &rad_api::Change) -> Checked<Change> {
    use rad_api::{Change as C, FieldEdit as F};
    Ok(match change {
        C::AddAction {
            button_id,
            type_key,
            parameters,
        } => Change::AddAction(parse_id(button_id)?, action_kind(type_key, parameters)?),
        C::RemoveAction { id } => {
            let id = parse_id(id)?;
            if id.kind() != EntityKind::Action {
                return Err("invalid_request");
            }
            Change::RemoveAction(id)
        }
        C::Order { id, indices } => Change::Order(parse_id(id)?, indices.clone()),
        C::Move { id, position: pos } => Change::Move(parse_id(id)?, position(*pos)?),
        C::MoveInto { id, folder_id } => {
            let id = parse_id(id)?;
            let folder = parse_id(folder_id)?;
            if id.kind() != EntityKind::Button || folder.kind() != EntityKind::Folder {
                return Err("invalid_request");
            }
            Change::MoveInto(id, folder)
        }
        C::Set { id, edit } => {
            let target = parse_id(id)?;
            let max = if matches!(edit, F::Appearance(_)) {
                32768
            } else if matches!(edit, F::Parameters(_) | F::Visual(_)) {
                17408
            } else {
                8192
            };
            if serde_json::to_vec(
                &serde_json::to_value(edit).map_err(|_| "invalid_request")?["value"],
            )
            .map_err(|_| "invalid_request")?
            .len()
                > max
            {
                return Err("invalid_request");
            }
            match edit {
                F::Gesture(v) => Change::Gesture(
                    target,
                    match v {
                        rad_api::Gesture::Press => rad_core::configuration::Gesture::Press,
                        rad_api::Gesture::Hold => rad_core::configuration::Gesture::Hold,
                        rad_api::Gesture::LongPress => rad_core::configuration::Gesture::LongPress,
                    },
                ),
                F::Name(name) => Change::Name(target, name.clone()),
                F::Visual(v) => Change::Visual(
                    target,
                    if v.type_key == "manual" {
                        VisualSource::Manual
                    } else {
                        VisualSource::External {
                            type_key: external_key(&v.type_key, '#')?,
                            configuration: parameter_bytes(
                                v.parameters.as_ref().ok_or("invalid_request")?,
                            )?,
                        }
                    },
                ),
                F::Mode(mode) => Change::Mode(
                    target,
                    match mode {
                        rad_api::Mode::Sequential => Mode::Sequential,
                        rad_api::Mode::Parallel => Mode::Parallel,
                    },
                ),
                F::Appearance(v) => Change::Appearance {
                    states: v
                        .states
                        .as_ref()
                        .map(|states| {
                            states
                                .iter()
                                .map(|(id, f)| {
                                    Ok((
                                        id.clone(),
                                        rad_core::configuration::StateFace {
                                            text: f.text.clone(),
                                            image: f.image.clone(),
                                            text_style: TextStyle {
                                                position: f.text_position.map(text_position),
                                                size: text_size(f.text_size)?,
                                                color: text_color(f.text_color.as_deref())?,
                                                band: f.text_band.unwrap_or(true),
                                            },
                                        },
                                    ))
                                })
                                .collect::<Checked<_>>()
                        })
                        .transpose()?,
                    id: target,
                    text: v.text.clone(),
                    image: v.image.clone(),
                    text_position: v.text_position.map(|p| p.map(text_position)),
                    text_size: v.text_size.map(text_size).transpose()?,
                    text_color: v
                        .text_color
                        .as_ref()
                        .map(|c| text_color(c.as_deref()))
                        .transpose()?,
                    text_band: v.text_band.map(|b| b.unwrap_or(true)),
                },
                F::DesktopEntry(v) => {
                    Change::Parameters(target, ActionParameters::Launcher(launcher(v)?))
                }
                F::Milliseconds(v) => {
                    Change::Parameters(target, ActionParameters::Wait(milliseconds(*v)?))
                }
                F::Parameters(v) => Change::Parameters(target, parameters(v)?),
            }
        }
    })
}
impl Change {
    fn prepare(self, cfg: &Configuration) -> Result<Vec<Edit>, ConfigurationError> {
        let e = match self {
            Self::AddAction(id, kind) => Edit::AddAction {
                button: button(cfg, id)?.binding.identity(),
                kind,
            },
            Self::RemoveAction(id) => Edit::RemoveAction {
                action: resolve(cfg, id)?,
            },
            Self::Gesture(id, gesture) => Edit::SetGesture {
                button: button(cfg, id)?.binding.identity(),
                gesture,
            },
            Self::Visual(id, visual) => Edit::SetVisual {
                button: button(cfg, id)?.binding.identity(),
                visual,
            },
            Self::Name(id, name) => Edit::SetName {
                button: button(cfg, id)?.binding.identity(),
                name,
            },
            Self::Appearance {
                states,
                id,
                text,
                image,
                text_position,
                text_size,
                text_color,
                text_band,
            } => {
                let b = button(cfg, id)?;
                Edit::SetAppearance {
                    button: b.binding.identity(),
                    appearance: Appearance {
                        states: states.unwrap_or_else(|| b.appearance.states.clone()),
                        text,
                        image,
                        text_style: TextStyle {
                            position: text_position.unwrap_or(b.appearance.text_style.position),
                            size: text_size.unwrap_or(b.appearance.text_style.size),
                            color: text_color.unwrap_or(b.appearance.text_style.color),
                            band: text_band.unwrap_or(b.appearance.text_style.band),
                        },
                    },
                }
            }
            Self::Parameters(id, parameters) => Edit::SetParameters {
                action: resolve(cfg, id)?,
                parameters,
            },
            Self::Mode(id, mode) => {
                let b = button(cfg, id)?;
                Edit::SetPlan {
                    button: b.binding.identity(),
                    mode,
                    order: b.actions.iter().map(|a| a.binding.identity()).collect(),
                }
            }
            Self::Order(id, indices) => {
                let b = button(cfg, id)?;
                let order = indices
                    .into_iter()
                    .map(|i| {
                        b.actions
                            .get(i)
                            .map(|a| a.binding.identity())
                            .ok_or(ConfigurationError::InvalidActions)
                    })
                    .collect::<Result<_, _>>()?;
                Edit::SetPlan {
                    button: b.binding.identity(),
                    mode: b.mode,
                    order,
                }
            }
            Self::Move(id, position) => {
                let b = button(cfg, id)?;
                let folder = cfg
                    .data()
                    .folders
                    .iter()
                    .find(|f| f.slots.contains(&Some(b.binding.identity())))
                    .ok_or(ConfigurationError::NotFound)?;
                Edit::MoveButton {
                    button: b.binding.identity(),
                    folder: folder.binding.identity(),
                    position,
                }
            }
            Self::MoveInto(id, folder) => Edit::MoveIntoFolder {
                button: button(cfg, id)?.binding.identity(),
                folder: resolve(cfg, folder)?,
            },
        };
        Ok(vec![e])
    }
}

fn external_key(name: &str, separator: char) -> Checked<ExternalType> {
    let (plugin, kind) = name.split_once(separator).ok_or("invalid_request")?;
    ExternalType::new(plugin.into(), kind.into()).map_err(|_| "invalid_request")
}
fn parameter_bytes(value: &rad_api::PluginParameters) -> Checked<Vec<u8>> {
    let bytes = serde_json::to_vec(value).map_err(|_| "invalid_request")?;
    if bytes.len() > 16384 {
        return Err("invalid_request");
    }
    serde_json::from_slice::<rad_plugin_contract::Parameters>(&bytes)
        .map_err(|_| "invalid_request")?;
    Ok(bytes)
}

fn brightness_direction(
    direction: rad_api::BrightnessDirection,
) -> rad_core::configuration::BrightnessDirection {
    match direction {
        rad_api::BrightnessDirection::Increase => {
            rad_core::configuration::BrightnessDirection::Increase
        }
        rad_api::BrightnessDirection::Decrease => {
            rad_core::configuration::BrightnessDirection::Decrease
        }
    }
}

fn text_position(p: rad_api::TextPosition) -> TextPosition {
    match p {
        rad_api::TextPosition::Top => TextPosition::Top,
        rad_api::TextPosition::Middle => TextPosition::Middle,
        rad_api::TextPosition::Bottom => TextPosition::Bottom,
        rad_api::TextPosition::AboveImage => TextPosition::AboveImage,
        rad_api::TextPosition::BelowImage => TextPosition::BelowImage,
        rad_api::TextPosition::Hidden => TextPosition::Hidden,
    }
}
fn text_size(size: Option<u8>) -> Checked<u8> {
    let size = size.unwrap_or(13);
    if (8..=24).contains(&size) {
        Ok(size)
    } else {
        Err("invalid_request")
    }
}
fn text_color(color: Option<&str>) -> Checked<[u8; 3]> {
    let Some(c) = color else {
        return Ok([255; 3]);
    };
    if c.len() != 7 || !c.starts_with('#') || !c.as_bytes()[1..].iter().all(u8::is_ascii_hexdigit) {
        return Err("invalid_request");
    }
    Ok([
        u8::from_str_radix(&c[1..3], 16).unwrap(),
        u8::from_str_radix(&c[3..5], 16).unwrap(),
        u8::from_str_radix(&c[5..7], 16).unwrap(),
    ])
}
