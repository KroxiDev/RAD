//! Visible-folder subscriptions and one bounded PNG/JPEG decoder, independent of execution.
use rad_authority::{Authority, Visible};
use rad_core::{
    configuration::{Appearance, Origin},
    identity::ShortId,
};
use rad_media::DisplayImage;
use rad_plugin_contract::{Correlation, VisualContent, VisualState};
use rad_plugin_host::Host;
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    sync::{Arc, mpsc},
    thread,
};

const SOURCE_SETTLES_MS: u64 = 1_000;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum Availability {
    Current,
    Stale,
    #[default]
    Unavailable,
}
impl Availability {
    fn as_str(self) -> &'static str {
        match self {
            Self::Current => "current",
            Self::Stale => "stale",
            Self::Unavailable => "unavailable",
        }
    }
}
#[derive(Default)]
pub(crate) struct VisualView {
    pub state: Option<String>,
    pub availability: Availability,
    pub revision: u64,
    pub text: Option<String>,
    pub color: Option<[u8; 4]>,
    pub image: bool,
    pub invalid_image: bool,
}
pub(crate) struct ResolvedVisual {
    pub view: VisualView,
    pub text: String,
    pub position: rad_core::configuration::TextPosition,
    pub size: u8,
    pub text_color: [u8; 3],
    pub band: bool,
}
pub(crate) struct Visuals {
    icons: BTreeMap<String, SelectionIcons>,
    entries: BTreeMap<ShortId, Entry>,
    next: u64,
    tx: mpsc::SyncSender<Decode>,
    rx: mpsc::Receiver<Decoded>,
    decoding: bool,
    _worker: Option<thread::JoinHandle<()>>,
}
struct SelectionIcons {
    selection: u64,
    definitions: BTreeMap<String, Vec<rad_plugin_contract::VisualStateDefinition>>,
    images: BTreeMap<(String, String), Arc<DisplayImage>>,
}
struct Entry {
    selection: Option<u64>,
    plugin: String,
    source: String,
    bytes: Vec<u8>,
    settings: Option<Vec<u8>>,
    generation: Option<u64>,
    credential_revision: Option<u64>,
    key: Option<Correlation>,
    raw: VisualState,
    settles_at: Option<u64>,
    revision: u64,
    image_revision: u64,
    image_waiting: bool,
    pending: Option<String>,
    image: Option<Arc<DisplayImage>>,
    invalid_image: bool,
}
struct Decode {
    id: ShortId,
    revision: u64,
    hex: String,
}
struct Decoded {
    id: ShortId,
    revision: u64,
    image: Option<Arc<DisplayImage>>,
}
impl Visuals {
    pub fn new(wake: Arc<dyn Fn() + Send + Sync>) -> Self {
        let (tx, jobs) = mpsc::sync_channel::<Decode>(1);
        let (results, rx) = mpsc::sync_channel(1);
        let worker = thread::Builder::new()
            .name("rad-plugin-images".into())
            .spawn(move || {
                while let Ok(job) = jobs.recv() {
                    let image = decode(&job.hex).map(|image| Arc::new(DisplayImage::from(image)));
                    if results
                        .send(Decoded {
                            id: job.id,
                            revision: job.revision,
                            image,
                        })
                        .is_err()
                    {
                        break;
                    }
                    wake();
                }
            })
            .ok();
        Self {
            icons: BTreeMap::new(),
            entries: BTreeMap::new(),
            next: 0,
            tx,
            rx,
            decoding: false,
            _worker: worker,
        }
    }
    pub fn next_deadline(&self) -> Option<u64> {
        self.entries.values().filter_map(|e| e.settles_at).min()
    }
    pub fn poll(&mut self, actor: &mut Authority, host: &mut Host) -> bool {
        self.icons
            .retain(|id, _| actor.plugin_manifests().any(|(m, _, _)| &m.id == id));
        for (manifest, selection, _) in actor.plugin_manifests() {
            if self
                .icons
                .get(&manifest.id)
                .is_some_and(|c| c.selection == selection)
            {
                continue;
            }
            let mut images = BTreeMap::new();
            for visual in &manifest.visuals {
                for state in &visual.states {
                    if let Some(image) = state.icon.as_deref().and_then(decode) {
                        images.insert(
                            (visual.id.clone(), state.id.clone()),
                            Arc::new(DisplayImage::compact(image)),
                        );
                    }
                }
            }
            self.icons.insert(
                manifest.id.clone(),
                SelectionIcons {
                    selection,
                    images,
                    definitions: manifest
                        .visuals
                        .iter()
                        .filter(|v| !v.states.is_empty())
                        .map(|v| (v.id.clone(), v.states.clone()))
                        .collect(),
                },
            );
        }
        let mut desired = BTreeMap::new();
        if let Some(folder) = actor
            .status(Origin::Editor)
            .active
            .and_then(|b| actor.folder(Origin::Editor, b.short()))
        {
            for item in folder.slots.into_iter().flatten() {
                if let Visible::Visible(b) = item
                    && let Some((key, bytes, true)) =
                        actor.plugin_configuration(Origin::Editor, b.short())
                {
                    let generation = host
                        .bindings()
                        .find(|(m, _, s)| {
                            m.id == key.plugin() && *s == rad_plugin_host::State::Ready
                        })
                        .map(|(_, g, _)| g);
                    let credential_revision = actor
                        .plugin_manifests()
                        .find(|(m, _, _)| m.id == key.plugin())
                        .and_then(|(_, s, _)| actor.current_plugin_credentials(key.plugin(), s))
                        .map(|s| s.revision());
                    desired.insert(
                        b.short(),
                        (
                            key.plugin().to_owned(),
                            key.name().to_owned(),
                            bytes.to_vec(),
                            generation,
                            credential_revision,
                            actor
                                .plugin_settings(Origin::Editor, key.plugin())
                                .map(<[u8]>::to_vec),
                        ),
                    );
                }
            }
        }
        let mut changed = false;
        let now = actor.input_clock_ms();
        self.entries.retain(|id, e| {
            let keep = desired.get(id).is_some_and(|(p, s, b, g, r, settings)| {
                self.icons.get(p).map(|c| c.selection) == e.selection
                    && p == &e.plugin
                    && s == &e.source
                    && b == &e.bytes
                    && g == &e.generation
                    && r == &e.credential_revision
                    && settings == &e.settings
            });
            if !keep {
                if let Some(key) = e.key {
                    let _ = host.unsubscribe(&e.plugin, key);
                }
                changed = true;
            }
            keep
        });
        for (id, (plugin, source, bytes, generation, credential_revision, settings)) in desired {
            if self.entries.contains_key(&id) {
                continue;
            }
            self.next = self.next.saturating_add(1);
            self.entries.insert(
                id,
                Entry {
                    selection: self.icons.get(&plugin).map(|c| c.selection),
                    plugin,
                    source,
                    bytes,
                    settings,
                    generation,
                    credential_revision,
                    key: None,
                    raw: VisualState::Unavailable,
                    settles_at: Some(now.saturating_add(SOURCE_SETTLES_MS)),
                    revision: self.next,
                    image_revision: 0,
                    image_waiting: false,
                    pending: None,
                    image: None,
                    invalid_image: false,
                },
            );
            changed = true;
        }
        for (id, e) in &mut self.entries {
            if e.key.is_none() && e.generation.is_some() {
                e.key = subscribe(
                    host,
                    &e.plugin,
                    &e.source,
                    &e.bytes,
                    e.credential_revision,
                    e.settings.as_deref(),
                );
                if e.key.is_some() && e.settles_at.is_some() {
                    e.settles_at = Some(now.saturating_add(SOURCE_SETTLES_MS));
                }
            }
            let raw = e
                .key
                .and_then(|key| host.visual(&e.plugin, key))
                .cloned()
                .unwrap_or(VisualState::Unavailable);
            if raw != e.raw {
                let Some(revision) = self.next.checked_add(1) else {
                    continue;
                };
                self.next = revision;
                e.revision = revision;
                let hex = content(&raw).and_then(image_hex).cloned();
                let old = content(&e.raw).and_then(image_hex);
                if e.image_revision == 0 || hex.as_ref() != old {
                    e.image_revision = revision;
                }
                if hex.as_ref() != old {
                    e.image_waiting = hex.is_some();
                    e.pending = hex;
                    e.invalid_image = false;
                    if e.pending.is_none() {
                        e.image = None;
                    }
                }
                e.raw = raw;
                changed = true;
            }
            let unavailable = e.raw == VisualState::Unavailable;
            if !unavailable || e.settles_at.is_some_and(|at| at <= now) {
                e.settles_at = None;
            }
            if e.settles_at.is_none()
                && actor.settle_source(*id, unavailable)
                && let Some(revision) = self.next.checked_add(1)
            {
                self.next = revision;
                e.revision = revision;
                changed = true;
            }
        }
        if let Ok(done) = self.rx.try_recv() {
            self.decoding = false;
            changed |= self.complete_decode(done);
        }
        if !self.decoding
            && let Some((id, e)) = self.entries.iter_mut().find(|(_, e)| e.pending.is_some())
        {
            let job = Decode {
                id: *id,
                revision: e.image_revision,
                hex: e.pending.take().unwrap(),
            };
            match self.tx.try_send(job) {
                Ok(()) => self.decoding = true,
                Err(mpsc::TrySendError::Full(job)) => e.pending = Some(job.hex),
                Err(mpsc::TrySendError::Disconnected(_)) => {
                    e.invalid_image = true;
                    changed = true;
                }
            }
        }
        changed
    }
    fn complete_decode(&mut self, done: Decoded) -> bool {
        if let Some(e) = self
            .entries
            .get_mut(&done.id)
            .filter(|e| e.image_revision == done.revision)
            && let Some(revision) = self.next.checked_add(1)
        {
            self.next = revision;
            e.revision = revision;
            e.image_waiting = false;
            e.invalid_image = done.image.is_none();
            e.image = done.image;
            return true;
        }
        false
    }
    pub fn resolved(&self, actor: &Authority, id: ShortId) -> ResolvedVisual {
        let appearance = actor.appearance(Origin::Editor, id);
        let entity = actor.get(Origin::Editor, id);
        let fallback = match &entity {
            Some(rad_authority::EntityView::Button(button)) => Some(button.name.as_str()),
            _ => None,
        };
        let appearance = appearance.map(|a| a.appearance).unwrap_or_default();
        self.view(id).resolve(&appearance, fallback)
    }

    /// JSON exists only at the IPC boundary; deck consumes the same typed resolution.
    pub fn ipc_view(&self, actor: &Authority, id: ShortId) -> Value {
        let mut view = self.resolved(actor, id).into_ipc();
        if let Some(rad_authority::EntityView::Button(button)) = actor.get(Origin::Editor, id) {
            let usability = rad_protocol::usability(actor, &button);
            if !usability.is_usable() {
                view["usability"] = json!(usability);
            }
        }
        view
    }
    pub fn view(&self, id: ShortId) -> VisualView {
        let Some(e) = self.entries.get(&id) else {
            return VisualView::default();
        };
        let c = content(&e.raw);
        let availability = if e.invalid_image {
            Availability::Unavailable
        } else {
            match e.raw {
                VisualState::Unavailable => Availability::Unavailable,
                VisualState::Stale { .. } => Availability::Stale,
                VisualState::Current { .. }
                    if c.and_then(image_hex).is_some()
                        && (e.image_waiting || e.image.is_none()) =>
                {
                    Availability::Stale
                }
                VisualState::Current { .. } => Availability::Current,
            }
        };
        VisualView {
            state: self.selected_state(id).map(|s| s.id.clone()),
            availability,
            revision: e.revision,
            text: c.and_then(|c| c.text.clone()),
            color: c.and_then(|c| c.color),
            image: self.image(id).is_some(),
            invalid_image: e.invalid_image,
        }
    }
    fn selected_state(&self, id: ShortId) -> Option<&rad_plugin_contract::VisualStateDefinition> {
        let entry = self.entries.get(&id)?;
        let states = self
            .icons
            .get(&entry.plugin)?
            .definitions
            .get(&entry.source)?;
        let observed = content(&entry.raw)
            .filter(|_| !entry.invalid_image)
            .and_then(|c| c.state.as_deref());
        observed
            .and_then(|id| states.iter().find(|s| s.id == id))
            .or_else(|| states.get(1))
    }
    pub fn image(&self, id: ShortId) -> Option<Arc<DisplayImage>> {
        let entry = self.entries.get(&id)?;
        self.selected_state(id)
            .and_then(|state| {
                self.icons
                    .get(&entry.plugin)?
                    .images
                    .get(&(entry.source.clone(), state.id.clone()))
                    .cloned()
            })
            .or_else(|| entry.image.clone())
    }
    pub fn read(&self, id: ShortId, revision: u64, offset: usize) -> Result<Value, &'static str> {
        let _entry = self
            .entries
            .get(&id)
            .filter(|e| e.revision == revision)
            .ok_or("cursor_expired")?;
        let image = self.image(id).ok_or("executor_unavailable")?;
        let bytes = image.png_bytes();
        if offset > bytes.len() {
            return Err("invalid_request");
        }
        let end = (offset + 4096).min(bytes.len());
        Ok(
            json!({"hex":bytes[offset..end].iter().map(|b|format!("{b:02x}")).collect::<String>(),"next_offset":(end<bytes.len()).then(||end.to_string())}),
        )
    }
}
impl VisualView {
    pub fn resolve(mut self, appearance: &Appearance, fallback: Option<&str>) -> ResolvedVisual {
        let default_face = rad_core::configuration::StateFace::default();
        let resolved = if let Some(state) = self.state.as_ref() {
            let face = appearance.states.get(state).unwrap_or(&default_face);
            if face.image.is_some() {
                self.color = None;
            }
            face.text_style
                .resolve(&face.text, face.image.is_some() || self.image, None, None)
        } else {
            appearance.text_style.resolve(
                &appearance.text,
                appearance.image.is_some() || self.image,
                self.text.as_deref(),
                fallback,
            )
        };
        ResolvedVisual {
            text: resolved.text.to_owned(),
            position: resolved.position,
            size: resolved.size,
            text_color: resolved.color,
            band: resolved.band,
            view: self,
        }
    }
}
impl ResolvedVisual {
    pub fn into_ipc(self) -> Value {
        let v = self.view;
        json!({"state":v.state,"availability":v.availability.as_str(),"revision":v.revision.to_string(),"text":self.text,"source_text":v.text,"text_position":position_name(self.position),"text_size":self.size,"text_color":format!("#{:02X}{:02X}{:02X}",self.text_color[0],self.text_color[1],self.text_color[2]),"text_band":self.band,"color":v.color,"image":v.image})
    }
}
fn position_name(position: rad_core::configuration::TextPosition) -> &'static str {
    use rad_core::configuration::TextPosition;
    match position {
        TextPosition::Top => "top",
        TextPosition::Middle => "middle",
        TextPosition::Bottom => "bottom",
        TextPosition::AboveImage => "above_image",
        TextPosition::BelowImage => "below_image",
        TextPosition::Hidden => "hidden",
    }
}
fn subscribe(
    host: &mut Host,
    plugin: &str,
    source: &str,
    bytes: &[u8],
    revision: Option<u64>,
    settings: Option<&[u8]>,
) -> Option<Correlation> {
    if let Some(revision) = revision {
        let generation = host.bindings().find(|(m, _, _)| m.id == plugin)?.1;
        if host.credentials_state(plugin, generation, revision)
            != Some(rad_plugin_host::CredentialState::Applied)
        {
            return None;
        }
    }
    let definition = host
        .bindings()
        .find(|(m, _, s)| m.id == plugin && *s == rad_plugin_host::State::Ready)?
        .0
        .visuals
        .iter()
        .find(|d| d.id == source)?;
    rad_plugin_contract::Document::new(bytes)
        .ok()?
        .parameters(definition)
        .ok()?;
    let params = serde_json::from_slice(bytes).ok()?;
    let settings = settings.map(serde_json::from_slice).transpose().ok()?;
    host.subscribe_with_settings(plugin, source, params, 1000, revision, settings)
        .ok()
}
fn content(state: &VisualState) -> Option<&VisualContent> {
    match state {
        VisualState::Current { content } | VisualState::Stale { content } => Some(content),
        VisualState::Unavailable => None,
    }
}
fn image_hex(content: &VisualContent) -> Option<&String> {
    content.png_hex.as_ref().or(content.jpeg_hex.as_ref())
}
fn decode(hex: &str) -> Option<rad_media::NormalizedImage> {
    if hex.len() > 16384 || !hex.len().is_multiple_of(2) {
        return None;
    }
    let bytes = (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(hex.get(i..i + 2)?, 16).ok())
        .collect::<Option<Vec<_>>>()?;
    if !bytes.starts_with(b"\x89PNG\r\n\x1a\n") && !bytes.starts_with(&[0xff, 0xd8, 0xff]) {
        return None;
    }
    let image = rad_media::normalize(&bytes).ok()?;
    (image.png_bytes().len() <= 256 * 1024).then_some(image)
}

#[cfg(test)]
mod two_state_tests {
    use super::*;
    use rad_core::{configuration::*, identity::*};
    #[test]
    fn unavailable_binary_visual_uses_second_face_without_name_fallback() {
        let c = Configuration::prepare_new(&IdentityRegistry::new(77).unwrap()).unwrap();
        let c = c
            .configuration()
            .prepare_edit(
                c.registry(),
                Origin::Editor,
                Edit::CreateButton {
                    folder: c.configuration().data().principal,
                    position: 0,
                    name: "Must not appear".into(),
                },
            )
            .unwrap();
        let b = c.configuration().data().buttons[0].binding;
        let c = c
            .configuration()
            .prepare_edit(
                c.registry(),
                Origin::Editor,
                Edit::SetVisual {
                    button: b.identity(),
                    visual: VisualSource::External {
                        type_key: ExternalType::new("fixture".into(), "mute".into()).unwrap(),
                        configuration: br#"{"schema_version":1,"values":{}}"#.to_vec(),
                    },
                },
            )
            .unwrap();
        let c = c
            .configuration()
            .prepare_edit(
                c.registry(),
                Origin::Editor,
                Edit::SetAppearance {
                    button: b.identity(),
                    appearance: Appearance {
                        states: [(
                            "muted".into(),
                            StateFace {
                                text_style: TextStyle {
                                    position: Some(TextPosition::Top),
                                    size: 24,
                                    color: [0, 255, 0],
                                    band: false,
                                },
                                text: "Quiet".into(),
                                image: Some("0".repeat(64)),
                            },
                        )]
                        .into(),
                        ..Default::default()
                    },
                },
            )
            .unwrap();
        let mut actor = Authority::new(c, 1, std::num::NonZeroU128::new(1).unwrap());
        let manifest=serde_json::from_value(json!({"contract":1,"capabilities":["visual_freshness","visual_states"],"id":"fixture","version":{"major":1,"minor":0,"patch":0},"host_min":1,"host_max":1,"targets":["x86_64-unknown-linux-gnu"],"actions":[],"visuals":[{"id":"mute","label":"Mute","schema":{"version":1,"fields":[]},"credential_slots":[],"states":[{"id":"muted","label":"Muted"},{"id":"unmuted","label":"Unmuted"}]}]})).unwrap();
        actor
            .register_plugin(manifest, "x86_64-unknown-linux-gnu")
            .unwrap();
        let mut visuals = Visuals::new(Arc::new(|| {}));
        visuals.poll(&mut actor, &mut Host::default());
        let view = visuals.ipc_view(&actor, b.short());
        assert_eq!(view["state"], "unmuted");
        assert_eq!(view["text"], "");
        assert_eq!(view["availability"], "unavailable");
        let content = rad_plugin_contract::VisualContent {
            state: Some("muted".into()),
            text: Some("Ignored plugin label".into()),
            color: Some([255, 0, 0, 255]),
            ..Default::default()
        };
        visuals.entries.get_mut(&b.short()).unwrap().raw = VisualState::Current {
            content: content.clone(),
        };
        let resolved = visuals.resolved(&actor, b.short());
        assert_eq!(resolved.view.state.as_deref(), Some("muted"));
        assert_eq!(resolved.text, "Quiet");
        assert_eq!(
            resolved.view.color, None,
            "custom state image suppresses plugin background"
        );
        assert_eq!(resolved.position, TextPosition::Top);
        let view = visuals.ipc_view(&actor, b.short());
        assert_eq!(view["text_size"], 24);
        assert_eq!(view["text_color"], "#00FF00");
        assert_eq!(view["text_band"], false);
        visuals.entries.get_mut(&b.short()).unwrap().invalid_image = true;
        assert_eq!(
            visuals.view(b.short()).availability,
            Availability::Unavailable
        );
        assert_eq!(visuals.view(b.short()).state.as_deref(), Some("unmuted"));
        visuals.entries.get_mut(&b.short()).unwrap().invalid_image = false;

        visuals.entries.get_mut(&b.short()).unwrap().raw = VisualState::Stale { content };
        assert_eq!(visuals.view(b.short()).availability, Availability::Stale);
        assert_eq!(visuals.view(b.short()).state.as_deref(), Some("muted"));
        visuals.entries.get_mut(&b.short()).unwrap().raw = VisualState::Unavailable;
        assert_eq!(visuals.view(b.short()).state.as_deref(), Some("unmuted"));
    }
}

#[cfg(test)]
mod text_style_tests {
    use super::*;
    use rad_core::{configuration::*, identity::*};
    fn fixture(appearance: Appearance) -> (Authority, Visuals, ShortId) {
        fixture_with_states(appearance, json!([]))
    }
    fn fixture_with_states(appearance: Appearance, states: Value) -> (Authority, Visuals, ShortId) {
        let c = Configuration::prepare_new(&IdentityRegistry::new(77).unwrap()).unwrap();
        let c = c
            .configuration()
            .prepare_edit(
                c.registry(),
                Origin::Editor,
                Edit::CreateButton {
                    folder: c.configuration().data().principal,
                    position: 0,
                    name: "Must not appear".into(),
                },
            )
            .unwrap();
        let b = c.configuration().data().buttons[0].binding;
        let c = c
            .configuration()
            .prepare_edit(
                c.registry(),
                Origin::Editor,
                Edit::SetVisual {
                    button: b.identity(),
                    visual: VisualSource::External {
                        type_key: ExternalType::new("fixture".into(), "mute".into()).unwrap(),
                        configuration: br#"{"schema_version":1,"values":{}}"#.to_vec(),
                    },
                },
            )
            .unwrap();
        let c = c
            .configuration()
            .prepare_edit(
                c.registry(),
                Origin::Editor,
                Edit::SetAppearance {
                    button: b.identity(),
                    appearance,
                },
            )
            .unwrap();
        let mut actor = Authority::new(c, 1, std::num::NonZeroU128::new(1).unwrap());
        let manifest=serde_json::from_value(json!({"contract":1,"capabilities":["visual_freshness","visual_states"],"id":"fixture","version":{"major":1,"minor":0,"patch":0},"host_min":1,"host_max":1,"targets":["x86_64-unknown-linux-gnu"],"actions":[],"visuals":[{"id":"mute","label":"Mute","schema":{"version":1,"fields":[]},"credential_slots":[],"states":states}]})).unwrap();
        actor
            .register_plugin(manifest, "x86_64-unknown-linux-gnu")
            .unwrap();
        let mut visuals = Visuals::new(Arc::new(|| {}));
        visuals.poll(&mut actor, &mut Host::default());
        (actor, visuals, b.short())
    }
    #[test]
    fn plugin_picture_without_text_hides_name() {
        let (actor, mut visuals, id) = fixture(Appearance::default());
        let png = include_bytes!("../../../plugins/audio/icons/microphone-muted.png");
        visuals.entries.get_mut(&id).unwrap().image = Some(Arc::new(DisplayImage::from(
            rad_media::normalize(png).unwrap(),
        )));
        let resolved = visuals.resolved(&actor, id);
        assert_eq!(resolved.text, "");
        assert_eq!(resolved.position, TextPosition::Hidden);
    }
    #[test]
    fn state_icon_keeps_its_pixels_in_fewer_bytes() {
        let png = include_bytes!("../../../plugins/audio/icons/microphone-muted.png");
        let icon: String = png.iter().map(|byte| format!("{byte:02x}")).collect();
        let (_, visuals, id) = fixture_with_states(
            Appearance::default(),
            json!([
                {"id": "muted", "label": "Muted", "icon": icon},
                {"id": "unmuted", "label": "Unmuted", "icon": icon}
            ]),
        );
        let original = rad_media::normalize(png).unwrap();
        let shown = visuals.image(id).unwrap();
        assert_eq!(rad_media::normalize(shown.png_bytes()).unwrap(), original);
        assert!(shown.png_bytes().len() < original.png_bytes().len());
    }
    #[test]
    fn hidden_suppresses_plugin_text() {
        let (actor, mut visuals, id) = fixture(Appearance {
            text_style: TextStyle {
                position: Some(TextPosition::Hidden),
                ..Default::default()
            },
            ..Default::default()
        });
        visuals.entries.get_mut(&id).unwrap().raw = VisualState::Current {
            content: VisualContent {
                text: Some("Playing".into()),
                ..Default::default()
            },
        };
        assert_eq!(visuals.resolved(&actor, id).text, "");
        assert_eq!(visuals.ipc_view(&actor, id)["source_text"], "Playing");
    }
    #[test]
    fn own_picture_and_written_text_resolve_below_with_base_style() {
        let (actor, visuals, id) = fixture(Appearance {
            image: Some("0".repeat(64)),
            text: "Written".into(),
            text_style: TextStyle {
                size: 8,
                color: [12, 34, 56],
                band: false,
                ..Default::default()
            },
            ..Default::default()
        });
        let resolved = visuals.resolved(&actor, id);
        assert_eq!(resolved.text, "Written");
        assert_eq!(resolved.position, TextPosition::Bottom);
        assert_eq!(resolved.size, 8);
        assert_eq!(resolved.text_color, [12, 34, 56]);
        assert!(!resolved.band);
    }
}
