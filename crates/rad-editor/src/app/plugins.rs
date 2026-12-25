use super::{
    App, Job, PendingIndicator,
    deck::{Cover, GridFace, text_or_name},
    look::{Icon, Look, icon_button, paint_icon, single_line},
    pictures::Picture,
    settings::layout,
    string, tr,
};
use crate::plugins::{
    CatalogEntry, FormDraft, FormTarget, IndicatorSlot, LoadedForm, SourceChange, Visual,
};
use eframe::egui;
use serde_json::Value;
#[cfg(test)]
use serde_json::json;
use std::collections::BTreeMap;
#[derive(Default)]
pub(super) struct PluginUi {
    pub state_icons: BTreeMap<String, (String, egui::TextureHandle)>,
    pub catalog: Vec<CatalogEntry>,
    pub status: Value,
    pub dependencies: crate::dependencies::Dependencies,
    dependency_page: usize,
    pub dependency_credentials: Option<String>,
    pub dependency_status_due: bool,
    adding: bool,
    pub catalog_loaded: bool,
    pub visual_due: bool,
    pub details: crate::action_details::ActionDetails,
    pub form: Option<(FormTarget, LoadedForm)>,
    initial_fields: Option<Vec<Option<String>>>,
    pub visuals: BTreeMap<String, Face>,
    pub admin_pending: bool,
    pub form_pending: bool,
    pub form_loading: bool,
    form_load_current: bool,
    pub settings_reload: Option<String>,
    pub resources: BTreeMap<
        String,
        (
            rad_plugin_contract::Version,
            Vec<rad_plugin_contract::Resource>,
        ),
    >,
    pub manifest_pending: Option<String>,
    pub manifest_invalidated: bool,
    manifest_request: Option<String>,
    pub tickets: u64,
    source: String,
    trusted: bool,
    source_edited: bool,
    selected: String,
    password_request: Option<(String, Vec<String>)>,
    update_request: bool,
    retry_request: Option<String>,
    operation_request: Option<&'static str>,
    official_install: Option<&'static str>,
    confirmed: bool,
    pub settings_asked: Option<String>,
    confirmation: Option<Confirmation>,
    /// The last operation sent to the administration, to repeat it once confirmed.
    submitted: Option<&'static str>,
    schedule: crate::schedule::Schedule,
}
#[derive(Debug, Clone, PartialEq, Eq)]
struct Confirmation {
    operation: &'static str,
    plugin: String,
    source: String,
    change: SourceChange,
}
impl PluginUi {
    pub fn clear_form(&mut self) {
        self.form = None;
        self.initial_fields = None;
        self.form_load_current = false;
    }
    pub(super) fn new_indicator_slot(&self) -> Option<&IndicatorSlot> {
        match self.form.as_ref()? {
            (FormTarget::NewIndicator(slot), _) => Some(slot),
            _ => None,
        }
    }
    pub(super) fn form_edited(&self) -> bool {
        self.form.as_ref().is_some_and(|(_, loaded)| {
            loaded.form.as_ref().is_some_and(|form| {
                form.dirty && self.initial_fields.as_ref() != Some(&form.fields)
            })
        })
    }
    pub fn accept_form(&mut self, target: FormTarget, mut loaded: LoadedForm) {
        self.form_loading = false;
        if std::mem::take(&mut self.form_load_current) {
            self.initial_fields = None;
            if let Some(form) = loaded.form.as_mut() {
                if matches!(
                    target,
                    FormTarget::Settings(_) | FormTarget::NewIndicator(_)
                ) && loaded.original.is_empty()
                {
                    self.initial_fields = Some(form.fields.clone());
                }
                form.set_texts(&loaded.type_key, self.texts(&loaded.type_key));
            }
            self.form = Some((target, loaded));
        }
    }
    pub(super) fn learn_form_names(&mut self) {
        if let Some((_, loaded)) = &self.form
            && let Some(form) = &loaded.form
        {
            self.details.learn(&loaded.type_key, form);
        }
    }
    pub(super) fn action_detail(
        &self,
        type_key: &str,
        parameters: &Value,
        language: crate::preferences::Language,
    ) -> String {
        self.details
            .describe(type_key, &self.texts(type_key), parameters, language)
    }
    pub(super) fn pump_details(
        &mut self,
        worker: &mut crate::worker::Worker<crate::native::OptionsJob, crate::native::OptionsEvent>,
        actions: Option<&[Value]>,
        connected: bool,
    ) {
        if let Some(event) = worker.poll().ready() {
            self.details.accept(event.result);
        }
        if !connected {
            return;
        }
        if self.details.due()
            && let Some(actions) = actions
        {
            let questions = actions
                .iter()
                .filter_map(|action| {
                    let type_key = action["fields"]["type"].as_str()?;
                    self.running(crate::plugins::plugin_id(type_key)?).then(|| {
                        crate::action_details::questions(
                            type_key,
                            &self.texts(type_key),
                            &action["fields"]["parameters"],
                        )
                    })
                })
                .flatten()
                .collect::<Vec<_>>();
            self.details.show(questions);
        }
        if self.form.is_some() || self.form_loading || self.form_pending || worker.busy() {
            return;
        }
        if let Some(request) = self.details.next() {
            let _ = worker.submit(crate::native::OptionsJob { ticket: 0, request });
        }
    }
    fn running(&self, plugin: &str) -> bool {
        self.status["items"].as_array().is_some_and(|items| {
            items
                .iter()
                .any(|item| item["id"] == plugin && item["host"] == "ready")
        })
    }
    pub fn texts(&self, type_key: &str) -> crate::plugins::PluginTexts {
        let plugin = crate::plugins::plugin_id(type_key).unwrap_or(type_key);
        self.catalog
            .iter()
            .find(|entry| crate::plugins::plugin_id(&entry.type_key) == Some(plugin))
            .map(|entry| entry.texts.clone())
            .unwrap_or_default()
    }
    pub fn abandon_pending(&mut self) {
        if self.form_pending
            && let Some((FormTarget::Settings(id), _)) = self.form.as_ref()
        {
            self.settings_reload = Some(id.clone());
            self.form = None;
        }
        self.form_pending = false;
        self.form_loading = false;
        self.form_load_current = false;
        self.admin_pending = false;
        self.manifest_pending = None;
        self.manifest_invalidated = false;
        self.dependencies.reset();
        self.dependency_status_due = true;
        for face in self.visuals.values_mut() {
            face.state = "stale".into();
        }
    }
    pub fn reconnect(&mut self) {
        self.dependencies.reset();
        self.dependency_status_due = true;
        self.status = Value::Null;
        self.catalog_loaded = false;
        self.trusted = false;
        self.confirmation = None;
        self.source.clear();
        self.selected = match &self.form {
            Some((FormTarget::Settings(id), _)) => id.clone(),
            _ => String::new(),
        };
        self.adding = false;
        self.source_edited = true;
        self.dependency_credentials = None;
        self.resources.clear();
        self.manifest_pending = None;
        self.manifest_invalidated = false;
    }
    pub fn accept_manifest(
        &mut self,
        view: rad_api::PluginManifestView,
    ) -> Result<(), crate::session::Error> {
        self.manifest_pending = None;
        if std::mem::take(&mut self.manifest_invalidated) {
            return Ok(());
        }
        let manifest: rad_plugin_contract::Manifest = serde_json::from_value(
            serde_json::to_value(view.document).map_err(|_| crate::session::Error::protocol())?,
        )
        .map_err(|_| crate::session::Error::protocol())?;
        if manifest.id != view.plugin_id
            || manifest.resources.len() > 5
            || manifest
                .resources
                .iter()
                .enumerate()
                .any(|(index, resource)| manifest.resources[..index].contains(resource))
        {
            return Err(crate::session::Error::protocol());
        }
        let current = self.status["items"].as_array().is_some_and(|items| {
            items.iter().any(|item| {
                item["id"] == manifest.id
                    && item["selected"] == serde_json::to_value(manifest.version).expect("version")
            })
        });
        if current {
            self.resources
                .insert(manifest.id, (manifest.version, manifest.resources));
        }
        Ok(())
    }
    pub fn restore_result(&mut self, status: rad_client::response::Status) -> bool {
        if status != rad_client::response::Status::Applied {
            return false;
        }
        self.reconnect();
        true
    }
    pub fn has_work(&self) -> bool {
        self.settings_reload.is_some()
            || self.dependency_status_due
            || self.dependencies.request().is_some()
            || !self.catalog_loaded
            || self.visual_due
    }

    fn can_administer(&self, connected: bool) -> bool {
        connected
            && !self.admin_pending
            && self.status["locked"] != true
            && matches!(self.status["state"].as_str(), Some("idle" | "failed"))
    }
    pub(super) fn page_id(&self) -> Option<egui::Id> {
        (self.adding || !self.selected.is_empty()).then(|| egui::Id::new(&self.selected))
    }
    fn add(&mut self) {
        self.adding = true;
        self.confirmation = None;
        self.selected.clear();
        self.source.clear();
        self.source_edited = true;
        self.trusted = false;
    }
    fn select(&mut self, id: &str) {
        self.adding = false;
        self.confirmation = None;
        self.selected = id.into();
        self.source_edited = false;
        self.source = self
            .selected_item()
            .and_then(|v| v["source"].as_str())
            .unwrap_or("")
            .into();
        self.trusted = false;
    }
    fn selected_item(&self) -> Option<&Value> {
        self.status["items"]
            .as_array()?
            .iter()
            .find(|v| v["id"] == self.selected)
    }
    pub(super) fn version_for_log(&self) -> Option<&Value> {
        self.selected_item()
            .filter(|item| item["diagnostic"] != "incompatible_plugin")
            .map(|item| &item["selected"])
    }
    fn next_admin_request(&mut self, operation: &'static str) -> Option<crate::Request> {
        if matches!(operation, "update" | "reinstall")
            && let Some(change) = SourceChange::between(
                self.selected_item()
                    .and_then(|item| item["source"].as_str()),
                &self.source,
            )
        {
            self.confirmation = Some(Confirmation {
                operation,
                plugin: self.selected.clone(),
                source: self.source.clone(),
                change,
            });
            return None;
        }
        Some(self.admin_request(operation, None))
    }
    fn pending_confirmation(&self) -> Option<&Confirmation> {
        self.confirmation
            .as_ref()
            .filter(|c| c.plugin == self.selected && c.source == self.source)
    }
    fn confirm(&mut self) -> Option<crate::Request> {
        let confirmation = self.pending_confirmation()?.clone();
        self.confirmation = None;
        Some(self.admin_request(confirmation.operation, Some(&confirmation.change)))
    }
    pub(super) fn source_refused(&mut self, change: SourceChange) {
        if let Some(operation) = self.submitted {
            self.confirmation = Some(Confirmation {
                operation,
                plugin: self.selected.clone(),
                source: self.source.clone(),
                change,
            });
        }
    }
    fn admin_request(&self, operation: &str, confirmed: Option<&SourceChange>) -> crate::Request {
        let remote = matches!(operation, "install" | "update" | "reinstall");
        let operation_code = match operation {
            "install" => rad_api::PluginOperation::Install,
            "update" => rad_api::PluginOperation::Update,
            "reinstall" => rad_api::PluginOperation::Reinstall,
            "rollback" => rad_api::PluginOperation::Rollback,
            _ => rad_api::PluginOperation::Uninstall,
        };
        crate::plugins::admin_request(
            operation_code,
            (operation != "install").then(|| self.selected.clone()),
            remote.then(|| self.source.trim().to_owned()),
            !remote
                || self.trusted
                || (operation == "update" && self.trusted_update())
                || confirmed.is_some(),
            confirmed,
        )
    }
    fn trusted_update(&self) -> bool {
        self.trusted
            || (!self.source_edited
                && self.selected_item().is_some_and(|v| {
                    v["source_trusted"] == true && v["source"].as_str() == Some(self.source.trim())
                }))
    }
}
pub(super) struct Face {
    pub visual_state: Option<String>,
    pub revision: String,
    pub state: String,
    pub text: Option<String>,
    pub style: rad_api::TextStyle,
    pub source_text: Option<String>,
    pub color: Option<[u8; 4]>,
    pub texture: Option<Picture>,
    pub usability: rad_api::Usability,
    pub broken_image: bool,
}
impl Face {
    pub fn fill(&self) -> Option<egui::Color32> {
        let [r, g, b, a] = self.color?.map(u16::from);
        let [r, g, b] = [r, g, b].map(|channel| (channel * a / 255) as u8);
        Some(egui::Color32::from_rgb(r, g, b))
    }
}
fn label(code: &str, es: impl Into<crate::preferences::Language> + Copy) -> &str {
    match code {
        "starting" => tr(es, "Starting"),
        "idle" => tr(es, "Idle"),
        "preparing" => tr(es, "Preparing"),
        "committing" => tr(es, "Saving selection"),
        "activating" => tr(es, "Activating"),
        "failed" => tr(es, "Failed"),
        "uncertain" => tr(es, "Outcome uncertain"),
        "ready" => tr(es, "Ready"),
        "residual" => tr(es, "Residual resources"),
        "absent" => tr(es, "Not running"),
        "plugin_in_use" => tr(es, "Plugin in use — retry manually later"),
        "plugin_residual" => tr(es, "Waiting for real termination"),
        "current" => tr(es, "Current"),
        "stale" => tr(es, "Stale"),
        "unavailable" => tr(es, "Unavailable"),
        _ => crate::status::describe_error(code, es),
    }
}
fn resource_details(
    ui: &mut egui::Ui,
    resources: &[rad_plugin_contract::Resource],
    language: impl Into<crate::preferences::Language> + Copy,
) {
    use rad_plugin_contract::Resource;
    ui.label(tr(language, "Declared resources"));
    if resources.is_empty() {
        ui.label(tr(language, "No resources declared"));
    }
    for resource in resources {
        ui.label(tr(
            language,
            match resource {
                Resource::Internet => "Internet",
                Resource::SystemPrograms => "System programs",
                Resource::ExternalFiles => "Files outside the plugin folder",
                Resource::Devices => "Devices",
                Resource::DesktopServices => "Desktop services",
            },
        ));
    }
    ui.label(tr(
        language,
        "Declared by the author; informational, not enforced permissions",
    ));
}
fn version(v: &Value) -> String {
    if v.is_null() {
        return "—".into();
    }
    format!("{}.{}.{}", v["major"], v["minor"], v["patch"])
}
pub(super) fn plugin_name(
    item: &Value,
    es: impl Into<crate::preferences::Language> + Copy,
) -> String {
    let id = item["id"].as_str().unwrap_or("");
    if let Some(official) = crate::official::find(id) {
        return tr(es, official.name).to_owned();
    }
    item["name"]
        .as_str()
        .or_else(|| id.rsplit('.').next())
        .unwrap_or(id)
        .to_owned()
}
/// Where an update comes from: an official plugin's current release when it is newer or
/// needed, any other plugin's trusted registered origin when it needs one. `true` marks the
/// official release, which the click itself trusts.
fn update_source(item: &Value) -> Option<(String, bool)> {
    let needed = crate::status::PluginState::of(item) == crate::status::PluginState::NeedsUpdate;
    if let Some(official) = item["id"].as_str().and_then(crate::official::find) {
        return (needed || official.newer_than(&item["selected"]))
            .then(|| (official.source.to_owned(), true));
    }
    (needed && item["source_trusted"] == true)
        .then(|| item["source"].as_str().and_then(installation_source))
        .flatten()
        .map(|source| (source, false))
}
fn operation_progress(
    ui: &mut egui::Ui,
    status: &Value,
    es: impl Into<crate::preferences::Language> + Copy,
) {
    if matches!(status["state"].as_str(), None | Some("idle" | "failed")) {
        return;
    }
    let bar = match status["progress"].as_u64() {
        Some(percent) => egui::ProgressBar::new(percent.min(100) as f32 / 100.)
            .text(tr(es, "Downloading {percent} %").replace("{percent}", &percent.to_string())),
        None => egui::ProgressBar::new(0.)
            .animate(true)
            .text(tr(es, "Working…")),
    };
    ui.add(bar);
    ui.add_space(6.);
}
pub(super) fn plugin_icon(id: &str) -> Icon {
    Icon::Phosphor(match id {
        "org.rad.audio" => "speaker-high",
        "org.rad.media" => "music-notes",
        "org.rad.obs" => "broadcast",
        "org.rad.metrics" => "cpu",
        _ => "plug",
    })
}
fn plugin_list(
    ui: &mut egui::Ui,
    look: &Look,
    plugins: &mut PluginUi,
    es: impl Into<crate::preferences::Language> + Copy,
) {
    let mut selection = None;
    layout::card(ui, look, |ui| {
        let items = plugins.status["items"].as_array();
        if items.is_none_or(Vec::is_empty) {
            let message = if items.is_some() {
                "No plugins installed yet"
            } else {
                "Checking installed plugins…"
            };
            ui.add_space(24.);
            ui.vertical_centered(|ui| {
                ui.label(look.muted_text(tr(es, message)));
            });
            ui.add_space(24.);
        }
        for (i, item) in items.into_iter().flatten().enumerate() {
            if i > 0 {
                layout::divider(ui, look);
            }
            let id = string(&item["id"]);
            let name = plugin_name(item, es);
            let state = crate::status::PluginState::of(item);
            let detail = format!("{} · {}", state.label(es), version(&item["selected"]));
            let (rect, response) =
                ui.allocate_exact_size(egui::vec2(ui.available_width(), 78.), egui::Sense::click());
            response.widget_info(|| {
                egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), &name)
            });
            let painter = ui.painter();
            let active = response.hovered() || response.has_focus();
            if active {
                painter.rect_filled(rect.shrink2(egui::vec2(-9., 5.)), 9, look.hover);
            }
            let color = if active { look.accent } else { look.sub };
            paint_icon(
                painter,
                rect.left_center() + egui::vec2(9., 0.),
                plugin_icon(&id),
                color,
            );
            paint_icon(
                painter,
                rect.right_center() - egui::vec2(9., 0.),
                Icon::Phosphor("caret-right"),
                color,
            );
            let left = rect.left_center() + egui::vec2(34., 0.);
            let width = rect.width() - 62.;
            for (text, y, size, ink) in [
                (&name, -11., 15., look.text),
                (&detail, 11., 13.5, look.muted),
            ] {
                let galley = single_line(painter, text, width, size, ink);
                painter.galley(left + egui::vec2(0., y - galley.size().y / 2.), galley, ink);
            }
            if response.clicked() {
                selection = Some(id);
            }
        }
    });
    if let Some(id) = selection {
        plugins.select(&id);
    }
    ui.add_space(8.);
    ui.horizontal(|ui| {
        ui.spacing_mut().interact_size.y = 36.;
        ui.set_min_height(36.);
        ui.label(look.muted_text(tr(es, "Plugins on this computer")));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.button(tr(es, "+ Add plugin")).clicked() {
                plugins.add();
            }
        });
    });
}
fn plugin_summary(
    ui: &mut egui::Ui,
    look: &Look,
    plugins: &mut PluginUi,
    idle: bool,
    es: impl Into<crate::preferences::Language> + Copy,
) {
    let Some(item) = plugins.selected_item().cloned() else {
        return;
    };
    let id = string(&item["id"]);
    let state = crate::status::PluginState::of(&item);
    layout::card(ui, look, |ui| {
        layout::row(
            ui,
            look,
            Some(plugin_icon(&id)),
            state.label(es),
            &version(&item["selected"]),
            260.,
            |ui| {
                if idle && plugins.pending_confirmation().is_none() {
                    plugin_actions(ui, plugins, &item, es);
                }
            },
        );
    });
    if let Some(asked) = plugins.pending_confirmation().cloned() {
        ui.label(
            tr(
                es,
                "This plugin comes from {registered}, but the package you chose is from {requested}. Continue only if you trust the new source.",
            )
            .replace("{registered}", &asked.change.registered)
            .replace("{requested}", &asked.change.requested),
        );
        ui.horizontal(|ui| {
            if ui.button(tr(es, "Confirm")).clicked() {
                plugins.confirmed = true;
            }
            if ui.button(tr(es, "Cancel")).clicked() {
                plugins.confirmation = None;
            }
        });
    }
}
fn plugin_actions(
    ui: &mut egui::Ui,
    plugins: &mut PluginUi,
    item: &Value,
    es: impl Into<crate::preferences::Language> + Copy,
) {
    let id = string(&item["id"]);
    match crate::status::PluginState::of(item) {
        crate::status::PluginState::NotWorking if item["can_retry"] == true => {
            if ui.button(tr(es, "Retry")).clicked() {
                plugins.retry_request = Some(id.clone());
            }
        }
        crate::status::PluginState::NeedsPassword if plugins.dependency_credentials.is_none() => {
            let slots = plugins
                .dependencies
                .items()
                .into_iter()
                .flatten()
                .find(|dependency| dependency["id"] == id)
                .map(credential_slots)
                .filter(|slots| !slots.is_empty())
                .unwrap_or_else(|| plugins.texts(&id).credential_slots(&id));
            if !slots.is_empty() && ui.button(tr(es, "Enter password")).clicked() {
                plugins.password_request = Some((id.clone(), slots));
            }
        }
        _ => {}
    }
    if let Some((source, official)) = update_source(item)
        && ui.button(tr(es, "Update")).clicked()
    {
        plugins.source = source;
        plugins.source_edited = official;
        plugins.trusted = official;
        plugins.update_request = true;
    }
}
fn plugin_more(
    ui: &mut egui::Ui,
    look: &Look,
    plugins: &mut PluginUi,
    idle: bool,
    es: crate::preferences::Language,
    copied_key: &mut Option<String>,
) {
    let Some(item) = plugins.selected_item().cloned() else {
        return;
    };
    let id = string(&item["id"]);
    ui.add_space(8.);
    let host = item["host"].as_str().unwrap_or("absent");
    let code = item["diagnostic"].as_str().unwrap_or_default();
    if !code.is_empty() || matches!(host, "failed" | "residual") {
        let detail = format!(
            "{id}\n{} {} · {} {} · {host}\n{code}",
            tr(es, "Selected"),
            version(&item["selected"]),
            tr(es, "Previous"),
            version(&item["previous"]),
        );
        super::clipboard::diagnostic(ui, es, copied_key, "plugin", detail.trim_end());
    }
    let source = item["source"].as_str();
    let can_request = idle && plugins.manifest_pending.is_none() && code != "incompatible_plugin";
    if source.is_some() || plugins.resources.contains_key(&id) || can_request {
        egui::CollapsingHeader::new(tr(es, "Plugin information"))
            .id_salt(("plugin-information", &id))
            .show(ui, |ui| {
                if let Some(source) = source {
                    ui.add(egui::Label::new(source).wrap());
                }
                if let Some((_, resources)) = plugins.resources.get(&id) {
                    resource_details(ui, resources, es);
                } else if can_request && ui.button(tr(es, "Declared resources")).clicked() {
                    plugins.manifest_request = Some(id.clone());
                }
            });
    }
    if !idle || plugins.pending_confirmation().is_some() {
        return;
    }
    let trusted = source
        .filter(|_| item["source_trusted"] == true)
        .and_then(installation_source);
    let previous = !item["previous"].is_null();
    if trusted.is_some() || previous {
        egui::CollapsingHeader::new(tr(es, "Maintenance"))
            .id_salt(("plugin-maintenance", &id))
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    if let Some(source) = trusted
                        && ui.button(tr(es, "Reinstall")).clicked()
                    {
                        plugins.source = source;
                        plugins.trusted = true;
                        plugins.operation_request = Some("reinstall");
                    }
                    if previous {
                        if ui.button(tr(es, "Rollback")).clicked() {
                            plugins.operation_request = Some("rollback");
                        }
                        ui.label(look.muted_text(version(&item["previous"])));
                    }
                });
            });
    }
    ui.add_space(8.);
    if ui.add(look.dangerous(tr(es, "Remove"))).clicked() {
        plugins.operation_request = Some("uninstall");
    }
}
fn add_plugin(
    ui: &mut egui::Ui,
    look: &Look,
    plugins: &mut PluginUi,
    idle: bool,
    es: impl Into<crate::preferences::Language> + Copy,
) {
    layout::heading(ui, look, tr(es, "Official plugins"));
    layout::card(ui, look, |ui| {
        for (i, official) in crate::official::OFFICIAL.iter().enumerate() {
            if i > 0 {
                layout::divider(ui, look);
            }
            let installed = plugins.status["items"]
                .as_array()
                .is_some_and(|items| items.iter().any(|item| item["id"] == official.id));
            layout::row(
                ui,
                look,
                Some(plugin_icon(official.id)),
                tr(es, official.name),
                "",
                120.,
                |ui| {
                    if installed {
                        ui.label(look.muted_text(tr(es, "Installed")));
                    } else if idle && ui.button(tr(es, "Install")).clicked() {
                        plugins.official_install = Some(official.source);
                    }
                },
            );
        }
    });
    layout::heading(ui, look, tr(es, "From GitHub"));
    ui.label(look.muted_text(tr(es, "Public GitHub repository / release URL")));
    if ui
        .add(
            look.field(&mut plugins.source, "")
                .char_limit(2048)
                .margin(egui::vec2(10., 9.))
                .desired_width(f32::INFINITY),
        )
        .changed()
    {
        plugins.trusted = false;
        plugins.source_edited = true;
        plugins.confirmation = None;
    }
    ui.spacing_mut().interact_size.y = 36.;
    ui.checkbox(
        &mut plugins.trusted,
        tr(es, "I trust this native code (not sandboxed)"),
    );
    let ready = idle && plugins.trusted && installation_source(plugins.source.trim()).is_some();
    if ui
        .add_enabled(ready, look.primary(tr(es, "Install")))
        .clicked()
    {
        plugins.operation_request = Some("install");
    }
}
fn official_request(source: &str) -> crate::Request {
    crate::plugins::admin_request(
        rad_api::PluginOperation::Install,
        None,
        Some(source.to_owned()),
        true,
        None,
    )
}
fn installation_source(origin: &str) -> Option<String> {
    if origin.len() > 1024 {
        return None;
    }
    let path = origin
        .strip_prefix("https://github.com/")?
        .trim_end_matches('/');
    let parts: Vec<_> = path.split('/').collect();
    let component = |s: &str| {
        !s.is_empty()
            && s.len() <= 128
            && s != "."
            && s != ".."
            && s.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
    };
    if !matches!(parts.len(), 2..=5)
        || !parts.iter().all(|p| component(p))
        || parts.len() >= 3 && parts[2] != "releases"
        || parts.len() == 4 && parts[3] != "latest"
        || parts.len() == 5 && parts[3] != "tag"
    {
        return None;
    }
    let repository = parts[1].strip_suffix(".git").unwrap_or(parts[1]);
    if !component(repository) {
        return None;
    }
    let base = format!("https://github.com/{}/{repository}", parts[0]);
    Some(
        parts
            .get(4)
            .map_or(base.clone(), |tag| format!("{base}/releases/tag/{tag}")),
    )
}

fn credential_slots(item: &Value) -> Vec<String> {
    item["credential_slots"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|slot| slot.as_str().map(str::to_owned))
        .collect()
}
fn dependency_list(
    ui: &mut egui::Ui,
    look: &Look,
    plugins: &mut PluginUi,
    idle: bool,
    es: impl Into<crate::preferences::Language> + Copy,
) -> Option<(String, Vec<String>)> {
    let Some(items) = plugins.dependencies.items() else {
        if plugins.dependencies.failed() {
            ui.label(tr(es, "Could not read required plugins — retry"));
            if ui.button(tr(es, "Retry")).clicked() {
                plugins.dependencies.reset();
            }
        } else {
            ui.label(tr(es, "Checking required plugins…"));
        }
        return None;
    };
    if items.is_empty() {
        return None;
    }
    let Some(installed) = plugins.status["items"]
        .as_array()
        .filter(|items| items.len() <= 32)
    else {
        ui.label(tr(es, "Checking installed plugins…"));
        return None;
    };
    layout::heading(ui, look, tr(es, "Plugins used by this configuration"));
    let pages = items.len().div_ceil(8);
    plugins.dependency_page = plugins.dependency_page.min(pages - 1);
    let mut source = None;
    let mut credentials = None;
    layout::card(ui, look, |ui| {
        for (index, item) in items
            .iter()
            .skip(plugins.dependency_page * 8)
            .take(8)
            .enumerate()
        {
            if index > 0 {
                layout::divider(ui, look);
            }
            let id = item["id"].as_str().unwrap_or("");
            let local = installed.iter().find(|local| local["id"] == id);
            let name = plugin_name(local.unwrap_or(item), es);
            let mut detail = if item["version"].is_null() {
                tr(es, "Version unknown").to_owned()
            } else {
                version(&item["version"])
            };
            let mut slots = Vec::new();
            let mut origin = None;
            if let Some(local) = local {
                if local["needs_credentials"] == true {
                    detail = format!("{} · {}", tr(es, "Needs password"), detail);
                    slots = credential_slots(item);
                }
            } else {
                origin = item["origin"].as_str().and_then(installation_source);
                let help = origin.as_deref().unwrap_or_else(|| {
                    tr(
                        es,
                        "Source unknown or unsupported — obtain a trusted public GitHub link",
                    )
                });
                detail = format!("{} · {}\n{}", tr(es, "Not installed"), detail, help);
            }
            let width = if idle && (origin.is_some() || !slots.is_empty()) {
                180.
            } else {
                0.
            };
            layout::row(
                ui,
                look,
                Some(plugin_icon(id)),
                &name,
                &detail,
                width,
                |ui| {
                    if idle
                        && let Some(origin) = origin
                        && ui.button(tr(es, "Prepare installation")).clicked()
                    {
                        source = Some(origin);
                    }
                    if idle && !slots.is_empty() && ui.button(tr(es, "Enter password")).clicked() {
                        credentials = Some((id.to_owned(), slots));
                    }
                },
            );
        }
    });
    if pages > 1 {
        ui.horizontal_wrapped(|ui| {
            ui.label(
                tr(es, "Page {page}/{pages} · {count} plugins")
                    .replace("{page}", &(plugins.dependency_page + 1).to_string())
                    .replace("{pages}", &pages.to_string())
                    .replace("{count}", &items.len().to_string()),
            );
            if plugins.dependency_page > 0 && ui.button(tr(es, "Previous")).clicked() {
                plugins.dependency_page -= 1;
            }
            if plugins.dependency_page + 1 < pages && ui.button(tr(es, "Next")).clicked() {
                plugins.dependency_page += 1;
            }
        });
    }
    if let Some(source) = source {
        plugins.add();
        plugins.source = source;
    }
    credentials
}
#[derive(Clone, Copy)]
enum PluginRead {
    Status,
    Dependencies,
    Catalog,
    Visuals,
    Settings,
}
impl App {
    pub(super) fn poll_plugins(&mut self) -> bool {
        let reads = [
            PluginRead::Status,
            PluginRead::Dependencies,
            PluginRead::Catalog,
            PluginRead::Visuals,
            PluginRead::Settings,
        ];
        let ready = reads.map(|read| {
            let ready = match read {
                PluginRead::Status => self.plugins.dependency_status_due,
                PluginRead::Dependencies => self.plugins.dependencies.request().is_some(),
                PluginRead::Catalog => !self.plugins.catalog_loaded,
                PluginRead::Visuals => self.plugins.visual_due,
                PluginRead::Settings => self.plugins.settings_reload.is_some(),
            };
            (read, ready)
        });
        match self.plugins.schedule.choose(ready) {
            Some(PluginRead::Status) => {
                self.plugins.dependency_status_due = false;
                let _ = self.worker.submit(Job::Plugins);
                return true;
            }
            Some(PluginRead::Dependencies) => {
                if let Some(request) = self.plugins.dependencies.request() {
                    let _ = self.worker.submit(Job::Request(request));
                }
                return true;
            }
            Some(PluginRead::Catalog) => {
                self.plugins.catalog_loaded = true;
                let _ = self.worker.submit(Job::PluginCatalog);
                return true;
            }
            Some(PluginRead::Settings) => {
                let id = self
                    .plugins
                    .settings_reload
                    .take()
                    .expect("pending settings read");
                self.open_plugin_form(&id, None, FormTarget::Settings(id.clone()));
                return true;
            }
            Some(PluginRead::Visuals) => self.plugins.visual_due = false,
            None => return false,
        }
        let ids: Vec<_> = self
            .board
            .iter()
            .flat_map(|b| &b.buttons)
            .filter(|b| b.appearance["visual_type"].is_string())
            .map(|b| string(&b.entity["id"]))
            .collect();
        if ids.is_empty() {
            return false;
        }
        let _ = self.worker.submit(Job::PluginVisuals {
            ids,
            revision: self
                .board
                .as_ref()
                .map(|board| string(&board.folder["view_revision"]))
                .unwrap_or_default(),
        });
        true
    }

    pub(super) fn indicator_slot_ready(&self, slot: &IndicatorSlot) -> bool {
        self.selected_slot == Some(slot.position)
            && self.control.selected().is_none()
            && self
                .board
                .as_ref()
                .is_some_and(|board| board.folder["id"] == slot.folder)
            && self.empty_slot(slot.position)
    }
    pub(super) fn local_indicator_draft(&self) -> bool {
        (!self.connected || self.selected_slot.is_none())
            && (self.plugins.new_indicator_slot().is_some() || self.has_new_name())
    }
    fn begin_indicator(&mut self, pending: PendingIndicator) {
        self.selected_at = std::time::Instant::now();
        self.pending_indicator = Some(pending);
    }
    pub(super) fn indicator_progress(&self, ui: &mut egui::Ui, look: &Look) {
        let (name, message) = match &self.pending_indicator {
            Some(PendingIndicator::LoadingForm(name)) => (name, "Loading…"),
            Some(PendingIndicator::Creating(slot)) => {
                (&slot.name, "Saving — awaiting durable confirmation")
            }
            Some(PendingIndicator::AwaitingBoard { slot, .. }) => {
                (&slot.name, "Checking what changed…")
            }
            None => return,
        };
        if self.selected_slot.is_some() {
            ui.label(name);
        }
        if self.can_retry_board() {
            return;
        }
        let waited = self.selected_at.elapsed();
        if waited >= super::LOADING_DELAY {
            ui.label(look.muted_text(tr(self.es, message)));
        } else {
            ui.ctx()
                .request_repaint_after(super::LOADING_DELAY - waited);
        }
    }
    fn request_empty_slot(&self, ui: &mut egui::Ui, look: &Look) {
        if self.awaiting_board() {
            if !self.can_retry_board() {
                ui.label(look.muted_text(tr(self.es, "Checking what changed…")));
            }
            return;
        }
        let available = self.board.as_ref().is_some_and(|board| {
            (0..board.grid.key_count()).any(|position| self.empty_slot(position))
        });
        let prompt = if available {
            "Choose an empty key on the deck to use these settings."
        } else {
            "No empty keys in this folder. Go back to discard these settings."
        };
        ui.colored_label(look.warn, tr(self.es, prompt));
    }
    pub(super) fn choose_indicator_slot(&mut self, position: usize) -> bool {
        if !self.connected
            || !self.local_indicator_draft()
            || self.pending_indicator.is_some()
            || self.plugins.form_pending
            || self.awaiting_board()
            || !self.empty_slot(position)
        {
            return false;
        }
        let Some(folder) = self.folder() else {
            return false;
        };
        if let Some((FormTarget::NewIndicator(slot), _)) = &mut self.plugins.form {
            slot.folder = folder;
            slot.position = position;
        }
        self.selected_slot = Some(position);
        self.form_leave.reset();
        true
    }
    pub(super) fn place_indicator(&mut self, position: usize, key: &str) {
        if !self.connected
            || self.plugins.form_pending
            || self.plugins.form_loading
            || self.pending_indicator.is_some()
        {
            return;
        }
        let Some(entry) = self
            .plugins
            .catalog
            .iter()
            .find(|e| e.type_key == key && e.ready && e.is_indicator())
        else {
            return self.warn(tr(
                self.es,
                "Plugin unavailable. Original configuration retained.",
            ));
        };
        if let Some(id) = self.slot_id(position) {
            let current = self
                .board
                .as_ref()
                .and_then(|board| super::visual_type(board, &id));
            if current.is_none_or(|current| current != key) && self.can_leave_key() {
                self.open_plugin_form(key, None, FormTarget::Visual(id));
            }
            return;
        }
        if !self.empty_slot(position) {
            return;
        }
        let Some(folder) = self.folder() else { return };
        let slot = IndicatorSlot {
            folder,
            position,
            name: self
                .typed_name(position)
                .unwrap_or_else(|| entry.shown(self.es))
                .to_owned(),
        };
        if let Some(source) = entry.initial_indicator() {
            if self.command(Job::CreateIndicator {
                slot: slot.clone(),
                source,
            }) {
                self.begin_indicator(PendingIndicator::Creating(slot));
                self.plugins.form_pending = true;
            }
        } else {
            let name = slot.name.clone();
            self.open_plugin_form(key, None, FormTarget::NewIndicator(slot));
            if self.plugins.form_loading {
                self.begin_indicator(PendingIndicator::LoadingForm(name));
            }
        }
    }
    pub(super) fn open_plugin_form(
        &mut self,
        key: &str,
        entity: Option<String>,
        target: FormTarget,
    ) {
        if !self.connected || self.plugins.form_pending || self.plugins.form_loading {
            return;
        }
        if self.command(Job::PluginForm {
            key: key.into(),
            entity,
            target,
        }) {
            self.credentials.clear();
            self.plugins.dependency_credentials = None;
            self.plugins.form = None;
            self.plugins.form_loading = true;
            self.plugins.form_load_current = true;
            self.form_leave.reset();
        }
    }
    pub(super) fn close_plugin_page(&mut self) {
        if self.form_leave.request(self.plugin_settings_unapplied()) {
            self.discard_plugin_page();
        }
    }
    pub(super) fn discard_plugin_page(&mut self) {
        self.recent_log.dismiss();
        if !self.key_form_open()
            && (self.plugins.settings_asked.is_some() || self.plugins.form.is_some())
        {
            self.plugins.clear_form();
            self.credentials.clear();
        }
        if self.plugins.dependency_credentials.take().is_some() {
            self.credentials.clear();
        }
        self.plugins.settings_asked = None;
        self.plugins.confirmation = None;
        self.plugins.trusted = false;
        self.plugins.source.clear();
        self.plugins.selected.clear();
        self.plugins.adding = false;
        self.form_leave.reset();
    }
    pub(super) fn plugin_settings(&mut self, ui: &mut egui::Ui, look: &Look) {
        operation_progress(ui, &self.plugins.status, self.es);
        let idle = self.plugins.can_administer(self.connected);
        if self.plugins.status["items"]
            .as_array()
            .is_some_and(|items| items.len() > 32)
        {
            ui.label(tr(self.es, "Invalid plugin status: more than 32 entries"));
            return;
        }
        if self.plugins.status["locked"] == true {
            ui.label(tr(self.es, "Restart RAD to recover plugin administration"));
        }
        if let Some(code) = self.plugins.status["error"].as_str() {
            ui.label(crate::status::describe_error(code, self.es));
            super::clipboard::diagnostic(ui, self.es, &mut self.copied_key, "plugin-error", code);
        }
        if self.plugins.page_id().is_some() {
            let title = if self.plugins.adding {
                tr(self.es, "Add plugin").to_owned()
            } else {
                self.plugins
                    .selected_item()
                    .map(|item| plugin_name(item, self.es))
                    .unwrap_or_else(|| tr(self.es, "Plugin settings").to_owned())
            };
            let back = ui
                .horizontal(|ui| {
                    let back =
                        icon_button(ui, look, Icon::Back, tr(self.es, "Back (Esc)")).clicked();
                    look.heading(ui, &title, 18.);
                    back
                })
                .inner;
            if back {
                self.close_plugin_page();
                return;
            }
            if self.plugins.adding {
                add_plugin(ui, look, &mut self.plugins, idle, self.es);
            } else if self.plugins.selected_item().is_some() || self.plugin_settings_unapplied() {
                ui.add_space(10.);
                self.plugin_detail(ui, look, idle);
            } else if self.plugins.status["items"].is_array() {
                self.close_plugin_page();
            }
        } else {
            plugin_list(ui, look, &mut self.plugins, self.es);
            if let Some((id, slots)) = dependency_list(ui, look, &mut self.plugins, idle, self.es) {
                self.plugins.select(&id);
                self.plugins.password_request = Some((id, slots));
            }
        }
        self.plugin_intents();
    }
    fn plugin_detail(&mut self, ui: &mut egui::Ui, look: &Look, idle: bool) {
        let can_change = idle && !self.plugin_settings_unapplied();
        plugin_summary(ui, look, &mut self.plugins, can_change, self.es);
        let id = self.plugins.selected.clone();
        let shown = match &self.plugins.form {
            Some((FormTarget::Settings(form), _)) => Some(form.clone()),
            _ => None,
        };
        if shown.as_ref().is_some_and(|form| *form != id) {
            self.plugins.clear_form();
            self.credentials.clear();
        }
        if self.plugins.dependency_credentials.as_ref() == Some(&id) {
            ui.add_space(8.);
            self.credentials.show(
                ui,
                &mut self.credential_worker,
                self.connected,
                self.es,
                &mut self.copied_key,
            );
            if ui.button(tr(self.es, "Close credentials")).clicked()
                && self.form_leave.request(self.credentials.editing())
            {
                self.credentials.clear();
                self.plugins.dependency_credentials = None;
            }
        } else if shown.as_ref() == Some(&id) {
            layout::heading(ui, look, tr(self.es, "Plugin settings"));
            layout::card(ui, look, |ui| {
                ui.spacing_mut().item_spacing.y = 8.;
                ui.add_space(14.);
                self.plugin_form_ui(ui, look);
                ui.add_space(14.);
            });
        } else if idle
            && self.connected
            && !self.plugins.form_loading
            && self.plugins.settings_asked.as_ref() != Some(&id)
            && self
                .plugins
                .selected_item()
                .is_some_and(|item| item["has_settings"] == true)
        {
            self.open_plugin_form(&id, None, FormTarget::Settings(id.clone()));
            self.plugins.settings_asked = self.plugins.form_loading.then(|| id.clone());
        }
        if self.plugins.version_for_log().is_some() {
            self.show_recent_log(ui, look, Some(&id));
        }
        let can_change = idle && !self.plugin_settings_unapplied();
        plugin_more(
            ui,
            look,
            &mut self.plugins,
            can_change,
            self.es,
            &mut self.copied_key,
        );
    }
    fn plugin_intents(&mut self) {
        if let Some(plugin_id) = self.plugins.manifest_request.take()
            && self.command(Job::Request(crate::Request::PluginManifest {
                plugin_id: plugin_id.clone(),
            }))
        {
            self.plugins.manifest_pending = Some(plugin_id);
        }
        if let Some(plugin_id) = self.plugins.retry_request.take() {
            self.send(crate::Request::PluginRetry { plugin_id });
        }
        if let Some((id, slots)) = self.plugins.password_request.take() {
            self.plugins.clear_form();
            self.plugins.settings_asked = None;
            self.credentials.bind(
                &format!("dependency:{id}"),
                &format!("{id}:credentials"),
                &slots,
            );
            self.plugins.dependency_credentials = Some(id);
        }
        if std::mem::take(&mut self.plugins.update_request) {
            self.submit_plugin_operation("update");
        }
        if let Some(operation) = self.plugins.operation_request.take() {
            self.submit_plugin_operation(operation);
        }
        if let Some(source) = self.plugins.official_install.take() {
            self.send_admin("install", official_request(source));
        }
        if std::mem::take(&mut self.plugins.confirmed)
            && let Some(operation) = self.plugins.pending_confirmation().map(|c| c.operation)
            && let Some(request) = self.plugins.confirm()
        {
            self.send_admin(operation, request);
        }
    }
    fn submit_plugin_operation(&mut self, operation: &'static str) {
        if let Some(request) = self.plugins.next_admin_request(operation) {
            self.send_admin(operation, request);
        }
    }
    fn send_admin(&mut self, operation: &'static str, request: crate::Request) {
        if self.command(Job::Request(request)) {
            self.recent_log.dismiss_plugin();
            self.plugins.admin_pending = true;
            self.plugins.trusted = false;
            self.plugins.submitted = Some(operation);
        }
    }

    pub(super) fn plugin_label(&self, type_key: &str) -> String {
        self.plugins
            .catalog
            .iter()
            .find(|entry| entry.type_key == type_key)
            .map(|entry| entry.shown(self.es).to_owned())
            .unwrap_or_else(|| {
                if type_key.contains('#') {
                    tr(self.es, "Unavailable").to_owned()
                } else {
                    tr(self.es, "Plugin").to_owned()
                }
            })
    }
    pub(super) fn current_visual(&self) -> Option<String> {
        self.inspection
            .as_ref()
            .and_then(|i| i.appearance["visual_type"].as_str())
            .map(str::to_owned)
    }
    pub(super) fn appearance_visible(&self) -> bool {
        self.connected
            && !self.plugins.form_pending
            && !self.plugins.form_loading
            && (self.current_visual().is_some()
                || self
                    .plugins
                    .catalog
                    .iter()
                    .any(|entry| entry.ready && entry.is_indicator()))
    }
    pub(super) fn appearance_control(
        &mut self,
        ui: &mut egui::Ui,
        look: &Look,
        id: &str,
        inline: bool,
    ) {
        let current = self.current_visual();
        let configure = !inline
            && current.as_ref().is_some_and(|key| {
                !self
                    .plugins
                    .catalog
                    .iter()
                    .any(|e| &e.type_key == key && e.linked_visual())
            });
        let manual = tr(self.es, "Manual");
        let shown = current
            .as_deref()
            .map(|key| self.plugin_label(key))
            .unwrap_or_else(|| manual.to_owned());
        let width = ui.available_width()
            - if configure {
                28. + ui.spacing().item_spacing.x
            } else {
                0.
            };
        ui.allocate_ui(egui::vec2(width, 28.), |ui| {
            egui::ComboBox::from_id_salt("visual-source")
                .width(width)
                .selected_text(&shown)
                .truncate()
                .show_ui(ui, |ui| {
                    if ui.selectable_label(current.is_none(), manual).clicked() && current.is_some()
                    {
                        self.send(crate::Request::Edit {
                            expected_revision: None,
                            changes: vec![rad_api::Change::Set {
                                id: id.into(),
                                edit: rad_api::FieldEdit::Visual(rad_api::VisualSource {
                                    type_key: "manual".into(),
                                    parameters: None,
                                }),
                            }],
                        });
                    }
                    for entry in self
                        .plugins
                        .catalog
                        .clone()
                        .into_iter()
                        .filter(|entry| entry.ready && entry.is_indicator())
                    {
                        let chosen = current.as_deref() == Some(entry.type_key.as_str());
                        if ui.selectable_label(chosen, entry.shown(self.es)).clicked() && !chosen {
                            self.open_plugin_form(
                                &entry.type_key,
                                None,
                                FormTarget::Visual(id.into()),
                            );
                        }
                    }
                })
                .response
                .on_hover_text(shown);
        });
        if configure
            && icon_button(
                ui,
                look,
                Icon::Phosphor("faders-horizontal"),
                tr(self.es, "Configure…"),
            )
            .clicked()
        {
            self.open_plugin_form("", Some(id.into()), FormTarget::Visual(id.into()));
        }
    }
    pub(super) fn plugin_form_ui(&mut self, ui: &mut egui::Ui, look: &Look) {
        let Some((target, mut loaded)) = self.plugins.form.take() else {
            return;
        };
        if let Some(form) = &loaded.form {
            let context = match &target {
                FormTarget::NewIndicator(_) => format!("indicator:{}", loaded.type_key),
                _ => format!("{target:?}:{}", loaded.type_key),
            };
            self.credentials.bind(
                &context,
                &loaded.type_key,
                &form.definition.credential_slots,
            );
        } else {
            self.credentials.clear();
        }
        let mut request = None;
        let mut form_errors = Vec::new();
        if !self.plugins.form_pending && self.connected {
            let needs_slot = matches!(&target, FormTarget::NewIndicator(slot) if !self.indicator_slot_ready(slot));
            if needs_slot {
                self.request_empty_slot(ui, look);
            }
            if let Some(form) = loaded.form.as_mut() {
                if matches!(target, FormTarget::Action(_))
                    && self.current_visual().is_none()
                    && form.definition.visual.is_some()
                {
                    form.dirty = true;
                }
                if form.compatible() {
                    form_ui(ui, look, form, self.es, None);
                    form_errors = super::options::list_errors(form);
                } else {
                    ui.colored_label(look.warn, tr(self.es, "Incompatible parameters preserved; no migration. Remove explicitly if needed."));
                }
                ui.add_space(4.);
                match form.publish() {
                    Ok(Some(value)) => {
                        if !needs_slot && ui.add(look.primary(tr(self.es, "Apply"))).clicked() {
                            let linked = form.texts.binds_visual(&loaded.type_key);
                            let destination = match &target {
                                FormTarget::AddAction(button) => Some((
                                    button.clone(),
                                    crate::linked_actions::Mutation::Add {
                                        parameters: value.clone(),
                                    },
                                )),
                                FormTarget::Action(id) => self.selected().map(|button| {
                                    (
                                        button,
                                        crate::linked_actions::Mutation::Edit {
                                            id: id.clone(),
                                            parameters: value.clone(),
                                        },
                                    )
                                }),
                                _ => None,
                            };
                            request = Some(
                                if let Some((button, mutation)) = destination.filter(|_| linked) {
                                    Job::LinkedAction(crate::linked_actions::LinkedAction {
                                        button,
                                        type_key: loaded.type_key.clone(),
                                        texts: form.texts.clone(),
                                        mutation,
                                    })
                                } else if let FormTarget::NewIndicator(slot) = &target {
                                    Job::CreateIndicator {
                                        slot: slot.clone(),
                                        source: rad_api::VisualSource {
                                            type_key: loaded.type_key.clone(),
                                            parameters: Some(
                                                serde_json::from_value(value)
                                                    .expect("validated plugin draft"),
                                            ),
                                        },
                                    }
                                } else {
                                    Job::PluginApply(target.request(&loaded.type_key, value))
                                },
                            );
                        }
                    }
                    Ok(None) => {
                        ui.label(look.muted_text(tr(self.es, "Unchanged — nothing to publish")));
                    }
                    Err(code) => {
                        form_errors.push(code.to_owned());
                        ui.colored_label(
                            look.warn,
                            tr(
                                self.es,
                                "Not saved: check required fields, types and limits",
                            ),
                        );
                    }
                }
            } else {
                ui.colored_label(
                    look.warn,
                    tr(
                        self.es,
                        "Plugin unavailable. Original configuration retained.",
                    ),
                );
            }
        }
        self.credentials.show(
            ui,
            &mut self.credential_worker,
            self.connected,
            self.es,
            &mut self.copied_key,
        );
        if self.plugins.form_pending {
            ui.label(look.muted_text(tr(self.es, "Saving — awaiting durable confirmation")));
        }
        let preserved = loaded.form.as_ref().is_none_or(|form| !form.compatible());
        if preserved {
            egui::CollapsingHeader::new(tr(self.es, "Preserved configuration (read only)")).show(
                ui,
                |ui| {
                    let mut raw = String::from_utf8_lossy(&loaded.original).into_owned();
                    ui.add(
                        egui::TextEdit::multiline(&mut raw)
                            .interactive(false)
                            .desired_rows(5),
                    );
                    ui.label(look.muted_text(format!(
                        "{}: {}",
                        tr(self.es, "Preserved bytes"),
                        loaded.original.len()
                    )));
                },
            );
        }
        if preserved || !form_errors.is_empty() {
            form_errors.insert(0, loaded.type_key.clone());
            super::clipboard::diagnostic(
                ui,
                self.es,
                &mut self.copied_key,
                "plugin-form",
                &form_errors.join("\n"),
            );
        }
        if let Some(request) = request
            && self.command(request)
        {
            if let FormTarget::NewIndicator(slot) = &target {
                self.begin_indicator(PendingIndicator::Creating(slot.clone()));
            }
            self.plugins.form_pending = true;
        }
        self.plugins.form = Some((target, loaded));
    }
    pub(super) fn key_form_open(&self) -> bool {
        match &self.plugins.form {
            Some((target, _)) => !matches!(target, FormTarget::Settings(_)),
            None => self.local_indicator_draft(),
        }
    }
    pub(super) fn form_unapplied(&self) -> bool {
        self.plugins.form_edited()
            || self.credentials.editing()
            || (self.local_indicator_draft() && self.has_new_name())
    }
    pub(super) fn leave_key_form(&mut self) {
        if self.form_leave.request(self.form_unapplied()) {
            self.close_form();
        }
    }
    fn close_form(&mut self) {
        if self.local_indicator_draft() {
            self.deselect();
        } else {
            self.plugins.clear_form();
            self.credentials.clear();
        }
        self.form_leave.reset();
    }
    pub(super) fn key_form(&mut self, ui: &mut egui::Ui, look: &Look) {
        use super::inspector::{padding, title_bar};
        let title = self
            .plugins
            .form
            .as_ref()
            .map(|(_, loaded)| self.plugin_label(&loaded.type_key))
            .unwrap_or_else(|| self.new_name.clone());
        let pad = padding(ui);
        egui::Frame::new()
            .inner_margin(egui::Margin::symmetric(pad, 0))
            .show(ui, |ui| {
                title_bar(ui, |ui| {
                    if icon_button(
                        ui,
                        look,
                        Icon::Phosphor("arrow-left"),
                        tr(self.es, "Back to key (Esc)"),
                    )
                    .clicked()
                    {
                        self.leave_key_form();
                    }
                    let label =
                        single_line(ui.painter(), &title, ui.available_width(), 18., look.text);
                    look.heading_label(ui, label).on_hover_text(&title);
                });
                if self.form_leave.asking(self.form_unapplied()) {
                    ui.colored_label(look.warn, tr(self.es, "Some changes are not applied"));
                    ui.horizontal_wrapped(|ui| {
                        if ui.button(tr(self.es, "Keep editing")).clicked() {
                            self.form_leave.reset();
                        }
                        if ui.add(look.dangerous(tr(self.es, "Discard"))).clicked() {
                            self.close_form();
                        }
                    });
                }
                egui::ScrollArea::vertical()
                    .auto_shrink(false)
                    .id_salt(("key-form", self.selection, &title))
                    .show(ui, |ui| {
                        if self.plugins.new_indicator_slot().is_some()
                            && self.has_new_name()
                            && (self.plugins.form_pending || !self.connected)
                        {
                            ui.label(&self.new_name);
                        }
                        if !self.connected && self.local_indicator_draft() {
                            return;
                        }
                        if self.plugins.form.is_some() {
                            self.plugin_form_ui(ui, look);
                        } else if self.pending_indicator.is_some() {
                            self.indicator_progress(ui, look);
                        } else if self.local_indicator_draft() {
                            self.request_empty_slot(ui, look);
                        }
                        ui.add_space(10.);
                    });
            });
    }
    pub(super) fn accept_plugin_visuals(
        &mut self,
        ctx: &egui::Context,
        revision: &str,
        visuals: Vec<Visual>,
    ) {
        if self
            .board
            .as_ref()
            .and_then(|board| board.folder["view_revision"].as_str())
            != Some(revision)
        {
            return;
        }
        let ids: std::collections::BTreeSet<_> = self
            .board
            .iter()
            .flat_map(|b| b.buttons.iter())
            .filter(|b| b.appearance["visual_type"].is_string())
            .map(|b| string(&b.entity["id"]))
            .collect();
        self.plugins.visuals.retain(|id, _| ids.contains(id));
        for v in visuals.into_iter().filter(|v| ids.contains(&v.id)) {
            if v.fault {
                if let Some(previous) = self.plugins.visuals.get_mut(&v.id) {
                    previous.state = "stale".into();
                }
                continue;
            }
            let texture = v
                .pixels
                .map(|p| Picture::load(ctx, &format!("plugin:{}:{}", v.id, v.revision), &p));
            let texture = texture.or_else(|| {
                if v.has_image {
                    self.plugins
                        .visuals
                        .remove(&v.id)
                        .filter(|old| old.revision == v.revision)
                        .and_then(|old| old.texture)
                } else {
                    None
                }
            });
            self.plugins.visuals.insert(
                v.id,
                Face {
                    visual_state: v.state,
                    revision: v.revision,
                    state: v.availability,
                    text: v.text,
                    style: rad_api::TextStyle {
                        position: super::text_style::position(&v.text_position),
                        size: v.text_size,
                        color: super::text_style::color(&v.text_color),
                        band: v.text_band,
                    },
                    source_text: v.source_text,
                    color: v.color,
                    texture,
                    usability: v.usability,
                    broken_image: v.broken_image,
                },
            );
        }
    }
    pub(super) fn plugin_visual(&self, view: &crate::session::KeyView) -> Option<&Face> {
        view.appearance["visual_type"].as_str()?;
        self.plugins.visuals.get(view.entity["id"].as_str()?)
    }
    pub(super) fn plugin_face<'a>(
        &'a self,
        look: &Look,
        view: &'a crate::session::KeyView,
        unusable: bool,
        now: f64,
    ) -> GridFace<'a> {
        let face = self.plugin_visual(view);
        let state = face.and_then(|face| face.visual_state.as_deref());
        let image = custom_image(&view.appearance, state);
        let broken = match image {
            Some(reference) => self.pictures.broken(reference),
            None => face.is_some_and(|face| face.broken_image),
        };
        let picture = image
            .and_then(|reference| self.pictures.get(reference, now))
            .or_else(|| Some((face?.texture.as_ref()?, 1.)));
        let cover = match picture {
            Some(picture) => Cover::picture(picture, unusable),
            None if broken && !unusable => Cover::Broken,
            None => Cover::Plain,
        };
        let style = face.map(|face| face.style).unwrap_or_default();
        let text = face
            .and_then(|face| face.text.as_deref())
            .unwrap_or_default();
        let text = style.resolve(text, picture.is_some(), None, None);
        let text = if broken && picture.is_none() {
            let name = view.entity["fields"]["name"].as_str().unwrap_or_default();
            text_or_name(text, custom_text(&view.appearance, state), name)
        } else {
            text
        };
        GridFace {
            fill: face.and_then(Face::fill).unwrap_or(look.key),
            text,
            cover,
            broken,
            stale: face.is_some_and(|face| face.state == "stale"),
        }
    }
    pub(super) fn paint_plugin_status(
        &self,
        ui: &egui::Ui,
        look: &Look,
        rect: egui::Rect,
        state: &str,
    ) {
        if state != "current" {
            let painter = ui.painter().with_clip_rect(rect);
            let galley = painter.layout_no_wrap(
                label(state, self.es).to_owned(),
                egui::FontId::proportional(10.),
                look.warn,
            );
            let tag = egui::Rect::from_min_size(
                rect.left_top() + egui::vec2(4., 4.),
                galley.size() + egui::vec2(8., 4.),
            );
            painter.rect_filled(
                tag,
                egui::CornerRadius::same(4),
                egui::Color32::from_black_alpha(170),
            );
            painter.galley(tag.min + egui::vec2(4., 2.), galley, look.warn);
        }
    }
}
pub(super) fn form_ui(
    ui: &mut egui::Ui,
    look: &Look,
    form: &mut FormDraft,
    es: impl Into<crate::preferences::Language> + Copy,
    inline_label_width: Option<f32>,
) {
    use rad_plugin_contract::FieldKind;
    let language = es.into();
    let label_width = inline_label_width.unwrap_or(120.);
    let stacked = inline_label_width.is_none() && ui.available_width() < 500.;
    for (index, field) in form.definition.schema.fields.clone().iter().enumerate() {
        if form.settings && matches!(field.kind, FieldKind::DynamicChoice { .. }) {
            ui.label(format!(
                "{} — {}",
                field.label,
                tr(es, "This field is unavailable; its value is preserved")
            ));
            continue;
        }
        ui.push_id(index, |ui| {
            let label = format!(
                "{}{}",
                form.texts.get(language, &field.label),
                if field.required { " *" } else { "" }
            );
            if stacked {
                ui.label(look.muted_text(&label));
            }
            ui.horizontal(|ui| {
                if !stacked {
                    ui.allocate_ui_with_layout(
                        egui::vec2(label_width, ui.spacing().interact_size.y),
                        egui::Layout::left_to_right(egui::Align::Center),
                        |ui| {
                            ui.set_width(label_width);
                            ui.add(egui::Label::new(look.muted_text(&label)).wrap());
                        },
                    );
                }
                let mut present = form.fields[index].is_some();
                if !field.required
                    && !matches!(field.kind, FieldKind::Choice { .. })
                    && ui.checkbox(&mut present, tr(es, "Set")).changed()
                {
                    form.set(
                        index,
                        present.then(|| {
                            if matches!(field.kind, FieldKind::Boolean) {
                                "false".into()
                            } else {
                                String::new()
                            }
                        }),
                    );
                }
                if let Some(mut value) = form.displayed_value(index).map(str::to_owned) {
                    let changed = match &field.kind {
                        FieldKind::Boolean => {
                            let mut v = value == "true";
                            let r = ui.checkbox(&mut v, tr(es, "Enabled"));
                            if r.changed() {
                                value = v.to_string();
                            }
                            r.changed()
                        }
                        FieldKind::Choice { options } => {
                            let mut changed = false;
                            let texts = form.texts.clone();
                            let shown = match options.iter().find(|o| o.value == value) {
                                _ if value.is_empty() => tr(es, "Choose…"),
                                Some(option) => texts.get(language, &option.label),
                                None => &value,
                            }
                            .to_owned();
                            egui::ComboBox::from_id_salt("choice")
                                .width(ui.available_width().min(320.))
                                .truncate()
                                .selected_text(shown)
                                .show_ui(ui, |ui| {
                                    for option in options {
                                        if ui
                                            .selectable_value(
                                                &mut value,
                                                option.value.clone(),
                                                texts.get(language, &option.label),
                                            )
                                            .clicked()
                                        {
                                            changed = form.fields[index].as_ref() != Some(&value);
                                        }
                                    }
                                });
                            changed
                        }
                        FieldKind::Integer { min, max } => {
                            let r = ui.add(
                                egui::TextEdit::singleline(&mut value)
                                    .char_limit(21)
                                    .desired_width(100.),
                            );
                            ui.add(
                                egui::Label::new(look.muted_text(format!("{min}…{max}")).small())
                                    .wrap(),
                            );
                            r.changed()
                        }
                        FieldKind::Text { max_bytes } => {
                            let r = ui
                                .add(
                                    egui::TextEdit::singleline(&mut value)
                                        .char_limit(*max_bytes)
                                        .desired_width(ui.available_width().min(320.)),
                                )
                                .on_hover_text(
                                    tr(es, "≤{count} bytes")
                                        .replace("{count}", &max_bytes.to_string()),
                                );
                            r.changed()
                        }
                        FieldKind::DynamicChoice { .. } => {
                            super::options::dynamic_choice(ui, look, form, index, &mut value, es)
                        }
                    };
                    if changed {
                        form.set(index, Some(value));
                    }
                }
            });
            if matches!(field.kind, FieldKind::DynamicChoice { .. }) {
                let indent = if stacked {
                    0.
                } else {
                    label_width + ui.spacing().item_spacing.x
                };
                super::options::list_status(ui, look, form, index, es, indent);
            }
        });
    }
}

#[cfg(test)]
mod source_change_tests {
    use super::*;

    const REGISTERED: &str = "https://github.com/owner/repo/releases/tag/v1";
    const OTHER: &str = "https://github.com/other/repo/releases/tag/v2";
    fn ui(source: &str) -> PluginUi {
        let mut plugins = PluginUi {
            status: json!({"state":"idle","items":[{"id":"fixture","source":REGISTERED,"source_trusted":true}]}),
            ..Default::default()
        };
        plugins.select("fixture");
        plugins.source = source.into();
        plugins.source_edited = true;
        plugins.trusted = true;
        plugins
    }

    #[test]
    fn a_confirmation_does_not_outlive_the_plugin_or_the_link_it_was_raised_for() {
        let mut plugins = ui(OTHER);
        assert!(plugins.next_admin_request("update").is_none());
        assert!(plugins.pending_confirmation().is_some());
        plugins.source = "https://github.com/third/repo".into();
        assert!(plugins.pending_confirmation().is_none(), "another link");
        plugins.source = OTHER.into();
        assert!(plugins.pending_confirmation().is_some());
        plugins.status["items"]
            .as_array_mut()
            .unwrap()
            .push(json!({"id":"second"}));
        plugins.selected = "second".into();
        assert!(plugins.pending_confirmation().is_none(), "another plugin");
        assert!(plugins.confirm().is_none(), "nothing valid to confirm");
    }
}

fn custom_image<'a>(appearance: &'a Value, state: Option<&str>) -> Option<&'a str> {
    match state {
        Some(state) => appearance["states"][state]["image"].as_str(),
        None => appearance["image"].as_str(),
    }
}
fn custom_text<'a>(appearance: &'a Value, state: Option<&str>) -> &'a str {
    match state {
        Some(state) => &appearance["states"][state]["text"],
        None => &appearance["text"],
    }
    .as_str()
    .unwrap_or_default()
}
#[cfg(test)]
mod image_priority_tests {
    use super::*;
    #[test]
    fn custom_image_uses_base_for_stateless_plugins_and_only_current_state_otherwise() {
        let appearance = serde_json::json!({"image":"base", "states":{"on":{"image":"active"},"off":{"image":null}}});
        assert_eq!(custom_image(&appearance, None), Some("base"));
        assert_eq!(custom_image(&appearance, Some("on")), Some("active"));
        assert_eq!(custom_image(&appearance, Some("off")), None);
    }
}
