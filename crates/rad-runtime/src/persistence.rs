//! One serialized persistence lane, plus at most one Authority operation already started.
use crate::{
    storage::{Job, JobId, ResultValue, StorageWorker, WorkerError},
    transfers::{self, Context, Metadata, Operation, Output, Transfers},
};
use rad_authority::{Authority, CommitId, Effect, Outcome, RequestId};
use rad_store::{CommitOutcome, Store};
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    sync::Arc,
};
#[derive(Clone, Copy)]
enum Active {
    Authority {
        job: JobId,
        commit: CommitId,
        reading: bool,
    },
    Transfer(JobId),
    Cleanup {
        job: JobId,
        request: Option<RequestId>,
    },
}
impl Active {
    fn job(self) -> JobId {
        match self {
            Self::Authority { job, .. } | Self::Transfer(job) | Self::Cleanup { job, .. } => job,
        }
    }
}
#[derive(PartialEq)]
enum BindingState {
    Bound,
    InFlight,
    Release,
    PrepareAgain,
}
struct Binding {
    connection: u64,
    token: String,
    state: BindingState,
}
type TransferResult = (JobId, Result<Output, transfers::Error>);
pub struct Persistence {
    worker: StorageWorker,
    active: Option<Active>,
    deferred: Option<(CommitId, Job)>,
    transfer_result: Option<TransferResult>,
    bindings: BTreeMap<RequestId, Binding>,
    released: Vec<String>,
    unbound: BTreeSet<String>,
    unbound_active: Option<String>,
}
impl Persistence {
    pub fn can_submit_transfer(&self) -> bool {
        self.active.is_none()
            && self.deferred.is_none()
            && self.transfer_result.is_none()
            && self.released.len() < 2
            && self.unbound.is_empty()
            && !self
                .bindings
                .values()
                .any(|b| matches!(b.state, BindingState::Release | BindingState::PrepareAgain))
    }
    /// Retained preflight for which no Authority ticket could be bound. At most
    /// two lease handles, not an external job FIFO. Cleanup happens via poll.
    pub fn release_unbound(&mut self, transfer_id: String) -> Result<(), WorkerError> {
        if self.unbound.contains(&transfer_id) {
            return Ok(());
        }
        if self.unbound.len() >= 2 || self.bindings.values().any(|b| b.token == transfer_id) {
            return Err(WorkerError::Busy);
        }
        if !self.transfer_metadata().is_some_and(|m| {
            m.handles
                .iter()
                .any(|h| h.transfer_id == transfer_id && h.pending)
        }) {
            return Err(WorkerError::Unavailable);
        }
        self.unbound.insert(transfer_id);
        Ok(())
    }

    fn from_worker(worker: StorageWorker) -> Self {
        Self {
            worker,
            active: None,
            deferred: None,
            transfer_result: None,
            bindings: BTreeMap::new(),
            released: vec![],
            unbound: BTreeSet::new(),
            unbound_active: None,
        }
    }
    pub fn new(store: Store, wake: Arc<mio::Waker>) -> Result<Self, WorkerError> {
        Ok(Self::from_worker(StorageWorker::spawn(store, wake)?))
    }
    pub fn with_transfers(
        store: Store,
        transfers: Transfers,
        wake: Arc<mio::Waker>,
    ) -> Result<Self, WorkerError> {
        Ok(Self::from_worker(StorageWorker::with_transfers(
            store, transfers, wake,
        )?))
    }
    pub fn submit_transfer(
        &mut self,
        context: Context,
        operation: Operation,
    ) -> Result<JobId, WorkerError> {
        if !self.can_submit_transfer() {
            return Err(WorkerError::Busy);
        }
        let id = self.worker.submit(Job::Transfer { context, operation })?;
        self.active = Some(Active::Transfer(id));
        Ok(id)
    }
    pub fn take_transfer(&mut self) -> Option<TransferResult> {
        self.transfer_result.take()
    }
    pub fn transfer_metadata(&self) -> Option<&Metadata> {
        self.worker.transfer_metadata()
    }
    pub fn take_released(&mut self) -> Vec<String> {
        std::mem::take(&mut self.released)
    }
    pub fn bind_media(
        &mut self,
        request: RequestId,
        connection: u64,
        transfer_id: String,
    ) -> Result<(), WorkerError> {
        if self.bindings.len() >= 2
            || self.bindings.contains_key(&request)
            || self.bindings.values().any(|b| b.token == transfer_id)
            || self.unbound.contains(&transfer_id)
        {
            return Err(WorkerError::Busy);
        }
        let valid = self.transfer_metadata().is_some_and(|m| {
            m.handles
                .iter()
                .any(|h| h.transfer_id == transfer_id && h.connection == connection && h.pending)
        });
        if !valid {
            return Err(WorkerError::Unavailable);
        }
        self.bindings.insert(
            request,
            Binding {
                connection,
                token: transfer_id,
                state: BindingState::Bound,
            },
        );
        Ok(())
    }
    /// For an Authority ticket removed before starting (e.g. connection gone).
    /// Started bindings are never cancelled. Cleanup is scheduled by poll on worker.
    pub fn release_media(&mut self, request: RequestId) {
        if let Some(b) = self.bindings.get_mut(&request)
            && b.state == BindingState::Bound
        {
            b.state = BindingState::Release;
        }
    }
    pub fn route(&mut self, actor: &mut Authority, effects: Vec<Effect>) -> Vec<Effect> {
        let mut queue: VecDeque<_> = effects.into();
        let mut output = vec![];
        while let Some(effect) = queue.pop_front() {
            let (commit, job) = match effect {
                Effect::Persist { id, candidate, .. } => {
                    let binding = actor
                        .commit_request(id)
                        .and_then(|r| self.bindings.get_mut(&r));
                    let job = if let Some(b) = binding {
                        b.state = BindingState::InFlight;
                        Job::CommitMedia {
                            candidate,
                            connection: b.connection,
                            transfer_id: b.token.clone(),
                        }
                    } else {
                        Job::Commit(candidate)
                    };
                    (id, job)
                }
                Effect::ReadRevision { id, revision } => (id, Job::ReadRevision(revision)),
                Effect::Reconcile { id } => (id, Job::Reconcile),
                Effect::Collect { id, roots } => (id, Job::Collect(roots)),
                other => {
                    if let Effect::Rejected { request, reason } = &other {
                        if matches!(reason, rad_authority::Rejection::ViewChanged) {
                            if let Some(binding) = self.bindings.get_mut(request)
                                && binding.state == BindingState::Bound
                            {
                                binding.state = BindingState::PrepareAgain;
                                continue;
                            }
                        } else {
                            self.release_media(*request);
                        }
                    }
                    output.push(other);
                    continue;
                }
            };
            // Authority emits one outstanding storage operation. Preserve its owned candidate
            // while an unrelated transfer/cleanup is in flight, not a queue of new commands.
            if self.deferred.is_none() {
                self.deferred = Some((commit, job));
            } else {
                queue.extend(Self::failed(
                    actor,
                    commit,
                    matches!(job, Job::ReadRevision(_)),
                ));
            }
        }
        let next = self.drive(actor);
        if !next.is_empty() {
            output.extend(self.route(actor, next));
        }
        output
    }
    fn failed(actor: &mut Authority, commit: CommitId, reading: bool) -> Vec<Effect> {
        if reading {
            actor.loaded(commit, Err(()))
        } else {
            actor.complete(commit, Outcome::RecoveryRequired)
        }
    }
    fn start_authority(
        &mut self,
        actor: &mut Authority,
        commit: CommitId,
        job: Job,
    ) -> Vec<Effect> {
        let reading = matches!(job, Job::ReadRevision(_));
        match self.worker.try_submit(job) {
            Ok(job) => {
                self.active = Some(Active::Authority {
                    job,
                    commit,
                    reading,
                });
                vec![]
            }
            Err((WorkerError::Busy, job)) => {
                self.deferred = Some((commit, *job));
                vec![]
            }
            Err((WorkerError::Unavailable, _)) => Self::failed(actor, commit, reading),
        }
    }
    fn drive(&mut self, actor: &mut Authority) -> Vec<Effect> {
        if self.active.is_some() {
            return vec![];
        }
        let preparing = self
            .bindings
            .iter()
            .find(|(_, b)| b.state == BindingState::PrepareAgain);
        if preparing.is_none()
            && let Some((commit, job)) = self.deferred.take()
        {
            return self.start_authority(actor, commit, job);
        }
        if let Some((&request, binding)) = preparing.or_else(|| {
            self.bindings
                .iter()
                .find(|(_, b)| b.state == BindingState::Release)
        }) {
            let cleanup = if binding.state == BindingState::PrepareAgain {
                Job::UnretainImages {
                    transfer_id: binding.token.clone(),
                }
            } else {
                Job::ReleaseMedia {
                    transfer_id: binding.token.clone(),
                }
            };
            match self.worker.submit(cleanup) {
                Ok(job) => {
                    self.active = Some(Active::Cleanup {
                        job,
                        request: Some(request),
                    })
                }
                Err(WorkerError::Unavailable) => return self.finish_cleanup(Some(request)),
                Err(WorkerError::Busy) => {}
            }
        }
        if self.active.is_none()
            && let Some(token) = self.unbound.iter().next().cloned()
        {
            match self.worker.submit(Job::ReleaseMedia {
                transfer_id: token.clone(),
            }) {
                Ok(job) => {
                    self.unbound_active = Some(token);
                    self.active = Some(Active::Cleanup { job, request: None });
                }
                Err(WorkerError::Unavailable) => self.unbound.clear(),
                Err(WorkerError::Busy) => {}
            }
        }
        vec![]
    }
    fn finish_cleanup(&mut self, request: Option<RequestId>) -> Vec<Effect> {
        let Some(request) = request else {
            if let Some(token) = self.unbound_active.take() {
                self.unbound.remove(&token);
            }
            return vec![];
        };
        if self
            .bindings
            .remove(&request)
            .is_some_and(|binding| binding.state == BindingState::PrepareAgain)
        {
            vec![Effect::Rejected {
                request,
                reason: rad_authority::Rejection::ViewChanged,
            }]
        } else {
            vec![]
        }
    }
    pub fn poll(&mut self, actor: &mut Authority) -> Vec<Effect> {
        let Some(active) = self.active else {
            let effects = self.drive(actor);
            return self.route(actor, effects);
        };
        let completion = match self.worker.take() {
            Ok(None) => return vec![],
            other => other,
        };
        self.active = None;
        let effects = match completion {
            Ok(Some((id, value))) if id == active.job() => match (active, value) {
                (Active::Authority { commit, .. }, ResultValue::Commit(outcome)) => {
                    actor.complete(commit, outcome_from_store(outcome))
                }
                (
                    Active::Authority { commit, .. },
                    ResultValue::Collected { outcome, registry },
                ) => actor.collected(commit, outcome_from_store(outcome), registry),
                (Active::Authority { commit, .. }, ResultValue::Revision(data)) => {
                    actor.loaded(commit, data.map_err(|_| ()))
                }
                (Active::Transfer(job), ResultValue::Transfer(result)) => {
                    self.transfer_result = Some((job, result));
                    vec![]
                }
                (Active::Cleanup { request, .. }, ResultValue::Released(_)) => {
                    self.finish_cleanup(request)
                }
                _ => self.lost(actor, active),
            },
            _ => self.lost(actor, active),
        };
        let released = self.worker.take_released();
        self.bindings.retain(|_, b| !released.contains(&b.token));
        self.released.extend(released);
        self.route(actor, effects)
    }
    fn lost(&mut self, actor: &mut Authority, active: Active) -> Vec<Effect> {
        match active {
            Active::Authority {
                commit, reading, ..
            } => Self::failed(actor, commit, reading),
            Active::Transfer(job) => {
                self.transfer_result = Some((job, Err(transfers::Error::Io)));
                vec![]
            }
            Active::Cleanup { request, .. } => self.finish_cleanup(request),
        }
    }
}
fn outcome_from_store(value: CommitOutcome) -> Outcome {
    match value {
        CommitOutcome::Applied { revision, changed } => Outcome::Applied { revision, changed },
        CommitOutcome::NotApplied(rad_store::StoreError::Capacity) => {
            Outcome::ResourceExhausted(rad_authority::ResourceLimit::StorageCapacity)
        }
        CommitOutcome::NotApplied(_) => Outcome::NotApplied,
        CommitOutcome::Uncertain { .. } => Outcome::Uncertain,
    }
}

#[cfg(all(test, feature = "fixture-tests"))]
#[test]
fn the_view_rejection_does_not_wait_for_the_next_commit_or_share_its_uncertainty() {
    use crate::storage::fixture::{Control, Fault};
    use rad_authority::{Command, Rejection};
    use rad_core::configuration::{Edit, Origin, SettingsData};
    use std::time::Duration;

    let path = std::env::temp_dir().join(format!("rad-cleanup-loss-{}", std::process::id()));
    std::fs::create_dir(&path).unwrap();
    let boot = crate::bootstrap::open(&path.join("data"), 57.try_into().unwrap(), 0).unwrap();
    let mut actor = boot.authority;
    let mut area = Transfers::create(&path.join("transfers"), 57).unwrap();
    let context = Context {
        connection: 1,
        origin: Origin::Editor,
        now_ms: 0,
    };
    let mut run = |op| area.execute_with(None, context, op).unwrap();
    let png = include_bytes!("../../../plugins/audio/icons/microphone-muted.png");
    let Output::Begun { transfer_id } = run(Operation::Begin {
        kind: transfers::Kind::ImageImport,
        size: Some(png.len() as u64),
        export_revision: None,
        export_snapshot: None,
    }) else {
        panic!()
    };
    run(Operation::Write {
        transfer_id: transfer_id.clone(),
        offset: 0,
        bytes: png.to_vec(),
    });
    let Output::ImagePrepared { media_ref } = run(Operation::Finish { transfer_id }) else {
        panic!()
    };
    let Output::Retained { transfer_id } = run(Operation::RetainImage { media_ref }) else {
        panic!()
    };

    let mut control = Control::install(Fault::LostAfterCommit);
    let mut poll = mio::Poll::new().unwrap();
    let wake = Arc::new(mio::Waker::new(poll.registry(), mio::Token(1)).unwrap());
    let mut lane = Persistence::with_transfers(boot.store, area, wake.clone()).unwrap();
    let stale = actor.reserve(1, Origin::Editor).unwrap();
    let rejected = stale.request();
    lane.bind_media(rejected, 1, transfer_id).unwrap();
    let mut effects = actor.submit(
        stale,
        Command::CheckedEdits {
            expected_revision: actor.view_revision(Origin::Editor).unwrap().value() + 1,
            steps: vec![],
        },
    );
    let edit = actor.reserve(2, Origin::Editor).unwrap();
    let committing = edit.request();
    effects.extend(actor.submit(
        edit,
        vec![Edit::SetSettings(SettingsData {
            brightness_percent: 37,
            ..SettingsData::default()
        })],
    ));
    assert!(lane.route(&mut actor, effects).is_empty());
    let timeout = Duration::from_secs(3);
    let mut events = mio::Events::with_capacity(1);
    poll.poll(&mut events, Some(timeout)).unwrap();
    let mut results = lane.poll(&mut actor);
    assert!(
        matches!(results.as_slice(), [Effect::Rejected { request, reason: Rejection::ViewChanged }] if *request == rejected),
        "view rejection blocked behind the next commit"
    );
    assert!(actor.finish(rejected));
    assert!(matches!(
        control.entered.recv_timeout(timeout).unwrap(),
        CommitOutcome::Applied { .. }
    ));
    control.release();
    poll.poll(&mut events, Some(timeout)).unwrap();
    control.resources_dropped();
    results.extend(lane.poll(&mut actor));
    results.extend(lane.poll(&mut actor));
    std::fs::remove_dir_all(path).unwrap();
    let mut unknown = vec![];
    let mut view_changed = vec![];
    for effect in results {
        match effect {
            Effect::Unknown { request } => unknown.push(request),
            Effect::Rejected {
                request,
                reason: Rejection::ViewChanged,
            } => view_changed.push(request),
            _ => {}
        }
    }
    assert_eq!(unknown, [committing]);
    assert_eq!(view_changed, [rejected]);
    assert_eq!(control.count(), 1);
}
