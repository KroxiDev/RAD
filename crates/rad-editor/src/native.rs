use crate::{
    Request,
    backups::ExportFile,
    icons::Icons,
    session::{Board, Error, Inspection, Refresh, Selected, Session},
    transfer::{self, Download, Progress, Upload},
    worker::Worker,
};
use rad_client::{
    connection::{Client, Endpoint},
    response::Response,
};
use serde_json::{Value, json};
use std::{
    fs::File,
    path::PathBuf,
    time::{Duration, Instant},
};
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransferKind {
    Image,
    Restore,
    Export,
}
#[derive(Debug)]
pub enum Job {
    PluginApply(Request),
    CreateIndicator {
        slot: crate::plugins::IndicatorSlot,
        source: rad_api::VisualSource,
    },
    LinkedAction(crate::linked_actions::LinkedAction),
    PluginCatalog,
    Plugins,
    PluginForm {
        key: String,
        entity: Option<String>,
        target: crate::plugins::FormTarget,
    },
    PluginVisuals {
        ids: Vec<String>,
        revision: String,
    },
    Connect,
    Refresh {
        board: bool,
        overview: bool,
        selected: Option<Selected>,
    },
    Inspect(String),
    InspectAhead(String),
    FolderBoard(String),
    MoveFolder {
        revision: String,
        request: Request,
    },
    Request(Request),
    Save {
        ticket: u64,
        request: Request,
    },
    SaveIcon {
        state: Option<String>,
        button: String,
        ticket: u64,
        png: std::sync::Arc<Vec<u8>>,
        request: Request,
        /// What drew `png`, remembered on this computer once the image is stored.
        choice: crate::icon_library::Choice,
    },
    Theme,
    DropImages {
        tokens: Vec<String>,
        attempt: u8,
    },
    Transfer {
        path: PathBuf,
        kind: TransferKind,
    },
    /// Export to the private default backup folder, resolved on this worker.
    ExportBackup,
    TransferStep,
    /// Key pictures, read in the order given.
    Pictures(Vec<PictureRead>),
    /// Give `button` the icon of the application its top action opens, if it has no image.
    /// With `application`, only when that desktop entry is the one on top.
    AppIcon {
        button: String,
        application: Option<String>,
    },
}
pub enum Reply {
    Saved {
        ticket: u64,
        result: Box<Result<Reply, Error>>,
    },
    MachineFailed(Error),
    PluginApplied(Response),
    IndicatorAssignment(Result<(String, Response), Error>),
    PluginCatalog(Vec<crate::plugins::CatalogEntry>),
    Plugins {
        catalog: Vec<crate::plugins::CatalogEntry>,
        status: Value,
    },
    PluginForm {
        target: crate::plugins::FormTarget,
        loaded: crate::plugins::LoadedForm,
    },
    PluginVisuals {
        revision: String,
        visuals: Vec<crate::plugins::Visual>,
    },
    ImagesDropped(crate::icon_save::Cleanup),
    IconSaved {
        cleanup: crate::icon_save::Cleanup,
        button: String,
        ticket: u64,
        result: Result<Response, Error>,
    },
    Connected,
    /// The runtime is in recovery mode and refused a request that is not about plugins.
    RecoveryRequired,
    Refresh(Refresh),
    Inspection(Inspection),
    InspectedAhead(Inspection),
    Response {
        operation: String,
        response: Response,
    },
    Theme,
    Pictures(Vec<(String, PictureImage)>),
    FolderBoard(Board),
    MoveDestinationChanged,
    TransferProgress(u64),
    TransferFinished {
        image_token: Option<String>,
        kind: TransferKind,
        data: Value,
        path: Option<PathBuf>,
    },
    /// The key keeps its look: it has an image, or its application ships no usable icon.
    NoAppIcon,
}
/// The picture of a key: the key, its media reference and the revision it was seen at.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PictureRead {
    pub button: String,
    pub reference: String,
    pub revision: String,
}
pub enum PictureImage {
    Ready(crate::preview::Pixels),
    Broken,
    Unread,
}
/// Reads pictures one after another. One that cannot be read is reported missing; a lost
/// connection fails the whole read.
fn read_pictures<P: crate::session::Port>(
    pictures: Vec<PictureRead>,
    s: &mut Session<P>,
) -> Result<Reply, Error> {
    let mut read = Vec::with_capacity(pictures.len());
    for picture in pictures {
        let image =
            match s.media_bytes_for(&picture.button, &picture.revision, Some(&picture.reference)) {
                Ok(bytes) => bytes
                    .and_then(|bytes| crate::preview::decode(&bytes).ok())
                    .map_or(PictureImage::Broken, PictureImage::Ready),
                Err(error) if !s.is_open() => return Err(error),
                Err(_) => PictureImage::Unread,
            };
        read.push((picture.reference, image));
    }
    Ok(Reply::Pictures(read))
}
/// One question to the runtime about the options of a plugin field.
#[derive(Debug)]
pub struct OptionsJob {
    pub ticket: u64,
    pub request: Request,
}
pub struct OptionsEvent {
    pub ticket: u64,
    /// The `data` of an `ok` answer.
    pub result: Result<Value, Error>,
}
pub struct Event {
    /// A key paste, whose result controls selection of the replaced slot.
    pub paste: bool,
    pub plugin_apply: bool,
    pub plugin_admin: bool,
    pub plugin_manifest: bool,
    pub plugin_dependencies: bool,
    pub plugin_form: bool,
    pub plugin_visual: bool,
    pub background: bool,
    pub connected: bool,
    pub transfer_job: bool,
    pub result: Result<Reply, Error>,
}
enum Transfer {
    Upload(TransferKind, Upload<File>),
    Download(Download<ExportFile>),
}
fn begin_export(writer: ExportFile, s: &mut Session<Client>) -> Result<Transfer, Error> {
    let data = s
        .request(crate::Request::TransferBegin {
            kind: rad_api::TransferKind::Export,
            size: None,
        })?
        .data;
    let rad_api::ResponseData::Transfer(data) = data else {
        return Err(Error::protocol());
    };
    Ok(Transfer::Download(Download::new(writer, data.transfer_id)))
}
fn begin(path: PathBuf, kind: TransferKind, s: &mut Session<Client>) -> Result<Transfer, Error> {
    if kind == TransferKind::Export {
        let writer = ExportFile::at(path).map_err(|_| transfer::io_error())?;
        begin_export(writer, s)
    } else {
        upload(path, kind, s).map(|upload| Transfer::Upload(kind, upload))
    }
}
fn automatic_backup(s: &mut Session<Client>) -> Result<Transfer, Error> {
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .ok_or_else(transfer::io_error)?;
    let writer = ExportFile::automatic(&home, std::time::SystemTime::now())
        .map_err(|_| transfer::io_error())?;
    begin_export(writer, s)
}
/// Opens `path` and announces its upload; the runtime validates what arrives.
fn upload(
    path: PathBuf,
    kind: TransferKind,
    s: &mut Session<Client>,
) -> Result<Upload<File>, Error> {
    let file = File::open(path).map_err(|_| transfer::io_error())?;
    let meta = file.metadata().map_err(|_| transfer::io_error())?;
    let cap = if kind == TransferKind::Image {
        transfer::IMAGE_CAP
    } else {
        transfer::PACKAGE_CAP
    };
    if !meta.is_file() || meta.len() == 0 || meta.len() > cap {
        return Err(transfer::io_error());
    }
    let data = s
        .request(crate::Request::TransferBegin {
            kind: match kind {
                TransferKind::Image => rad_api::TransferKind::ImageImport,
                TransferKind::Restore => rad_api::TransferKind::Restore,
                TransferKind::Export => rad_api::TransferKind::Export,
            },
            size: Some(meta.len().to_string()),
        })?
        .data;
    let rad_api::ResponseData::Transfer(data) = data else {
        return Err(Error::protocol());
    };
    let id = data.transfer_id;
    Ok(Upload::new(file, id, meta.len()))
}
fn app_icon(
    button: &str,
    application: Option<&str>,
    icons: &Icons,
    s: &mut Session<Client>,
) -> Result<Reply, Error> {
    let inspection = s.inspect(button)?;
    let path = crate::icons::wanted(&inspection)
        .filter(|top| application.is_none_or(|expected| expected == *top))
        .and_then(|top| icons.find(top));
    let Some(path) = path else {
        return Ok(Reply::NoAppIcon);
    };
    let imported = upload(path, TransferKind::Image, s).and_then(|mut upload| {
        loop {
            if let Progress::Finished(data) = upload.step(s)? {
                return Ok(data);
            }
        }
    });
    let image = match imported {
        Ok(data) if data["media_ref"].is_string() => data["media_ref"].clone(),
        Ok(_) => return Err(Error::protocol()),
        Err(_) if s.is_open() => return Ok(Reply::NoAppIcon),
        Err(error) => return Err(error),
    };
    let appearance = application_appearance(&inspection.appearance, image);
    s.request(crate::Request::Edit {
        expected_revision: None,
        changes: vec![rad_api::Change::Set {
            id: button.into(),
            edit: rad_api::FieldEdit::Appearance(
                serde_json::from_value(appearance).map_err(|_| Error::protocol())?,
            ),
        }],
    })
    .map(|response| Reply::Response {
        operation: "edit".into(),
        response,
    })
}
fn step(active: &mut Option<Transfer>, s: &mut Session<Client>) -> Result<Reply, Error> {
    let started = Instant::now();
    let mut offset = 0;
    for _ in 0..64 {
        let transfer = active.as_mut().ok_or_else(Error::protocol)?;
        let result = match transfer {
            Transfer::Upload(_, u) => u.step(s),
            Transfer::Download(d) => d.step(s),
        };
        match result {
            Err(e) => {
                *active = None;
                return Err(e);
            }
            Ok(Progress::Chunk(n)) => offset = n,
            Ok(Progress::Finished(data)) => {
                let transfer = active.take().unwrap();
                let (kind, path, image_token) = match transfer {
                    Transfer::Upload(kind, upload) => (
                        kind,
                        None,
                        (kind == TransferKind::Image).then(|| upload.id().to_owned()),
                    ),
                    Transfer::Download(download) => {
                        let path = download
                            .into_inner()
                            .finish()
                            .map_err(|_| transfer::io_error())?;
                        (TransferKind::Export, Some(path), None)
                    }
                };
                return Ok(Reply::TransferFinished {
                    kind,
                    data,
                    path,
                    image_token,
                });
            }
        }
        if started.elapsed() >= Duration::from_millis(20) {
            break;
        }
    }
    Ok(Reply::TransferProgress(offset))
}
fn move_folder_reply<P: crate::session::Port>(
    session: &mut Session<P>,
    request: Request,
    revision: &str,
) -> Result<Reply, Error> {
    let Request::MoveFolder {
        id,
        parent_id,
        position,
    } = &request
    else {
        return Err(Error::protocol());
    };
    let target = session.request(Request::Get {
        id: parent_id.clone(),
    })?;
    let rad_api::ResponseData::Entity(entity) = target.data else {
        return Err(Error::protocol());
    };
    if entity.id != *parent_id
        || id == parent_id
        || entity.view_revision != revision
        || !matches!(entity.entity, rad_api::EntityFields::Folder(folder)
            if folder.slots.get(*position) == Some(&None))
    {
        return Ok(Reply::MoveDestinationChanged);
    }
    request_reply(session, request)
}

pub(crate) fn request_reply<P: crate::session::Port>(
    session: &mut Session<P>,
    request: Request,
) -> Result<Reply, Error> {
    let operation = request.operation().as_str().to_owned();
    let paste_source = match &request {
        Request::Duplicate {
            id, replace: true, ..
        } => Some(id.clone()),
        _ => None,
    };
    let response = session.request(request).map_err(|mut error| {
        if error.code == "not_found" && !error.unknown
            && let Some(id) = paste_source
        {
            error.cause = match session.request(Request::Get { id: id.clone() }) {
                Ok(response) if response.status == rad_api::Status::Ok
                    && matches!(&response.data, rad_api::ResponseData::Entity(entity) if entity.id == id) =>
                    Some("paste_destination_missing".into()),
                Err(source) if source.code == "not_found" && !source.unknown =>
                    Some("paste_source_missing".into()),
                _ => None,
            };
        }
        error
    })?;
    Ok(Reply::Response {
        operation,
        response,
    })
}

pub fn start(runtime: PathBuf) -> Worker<Job, Event> {
    start_with_clock(runtime, Instant::now)
}
pub fn start_with_clock(
    runtime: PathBuf,
    mut now: impl FnMut() -> Instant + Send + 'static,
) -> Worker<Job, Event> {
    let mut session: Option<Session<Client>> = None;
    let mut last_rpc = now();
    let mut active: Option<Transfer> = None;
    let icons = Icons::from_environment();
    let mut visual_epoch = String::new();
    let mut visual_revisions = std::collections::BTreeMap::new();
    Worker::spawn(move |job| {
        let (save_ticket, job) = match job {
            Job::Save { ticket, request } => (Some(ticket), Job::Request(request)),
            job => (None, job),
        };
        let machine = matches!(
            &job,
            Job::Request(Request::SetMachineSettings { .. } | Request::MachineSettings {})
        );
        let paste = matches!(&job, Job::Request(Request::Duplicate { replace: true, .. }));
        let plugin_apply = matches!(
            &job,
            Job::PluginApply(_) | Job::LinkedAction(_) | Job::CreateIndicator { .. }
        );
        let plugin_admin = matches!(&job,Job::Request(r) if r.operation().as_str()=="plugin_admin");
        let plugin_manifest = matches!(&job, Job::Request(Request::PluginManifest { .. }));
        let plugin_dependencies =
            matches!(&job,Job::Request(r) if r.operation().as_str()=="plugin_dependencies");
        let plugin_form = matches!(&job, Job::PluginForm { .. });
        let plugin_visual = matches!(&job, Job::PluginVisuals { .. });
        let background = matches!(
            &job,
            Job::InspectAhead(_) | Job::FolderBoard(_) | Job::Pictures(_)
        );
        let transfer_job = matches!(
            job,
            Job::Transfer { .. } | Job::ExportBackup | Job::TransferStep
        );
        // Only the plugin manager also answers `recovery_required`, so any other job
        // refused with it was refused by the runtime's recovery mode.
        let recovery_aware = match &job {
            Job::Request(request) => !request.operation().as_str().starts_with("plugin"),
            Job::Refresh { .. }
            | Job::Inspect(_)
            | Job::InspectAhead(_)
            | Job::FolderBoard(_)
            | Job::MoveFolder { .. }
            | Job::Pictures(_)
            | Job::AppIcon { .. }
            | Job::Transfer { .. }
            | Job::ExportBackup
            | Job::TransferStep => true,
            _ => false,
        };
        let uses_rpc = !matches!(job, Job::Theme);
        let ready = if uses_rpc
            && !matches!(job, Job::Connect)
            && active.is_none()
            && session.is_some()
            && now().saturating_duration_since(last_rpc) >= Duration::from_secs(30)
        {
            session = None;
            Client::connect(&runtime, Endpoint::Editor)
                .map(|client| {
                    session = Some(Session::new(client));
                })
                .map_err(|e| Error {
                    code: e.code.into(),
                    cause: None,
                    source_change: None,
                    unknown: false,
                })
        } else {
            Ok(())
        };
        if uses_rpc {
            last_rpc = now();
        }
        let result = ready.and_then(|()| match job {
            Job::Theme => Ok(Reply::Theme),
            Job::Connect => {
                active = None;
                visual_epoch.clear();
                visual_revisions.clear();
                match Client::connect(&runtime, Endpoint::Editor) {
                    Ok(client) => {
                        session = Some(Session::new(client));
                        Ok(Reply::Connected)
                    }
                    Err(e) => {
                        session = None;
                        Err(Error {
                            code: e.code.into(),
                            cause: None,
                            source_change: None,
                            unknown: false,
                        })
                    }
                }
            }
            other => match session.as_mut() {
                None => Err(Error {
                    code: "runtime_unavailable".into(),
                    cause: None,
                    source_change: None,
                    unknown: false,
                }),
                Some(s) => match other {
                    Job::PluginApply(request) => s.request(request).map(Reply::PluginApplied),
                    Job::CreateIndicator { slot, source } => {
                        s.request(slot.create()).and_then(|r| {
                            let rad_api::ResponseData::Applied(created) = r.data else {
                                return Err(Error::protocol());
                            };
                            if r.status != rad_api::Status::Applied || !created.changed {
                                return Err(Error::protocol());
                            }
                            Ok(Reply::IndicatorAssignment(slot.assign(
                                s,
                                &created.revision,
                                source,
                            )))
                        })
                    }
                    Job::LinkedAction(action) => action.publish(s).map(Reply::PluginApplied),
                    Job::PluginCatalog => s.plugin_catalog().map(Reply::PluginCatalog),
                    Job::Plugins => s.plugin_catalog().and_then(|catalog| {
                        s.request(crate::Request::PluginStatus {})
                            .map(|r| Reply::Plugins {
                                catalog,
                                status: serde_json::to_value(r.data).expect("typed plugin status"),
                            })
                    }),
                    Job::PluginForm {
                        key,
                        entity,
                        target,
                    } => {
                        let allowed = if let crate::plugins::FormTarget::AddAction(id) = &target {
                            s.inspect(id).and_then(|v| {
                                if crate::plugins::accepts_action(&v.actions) {
                                    Ok(())
                                } else {
                                    Err(Error {
                                        code: "operation_not_allowed".into(),
                                        cause: None,
                                        source_change: None,
                                        unknown: false,
                                    })
                                }
                            })
                        } else {
                            Ok(())
                        };
                        allowed
                            .and_then(|()| s.plugin_form(&key, entity.as_deref()))
                            .map(|loaded| Reply::PluginForm { target, loaded })
                    }
                    Job::PluginVisuals { ids, revision } => {
                        if visual_epoch != revision {
                            visual_revisions.clear();
                            visual_epoch = revision.clone();
                        }
                        visual_revisions.retain(|id, _| ids.contains(id));
                        s.plugin_visuals_isolated(&ids, &visual_revisions)
                            .map(|visuals| {
                                for v in &visuals {
                                    if v.has_image && v.availability != "unavailable" {
                                        visual_revisions.insert(v.id.clone(), v.revision.clone());
                                    } else {
                                        visual_revisions.remove(&v.id);
                                    }
                                }
                                Reply::PluginVisuals { revision, visuals }
                            })
                    }
                    Job::Refresh {
                        board,
                        overview,
                        selected,
                    } => s
                        .refresh_views(board, overview, selected.as_ref())
                        .map(Reply::Refresh),
                    Job::Inspect(id) => s.inspect(&id).map(Reply::Inspection),
                    Job::InspectAhead(id) => s.inspect(&id).map(Reply::InspectedAhead),
                    Job::FolderBoard(folder) => s.folder_board(&folder).map(Reply::FolderBoard),
                    Job::MoveFolder { revision, request } => {
                        move_folder_reply(s, request, &revision)
                    }
                    Job::Pictures(pictures) => read_pictures(pictures, s),
                    Job::SaveIcon {
                        state,
                        button,
                        ticket,
                        png,
                        request,
                        choice,
                    } => {
                        let result = if active.is_some() {
                            Err(crate::icon_save::Failed::from(Error {
                                code: "busy".into(),
                                cause: None,
                                source_change: None,
                                unknown: false,
                            }))
                        } else {
                            crate::icon_save::save_to_state(
                                s,
                                &button,
                                state.as_deref(),
                                &png,
                                request,
                            )
                        };
                        if let Ok(saved) = &result
                            && let Some(path) = crate::icon_memory::default_path()
                            && let Err(error) =
                                crate::icon_memory::remember(&path, &saved.image, choice)
                        {
                            eprintln!("RAD icon choice not remembered: {error}");
                        }
                        Ok(Reply::IconSaved {
                            cleanup: result
                                .as_ref()
                                .err()
                                .map(|failure| failure.cleanup.clone())
                                .unwrap_or_default(),
                            button,
                            ticket,
                            result: result
                                .map(|saved| saved.response)
                                .map_err(|failure| *failure.error),
                        })
                    }
                    Job::DropImages { tokens, attempt } => {
                        Ok(Reply::ImagesDropped(if attempt >= 4 {
                            crate::icon_save::Cleanup {
                                disconnect: true,
                                ..Default::default()
                            }
                        } else {
                            crate::icon_save::drop_images(s, tokens)
                        }))
                    }
                    Job::Request(request) => request_reply(s, request),
                    Job::Transfer { path, kind } => {
                        if active.is_some() {
                            Err(Error {
                                code: "busy".into(),
                                cause: None,
                                source_change: None,
                                unknown: false,
                            })
                        } else {
                            begin(path, kind, s).map(|t| {
                                active = Some(t);
                                Reply::TransferProgress(0)
                            })
                        }
                    }
                    Job::ExportBackup => {
                        if active.is_some() {
                            Err(Error {
                                code: "busy".into(),
                                cause: None,
                                source_change: None,
                                unknown: false,
                            })
                        } else {
                            automatic_backup(s).map(|transfer| {
                                active = Some(transfer);
                                Reply::TransferProgress(0)
                            })
                        }
                    }
                    Job::TransferStep => step(&mut active, s),
                    Job::AppIcon { .. } if active.is_some() => Ok(Reply::NoAppIcon),
                    Job::AppIcon {
                        button,
                        application,
                    } => app_icon(&button, application.as_deref(), &icons, s),
                    _ => unreachable!(),
                },
            },
        });
        let cleanup_disconnect = match &result {
            Ok(Reply::ImagesDropped(cleanup)) | Ok(Reply::IconSaved { cleanup, .. }) => {
                cleanup.disconnect
            }
            _ => false,
        };
        if cleanup_disconnect {
            session = None;
            active = None;
        }
        let result = match result {
            Err(error) if machine => Ok(Reply::MachineFailed(error)),
            Err(error) if recovery_aware && error.code == "recovery_required" => {
                Ok(Reply::RecoveryRequired)
            }
            other => other,
        };
        let result = match save_ticket {
            Some(ticket) => Ok(Reply::Saved {
                ticket,
                result: Box::new(result),
            }),
            None => result,
        };
        Event {
            paste,
            plugin_apply,
            plugin_admin,
            plugin_manifest,
            plugin_dependencies,
            plugin_form,
            plugin_visual,
            background,
            connected: session.as_ref().is_some_and(Session::is_open),
            transfer_job,
            result,
        }
    })
}

const OPTIONS_IDLE: Duration = Duration::from_secs(30);

pub fn start_options(runtime: PathBuf) -> Worker<OptionsJob, OptionsEvent> {
    start_options_idle(runtime, OPTIONS_IDLE)
}
/// [`start_options`] with the idle time after which its connection is replaced.
pub fn start_options_idle(runtime: PathBuf, idle: Duration) -> Worker<OptionsJob, OptionsEvent> {
    let mut connection: Option<(Session<Client>, Instant)> = None;
    Worker::spawn(move |job: OptionsJob| ask_options(&runtime, idle, &mut connection, job))
}
pub fn start_action_names(runtime: PathBuf) -> Worker<OptionsJob, OptionsEvent> {
    Worker::spawn(move |job: OptionsJob| ask_options(&runtime, OPTIONS_IDLE, &mut None, job))
}
fn ask_options(
    runtime: &std::path::Path,
    idle: Duration,
    connection: &mut Option<(Session<Client>, Instant)>,
    job: OptionsJob,
) -> OptionsEvent {
    let result = options_session(runtime, idle, connection)
        .and_then(|session| session.request(job.request))
        .and_then(|response| serde_json::to_value(response.data).map_err(|_| Error::protocol()));
    OptionsEvent {
        ticket: job.ticket,
        result,
    }
}
fn options_session<'a>(
    runtime: &std::path::Path,
    idle: Duration,
    connection: &'a mut Option<(Session<Client>, Instant)>,
) -> Result<&'a mut Session<Client>, Error> {
    if connection
        .as_ref()
        .is_none_or(|(session, used)| !session.is_open() || used.elapsed() >= idle)
    {
        *connection = None;
        let client = Client::connect(runtime, Endpoint::Editor).map_err(|e| Error {
            code: e.code.into(),
            cause: None,
            source_change: None,
            unknown: false,
        })?;
        *connection = Some((Session::new(client), Instant::now()));
    }
    let (session, used) = connection.as_mut().expect("connected above");
    *used = Instant::now();
    Ok(session)
}

fn application_appearance(
    appearance: &serde_json::Value,
    image: serde_json::Value,
) -> serde_json::Value {
    json!({"text":appearance["text"],"image":image,"states":appearance.get("states").cloned().unwrap_or_else(|| json!({}))})
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_folder_move_requires_the_same_destination_and_a_still_empty_slot() {
        use rad_api::{ResponseData, Status};
        struct Runtime {
            id: &'static str,
            revision: &'static str,
            slots: Value,
            moved: bool,
        }
        impl crate::session::Port for &mut Runtime {
            fn call(
                &mut self,
                request: Request,
            ) -> Result<Response, rad_client::connection::Failure> {
                let (status, data) = match request {
                    Request::Get { id } if id == "f4" => {
                        let folder = serde_json::from_value(json!({
                            "visibility":"visible", "id":self.id, "kind":"folder",
                            "fields":{"name":"Studio","parent_id":"f1","entry_button_id":"b2","slots":self.slots},
                            "view_revision":self.revision,"sections":[]
                        })).unwrap();
                        (Status::Ok, ResponseData::Entity(folder))
                    }
                    Request::MoveFolder {
                        id,
                        parent_id,
                        position: 1,
                    } => {
                        assert_eq!(id, "f2");
                        assert_eq!(parent_id, "f4");
                        assert!(!self.moved);
                        self.moved = true;
                        let applied = rad_api::Applied {
                            changed: true,
                            revision: "4".into(),
                        };
                        (Status::Applied, ResponseData::Applied(applied))
                    }
                    other => panic!("unexpected request {other:?}"),
                };
                Ok(Response {
                    v: 1,
                    id: None,
                    session_id: None,
                    status,
                    data,
                    error: None,
                })
            }
        }
        for (id, revision, slots, allowed) in [
            (
                "f4",
                "3",
                json!([null,{"visibility":"visible","id":"b8"}]),
                false,
            ),
            ("f4", "3", json!([null,{"visibility":"restricted"}]), false),
            ("f9", "3", json!([null, null]), false),
            ("f4", "4", json!([null, null]), false),
            ("f4", "3", json!([null]), false),
            ("f4", "3", json!([null, null]), true),
        ] {
            let mut runtime = Runtime {
                id,
                revision,
                slots,
                moved: false,
            };
            let request = Request::MoveFolder {
                id: "f2".into(),
                parent_id: "f4".into(),
                position: 1,
            };
            let reply = move_folder_reply(&mut Session::new(&mut runtime), request, "3");
            assert_eq!(
                runtime.moved, allowed,
                "unexpected move into {id} with slots {}",
                runtime.slots
            );
            if allowed {
                assert!(matches!(reply, Ok(Reply::Response { .. })));
            } else {
                assert!(matches!(reply, Ok(Reply::MoveDestinationChanged)));
            }
        }
    }

    #[test]
    fn machine_failures_keep_their_identity_including_recovery_required() {
        use std::{
            io::{Read, Write},
            os::unix::{fs::PermissionsExt, net::UnixListener},
        };
        let root = std::env::temp_dir().join(format!("rad-machine-errors-{}", std::process::id()));
        std::fs::create_dir(&root).unwrap();
        std::fs::set_permissions(&root, std::fs::Permissions::from_mode(0o700)).unwrap();
        let dir = root.join("rad");
        std::fs::create_dir(&dir).unwrap();
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).unwrap();
        let socket = dir.join("editor.sock");
        let listener = UnixListener::bind(&socket).unwrap();
        std::fs::set_permissions(&socket, std::fs::Permissions::from_mode(0o600)).unwrap();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(3)))
                .unwrap();
            let session = "00000000000000000000000000000001";
            let mut number = 0;
            loop {
                let mut header = [0; 4];
                if stream.read_exact(&mut header).is_err() {
                    break;
                }
                let mut bytes = vec![0; u32::from_be_bytes(header) as usize];
                stream.read_exact(&mut bytes).unwrap();
                let request: Value = serde_json::from_slice(&bytes).unwrap();
                let hello = request["op"] == "hello";
                let code = if number < 2 {
                    "storage_error"
                } else {
                    "recovery_required"
                };
                let response = json!({"v":1,"id":request["id"],"session_id":session,
                    "status":if hello {"ok"} else {"error"},
                    "data":if hello {json!({"protocol":1,"session_id":session,
                        "limits":serde_json::from_str::<Value>(include_str!("../../rad-api/vectors/limits-v1.json")).unwrap(),"capabilities":[]})} else {Value::Null},
                    "error":if hello {Value::Null} else {json!({"code":code,"message":"synthetic machine failure","details":{},"outcome":"not_applied"})}});
                let bytes = serde_json::to_vec(&response).unwrap();
                stream
                    .write_all(&(bytes.len() as u32).to_be_bytes())
                    .unwrap();
                stream.write_all(&bytes).unwrap();
                if !hello {
                    number += 1;
                }
            }
        });
        let mut worker = start(root.clone());
        worker.submit(Job::Connect).unwrap();
        assert!(matches!(
            worker.receive().ready().unwrap().result,
            Ok(Reply::Connected)
        ));
        for code in ["storage_error", "recovery_required"] {
            for request in [
                Request::MachineSettings {},
                crate::machine::Change::start_with_session(true).request(),
            ] {
                worker.submit(Job::Request(request)).unwrap();
                let event = worker.receive().ready().unwrap();
                assert!(event.connected);
                assert!(
                    matches!(event.result, Ok(Reply::MachineFailed(error)) if error.code == code && !error.unknown)
                );
            }
        }
        worker.submit(Job::Request(Request::Status {})).unwrap();
        assert!(matches!(
            worker.receive().ready().unwrap().result,
            Ok(Reply::RecoveryRequired)
        ));
        drop(worker);
        server.join().unwrap();
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn application_icon_keeps_state_faces() {
        let appearance = json!({"text":"Base","image":null,"states":{"muted":{"text":"Quiet","image":"state-image"}}});
        let changed = application_appearance(&appearance, json!("application-image"));
        assert_eq!(changed["states"], appearance["states"]);
        assert_eq!(changed["image"], "application-image");
    }
}
