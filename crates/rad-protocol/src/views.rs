use super::*;
use rad_api::{
    AppearanceView, BoardView, EntityFields, EntityView, Grid, InspectorView, KeyView, Slot,
};
use rad_authority::{ActionType, ButtonView, Visible};
use rad_core::configuration::Appearance;

pub(super) fn revision(a: &Authority, c: IncomingContext) -> Checked<String> {
    a.view_revision(c.origin)
        .map(|r| r.value().to_string())
        .ok_or("resource_exhausted")
}
fn permission(p: rad_core::permissions::Permissions) -> rad_api::Permissions {
    rad_api::Permissions {
        consult: p.consult(),
        modify: p.modify(),
        execute: p.execute(),
    }
}
fn local(p: rad_core::permissions::LocalPermissions) -> rad_api::LocalPermissions {
    match p.own_value() {
        Some(p) => rad_api::LocalPermissions::Own(permission(p)),
        None => rad_api::LocalPermissions::Inherit(true),
    }
}
pub(super) fn get(
    a: &Authority,
    c: IncomingContext,
    id: ShortId,
    rev: &str,
) -> Checked<EntityView> {
    if id.kind() != EntityKind::Folder {
        return Ok(entity(&a.get(c.origin, id).ok_or("not_found")?, rev));
    }
    let f = a.folder(c.origin, id).ok_or("not_found")?;
    let fields = rad_api::FolderFields {
        name: f.name,
        entry_button_id: f.entry_button.map(|b| short(b.short())),
        parent_id: f.parent_binding.map(|b| short(b.short())),
        slots: f
            .slots
            .into_iter()
            .map(|s| {
                s.map(|b| match b {
                    Visible::Restricted => Slot::Restricted {},
                    Visible::Visible(b) => Slot::Visible {
                        id: short(b.short()),
                    },
                })
            })
            .collect(),
    };
    Ok(visible(id, EntityFields::Folder(fields), rev))
}
fn visible(id: ShortId, entity: EntityFields, rev: &str) -> EntityView {
    let sections = if matches!(entity, EntityFields::Button(_)) {
        vec![rad_api::Section::Appearance, rad_api::Section::Actions]
    } else {
        vec![]
    };
    EntityView {
        visibility: rad_api::Visibility::Visible,
        id: short(id),
        entity,
        view_revision: rev.into(),
        sections,
    }
}
pub(super) fn entity(view: &rad_authority::EntityView, rev: &str) -> EntityView {
    match view {
        rad_authority::EntityView::Button(b) => button(b, rev),
        rad_authority::EntityView::Action(v) => visible(v.binding.short(), action_fields(v), rev),
    }
}
pub(super) fn read_button(
    a: &Authority,
    c: IncomingContext,
    id: ShortId,
) -> Checked<(ButtonView, rad_authority::AppearanceView)> {
    let Some(rad_authority::EntityView::Button(button)) = a.get(c.origin, id) else {
        return Err("not_found");
    };
    Ok((button, a.appearance(c.origin, id).ok_or("not_found")?))
}
fn button(b: &ButtonView, rev: &str) -> EntityView {
    let fields = rad_api::ButtonFields {
        gesture: match b.gesture {
            rad_core::configuration::Gesture::Press => rad_api::Gesture::Press,
            rad_core::configuration::Gesture::Hold => rad_api::Gesture::Hold,
            rad_core::configuration::Gesture::LongPress => rad_api::Gesture::LongPress,
        },
        name: b.name.clone(),
        mode: match b.mode {
            rad_core::configuration::Mode::Sequential => rad_api::Mode::Sequential,
            rad_core::configuration::Mode::Parallel => rad_api::Mode::Parallel,
        },
        permissions: local(b.local_permissions),
        effective_permissions: permission(b.permissions),
        folder_id: b.folder.map(|b| short(b.short())),
        position: Some(b.position),
    };
    visible(b.binding.short(), EntityFields::Button(fields), rev)
}
pub(super) fn visible_action(
    action: &Visible<rad_authority::ActionView>,
    rev: &str,
) -> rad_api::ActionView {
    match action {
        Visible::Restricted => rad_api::ActionView::Restricted {},
        Visible::Visible(v) => rad_api::ActionView::Visible {
            id: short(v.binding.short()),
            entity: action_fields(v),
            view_revision: rev.into(),
            sections: vec![],
        },
    }
}
fn action_fields(v: &rad_authority::ActionView) -> EntityFields {
    let type_key = match &v.kind {
        ActionType::Launcher => "launcher".into(),
        ActionType::Wait => "wait".into(),
        ActionType::EnterFolder => "enter_folder".into(),
        ActionType::Return => "return".into(),
        ActionType::Sleep => "sleep".into(),
        ActionType::Brightness(_) => "brightness".into(),
        ActionType::External(key) => format!("{}:{}", key.plugin(), key.name()),
    };
    let parameters = if let ActionType::Brightness(direction) = v.kind {
        Some(rad_api::ActionParameters::Brightness(
            rad_api::BrightnessParameters {
                direction: match direction {
                    rad_core::configuration::BrightnessDirection::Increase => {
                        rad_api::BrightnessDirection::Increase
                    }
                    rad_core::configuration::BrightnessDirection::Decrease => {
                        rad_api::BrightnessDirection::Decrease
                    }
                },
            },
        ))
    } else {
        match (&v.desktop_entry, v.wait_ms) {
            (Some(e), _) => Some(rad_api::ActionParameters::Launcher(
                rad_api::LauncherParameters {
                    desktop_entry: e.id().into(),
                },
            )),
            (_, Some(milliseconds)) => {
                Some(rad_api::ActionParameters::Wait(rad_api::WaitParameters {
                    milliseconds,
                }))
            }
            _ => None,
        }
    };
    EntityFields::Action(rad_api::ActionFields {
        type_key,
        permissions: local(v.local_permissions),
        effective_permissions: permission(v.permissions),
        parent_id: v.parent_binding.map(|b| short(b.short())),
        parameters,
        folder_id: v.destination.map(|b| short(b.short())),
    })
}
pub(super) fn appearance(
    a: &Authority,
    button: &ButtonView,
    v: rad_authority::AppearanceView,
) -> AppearanceView {
    let native_icon = if v.appearance.image.is_some() || !matches!(v.visual, rad_authority::VisualView::Static) {
        None
    } else if button.actions.iter().any(|action| matches!(action, Visible::Visible(a) if a.kind == ActionType::Sleep)) {
        Some(rad_api::NativeIcon::Sleep)
    } else if button.actions.iter().any(|action| matches!(action, Visible::Visible(a) if matches!(a.kind, ActionType::Brightness(_)))) {
        Some(rad_api::NativeIcon::Brightness)
    } else {
        navigation_icon(button)
    };
    let state_icons: std::collections::BTreeSet<String> = match &v.visual {
        rad_authority::VisualView::External(key) => a
            .plugin_manifests()
            .filter(|(manifest, _, _)| manifest.id == key.plugin())
            .flat_map(|(manifest, _, _)| {
                manifest
                    .visuals
                    .iter()
                    .filter(|visual| visual.id == key.name())
                    .flat_map(|visual| visual.states.iter())
                    .filter(|state| state.icon.is_some())
                    .map(|state| state.id.clone())
            })
            .collect(),
        _ => Default::default(),
    };
    let style = v.appearance.text_style;
    let resolved = match native_icon {
        Some(icon @ (rad_api::NativeIcon::Folder | rad_api::NativeIcon::Return)) => style
            .resolve_navigation(
                &v.appearance.text,
                &button.name,
                icon == rad_api::NativeIcon::Return,
            ),
        _ => style.resolve(
            &v.appearance.text,
            v.appearance.image.is_some() || native_icon.is_some(),
            None,
            None,
        ),
    };
    let text_position = text_position(resolved.position);
    let visual_type = match v.visual {
        rad_authority::VisualView::Static => None,
        rad_authority::VisualView::External(key) => {
            Some(format!("{}#{}", key.plugin(), key.name()))
        }
    };
    AppearanceView {
        states: v
            .appearance
            .states
            .into_iter()
            .map(|(id, f)| {
                let has_icon = state_icons.contains(&id);
                (
                    id,
                    rad_api::StateFaceView {
                        text_position: text_position_of_face(&f, has_icon),
                        text_position_automatic: f.text_style.position.is_none(),
                        text_size: f.text_style.size,
                        text_color: text_color(f.text_style.color),
                        text_band: f.text_style.band,
                        text: f.text,
                        image: f.image,
                    },
                )
            })
            .collect(),
        text: v.appearance.text,
        image: v.appearance.image,
        text_position,
        text_position_automatic: style.position.is_none(),
        text_size: style.size,
        text_color: text_color(style.color),
        text_band: style.band,
        visual_type,
        native_icon,
    }
}
pub fn usability(a: &Authority, button: &ButtonView) -> rad_api::Usability {
    match a.usability(button) {
        rad_authority::Usability::Usable => rad_api::Usability::Usable,
        rad_authority::Usability::Partial => rad_api::Usability::Partial,
        rad_authority::Usability::Unusable => rad_api::Usability::Unusable,
    }
}
fn navigation_icon(button: &ButtonView) -> Option<rad_api::NativeIcon> {
    button.actions.iter().find_map(|action| match action {
        Visible::Visible(a) if a.kind == ActionType::EnterFolder => {
            Some(rad_api::NativeIcon::Folder)
        }
        Visible::Visible(a) if a.kind == ActionType::Return => Some(rad_api::NativeIcon::Return),
        _ => None,
    })
}
fn navigation(button: &ButtonView, parent: Option<&str>) -> Option<rad_api::KeyNavigation> {
    button.actions.iter().find_map(|action| match action {
        Visible::Visible(a) if a.kind == ActionType::EnterFolder => {
            Some(rad_api::KeyNavigation::EnterFolder {
                folder_id: short(a.destination?.short()),
            })
        }
        Visible::Visible(a) if a.kind == ActionType::Return => {
            Some(rad_api::KeyNavigation::Return {
                folder_id: parent?.into(),
            })
        }
        _ => None,
    })
}
impl Protocol {
    pub fn board_view(
        &self,
        a: &Authority,
        c: IncomingContext,
        folder_id: Option<&str>,
        resolve: impl Fn(&ButtonView, &Appearance) -> Checked<Option<rad_api::VisualView>>,
    ) -> Checked<BoardView> {
        if c.origin != Origin::Editor {
            return Err("permission_denied");
        }
        let status = a.status(c.origin);
        let id = match folder_id {
            Some(id) => parse_id(id)?,
            None => status.active.ok_or("not_found")?.short(),
        };
        let rev = revision(a, c)?;
        let folder = get(a, c, id, &rev)?;
        let EntityFields::Folder(fields) = &folder.entity else {
            return Err("invalid_request");
        };
        let mut keys = Vec::with_capacity(fields.slots.len());
        for slot in &fields.slots {
            keys.push(match slot {
                None => None,
                Some(Slot::Restricted {}) => return Err("permission_denied"),
                Some(Slot::Visible { id }) => {
                    let (b, source) = read_button(a, c, parse_id(id)?)?;
                    let usability = usability(a, &b);
                    let mut visual = match source.visual {
                        rad_authority::VisualView::Static => None,
                        rad_authority::VisualView::External(_) => resolve(&b, &source.appearance)?,
                    };
                    if let Some(visual) = &mut visual {
                        visual.usability = usability;
                    }
                    let mut appearance = appearance(a, &b, source);
                    if let Some(v) = &visual {
                        if let Some(state) = &v.state {
                            if let Some(face) = appearance.states.get_mut(state) {
                                face.text_position = v.text_position;
                            }
                        } else {
                            appearance.text_position = v.text_position;
                        }
                    }
                    Some(KeyView {
                        entity: button(&b, &rev),
                        appearance,
                        visual,
                        navigation: navigation(&b, fields.parent_id.as_deref()),
                        usability,
                    })
                }
            });
        }
        Ok(BoardView {
            view_revision: rev,
            grid: Grid {
                columns: status.grid.columns().into(),
                rows: status.grid.rows().into(),
            },
            folder,
            keys,
        })
    }
    pub fn inspector_view(
        &self,
        a: &Authority,
        c: IncomingContext,
        id: &str,
    ) -> Checked<InspectorView> {
        if c.origin != Origin::Editor {
            return Err("permission_denied");
        }
        let id = parse_id(id)?;
        let rev = revision(a, c)?;
        let (entity, appearance, actions) = if id.kind() == EntityKind::Button {
            let (b, source) = read_button(a, c, id)?;
            (
                button(&b, &rev),
                Some(appearance(a, &b, source)),
                b.actions
                    .iter()
                    .map(|action| visible_action(action, &rev))
                    .collect(),
            )
        } else {
            (get(a, c, id, &rev)?, None, vec![])
        };
        let plugin = a
            .plugin_configuration(c.origin, id)
            .map(|(key, bytes, visual)| {
                Ok(rad_api::PluginConfiguration {
                    type_key: format!(
                        "{}{}{}",
                        key.plugin(),
                        if visual { '#' } else { ':' },
                        key.name()
                    ),
                    parameters: serde_json::from_slice(bytes)
                        .map_err(|_| "invalid_configuration")?,
                })
            })
            .transpose()?;
        let mut view = InspectorView {
            view_revision: rev,
            entity,
            appearance,
            actions,
            plugin,
        };
        attach_plugin_parameters(a, c, &mut view);
        Ok(view)
    }
}

fn attach_plugin_parameters(a: &Authority, c: IncomingContext, view: &mut InspectorView) {
    const ENVELOPE_BYTES: usize = 1024;
    let mut found = Vec::new();
    for (index, action) in view.actions.iter().enumerate() {
        let rad_api::ActionView::Visible { id, .. } = action else {
            continue;
        };
        if let Some((_, bytes, false)) = parse_id(id)
            .ok()
            .and_then(|id| a.plugin_configuration(c.origin, id))
            && let Ok(parameters) = serde_json::from_slice::<rad_api::PluginParameters>(bytes)
            && let Ok(encoded) = serde_json::to_vec(&parameters)
        {
            found.push((index, encoded.len(), parameters));
        }
    }
    if found.is_empty() {
        return;
    }
    let used = serde_json::to_vec(view).map_or(rad_api::MAX_PAGE_BYTES, |bytes| bytes.len());
    let mut free = rad_api::MAX_PAGE_BYTES.saturating_sub(used + ENVELOPE_BYTES);
    for (index, size, parameters) in found {
        if size <= free
            && let rad_api::ActionView::Visible {
                entity: EntityFields::Action(fields),
                ..
            } = &mut view.actions[index]
        {
            free -= size;
            fields.parameters = Some(rad_api::ActionParameters::Plugin(parameters));
        }
    }
}

fn text_position_of_face(
    face: &rad_core::configuration::StateFace,
    state_icon: bool,
) -> rad_api::TextPosition {
    text_position(
        face.text_style
            .resolve(&face.text, face.image.is_some() || state_icon, None, None)
            .position,
    )
}
fn text_color(c: [u8; 3]) -> String {
    format!("#{:02X}{:02X}{:02X}", c[0], c[1], c[2])
}
fn text_position(p: rad_core::configuration::TextPosition) -> rad_api::TextPosition {
    use rad_core::configuration::TextPosition as P;
    match p {
        P::Top => rad_api::TextPosition::Top,
        P::Middle => rad_api::TextPosition::Middle,
        P::Bottom => rad_api::TextPosition::Bottom,
        P::AboveImage => rad_api::TextPosition::AboveImage,
        P::BelowImage => rad_api::TextPosition::BelowImage,
        P::Hidden => rad_api::TextPosition::Hidden,
    }
}
