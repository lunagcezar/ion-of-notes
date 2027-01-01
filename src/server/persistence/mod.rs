//! Persistence adapter coordination, worker queue and durability barriers.

use std::io;
use std::sync::{
    Arc,
    atomic::{AtomicU8, AtomicU64, AtomicUsize, Ordering},
    mpsc::{self, SyncSender},
};
use std::{thread, time::Duration};

use super::{PendingPersistenceRecovery, WorkspaceServer};
use crate::cluster::{
    ClusterEvent, ClusterFailure, ClusterMutationIdentity, ClusterMutationOutcome,
    ClusterPublication, CommittedMutationResource,
};
use crate::collab::CollabState;
use crate::lock::LockExt;
use crate::model::Workspace;
use crate::store::{ClusterCrdtChanges, ClusterDocumentStore, CollabStore, WorkspaceStore};

mod outcomes;
mod snapshots;
pub(super) use outcomes::PendingMutation;
use snapshots::{PersistSelection, persist_workspace, run_persist_job};

/// Persistence state visible to request admission. Once a failed write may
/// have left memory ahead of storage, mutations stay blocked until a coherent
/// reload and worker acknowledgement confirm the durable snapshot (spec 0731).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum PersistenceHealth {
    Healthy = 0,
    ReloadRequired = 1,
    RecoveryFailed = 2,
    OutcomeUnknown = 3,
}

impl PersistenceHealth {
    fn from_u8(value: u8) -> Self {
        match value {
            0 => Self::Healthy,
            1 => Self::ReloadRequired,
            2 => Self::RecoveryFailed,
            _ => Self::OutcomeUnknown,
        }
    }
}

/// The injected workspace and collaboration persistence ports.
pub(super) struct Persistence {
    pub(super) workspace_store: Arc<dyn WorkspaceStore>,
    pub(super) collab_store: Arc<dyn CollabStore>,
    pub(super) snapshot_store: Option<Arc<dyn crate::store::SnapshotStore>>,
    pub(super) cluster_documents: Option<Arc<dyn ClusterDocumentStore>>,
    pub(super) async_writer: Option<AsyncPersist>,
    pub(super) health: AtomicU8,
    pub(super) flush_timeout_millis: AtomicU64,
}

/// Shared store handles moved into the background persistence worker.
#[derive(Clone)]
struct PersistStores {
    workspace: Arc<dyn WorkspaceStore>,
    collab: Arc<dyn CollabStore>,
    snapshot: Option<Arc<dyn crate::store::SnapshotStore>>,
}

/// Workspace version confirmed by a successful background write.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DurableRevision {
    pub workspace_version: u64,
}

pub(crate) type FlushResult = std::io::Result<Option<DurableRevision>>;

enum DurableReload {
    RolledBack,
    CommitConfirmed(Box<ClusterMutationOutcome>),
    OutcomeUnknown,
}

const RECOVERY_PROBE_TIMEOUT: Duration = Duration::from_millis(250);
const RECOVERY_RETRY_TIMEOUT: Duration = Duration::from_secs(2);

const PERSIST_QUEUE_CAPACITY: usize = 64;

enum PersistJob {
    Write(Box<PersistWrite>, Option<SyncSender<std::io::Result<()>>>),
    Collaboration(Box<CollabState>, SyncSender<io::Result<()>>),
    Flush(SyncSender<FlushResult>),
    Barrier(SyncSender<WorkerBarrier>),
    RecoveryConfirmed {
        workspace_version: u64,
        ack: SyncSender<io::Result<()>>,
    },
}

struct WorkerBarrier {
    durable: Option<DurableRevision>,
}

struct PersistWrite {
    workspace: Workspace,
    collab: CollabState,
    page_id: Option<String>,
    block_id: Option<String>,
    outcome: Option<ClusterMutationOutcome>,
}

pub(super) struct AsyncPersist {
    tx: Option<SyncSender<PersistJob>>,
    failures: Arc<AtomicU64>,
    failed: Arc<std::sync::atomic::AtomicBool>,
    queued: Arc<AtomicUsize>,
    handle: Option<thread::JoinHandle<()>>,
}

impl AsyncPersist {
    fn send(&self, job: PersistJob) -> std::io::Result<()> {
        let sender = self.sender()?;
        self.queued.fetch_add(1, Ordering::Relaxed);
        sender.send(job).map_err(|_| {
            self.queued.fetch_sub(1, Ordering::Relaxed);
            persistence_worker_stopped()
        })
    }

    #[cfg(any(feature = "desktop", feature = "android"))]
    fn try_send(&self, job: PersistJob) -> io::Result<()> {
        match self.try_enqueue(self.sender()?, job) {
            Ok(()) => Ok(()),
            Err(mpsc::TrySendError::Full(_)) => Err(io::ErrorKind::WouldBlock.into()),
            Err(mpsc::TrySendError::Disconnected(_)) => Err(persistence_worker_stopped()),
        }
    }

    fn try_enqueue(
        &self,
        sender: &SyncSender<PersistJob>,
        job: PersistJob,
    ) -> Result<(), mpsc::TrySendError<PersistJob>> {
        self.queued.fetch_add(1, Ordering::Relaxed);
        let result = sender.try_send(job);
        if result.is_err() {
            self.queued.fetch_sub(1, Ordering::Relaxed);
        }
        result
    }

    fn sender(&self) -> std::io::Result<&SyncSender<PersistJob>> {
        self.tx.as_ref().ok_or_else(persistence_worker_stopped)
    }

    fn flush(&self, timeout: Duration) -> FlushResult {
        use mpsc::{RecvTimeoutError, TrySendError};
        let start = std::time::Instant::now();
        let (ack, wait) = mpsc::sync_channel(1);
        let mut job = PersistJob::Flush(ack);
        let sender = self.sender()?;
        loop {
            match self.try_enqueue(sender, job) {
                Ok(()) => break,
                Err(TrySendError::Disconnected(_)) => return Err(persistence_worker_stopped()),
                Err(TrySendError::Full(pending)) => {
                    let remaining = timeout.saturating_sub(start.elapsed());
                    if remaining.is_zero() {
                        return Err(persistence_flush_timeout());
                    }
                    thread::sleep(remaining.min(Duration::from_millis(5)));
                    job = pending;
                }
            }
        }
        wait.recv_timeout(timeout.saturating_sub(start.elapsed()))
            .map_err(|error| match error {
                RecvTimeoutError::Timeout => persistence_flush_timeout(),
                RecvTimeoutError::Disconnected => persistence_worker_stopped(),
            })?
    }

    fn barrier(&self, timeout: Duration) -> io::Result<WorkerBarrier> {
        use mpsc::{RecvTimeoutError, TrySendError};
        let start = std::time::Instant::now();
        let (ack, wait) = mpsc::sync_channel(1);
        let mut job = PersistJob::Barrier(ack);
        let sender = self.sender()?;
        loop {
            match self.try_enqueue(sender, job) {
                Ok(()) => break,
                Err(TrySendError::Disconnected(_)) => return Err(persistence_worker_stopped()),
                Err(TrySendError::Full(pending)) => {
                    let remaining = timeout.saturating_sub(start.elapsed());
                    if remaining.is_zero() {
                        return Err(persistence_flush_timeout());
                    }
                    thread::sleep(remaining.min(Duration::from_millis(5)));
                    job = pending;
                }
            }
        }
        wait.recv_timeout(timeout.saturating_sub(start.elapsed()))
            .map_err(|error| match error {
                RecvTimeoutError::Timeout => persistence_flush_timeout(),
                RecvTimeoutError::Disconnected => persistence_worker_stopped(),
            })
    }
}

fn persistence_worker_stopped() -> std::io::Error {
    std::io::Error::new(std::io::ErrorKind::BrokenPipe, "persistence worker stopped")
}

fn persistence_flush_timeout() -> std::io::Error {
    std::io::Error::new(std::io::ErrorKind::TimedOut, "persistence flush timed out")
}

impl Drop for AsyncPersist {
    fn drop(&mut self) {
        // Closing the channel lets the worker drain queued jobs; joining keeps
        // the durable file complete when the window or server shuts down.
        self.tx.take();
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

impl WorkspaceServer {
    /// Persist both documents.
    pub fn persist(&self) -> std::io::Result<()> {
        if self.has_unrecovered_snapshot_failure() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::WouldBlock,
                "a rejected snapshot must be recovered before another full write",
            ));
        }
        self.ensure_persistence_write_admitted()?;
        if let Some(writer) = &self.persistence.async_writer {
            let (ack, wait) = mpsc::sync_channel(1);
            writer.send(PersistJob::Write(self.persist_write(None, None), Some(ack)))?;
            return wait.recv().map_err(|_| persistence_worker_stopped())?;
        }
        self.persist_workspace(None, None)
    }

    /// Move page/snapshot writes to one background worker. The desktop app
    /// enables this for its local in-process transport so the debounced commit
    /// never runs store I/O on the egui thread (spec-183).
    pub fn enable_async_persistence(&mut self) {
        if self.persistence.async_writer.is_some() {
            return;
        }
        let stores = PersistStores {
            workspace: Arc::clone(&self.persistence.workspace_store),
            collab: Arc::clone(&self.persistence.collab_store),
            snapshot: self.persistence.snapshot_store.clone(),
        };
        let (tx, rx) = mpsc::sync_channel::<PersistJob>(PERSIST_QUEUE_CAPACITY);
        let failures = Arc::new(AtomicU64::new(0));
        let worker_failures = Arc::clone(&failures);
        let failed = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let worker_failed = Arc::clone(&failed);
        let queued = Arc::new(AtomicUsize::new(0));
        let worker_queue = Arc::clone(&queued);
        let handle = thread::spawn(move || {
            let mut durable = None;
            let mut failure = None;
            while let Ok(job) = rx.recv() {
                worker_queue.fetch_sub(1, Ordering::Relaxed);
                match job {
                    PersistJob::Write(write, ack) => {
                        let result = run_persist_job(&stores, &write);
                        match &result {
                            Ok(()) => {
                                if write.page_id.is_none() {
                                    failure = None;
                                    worker_failed.store(false, Ordering::SeqCst);
                                }
                                if failure.is_none() {
                                    durable = Some(DurableRevision {
                                        workspace_version: write.workspace.version,
                                    });
                                }
                            }
                            Err(error) => {
                                failure = Some((error.kind(), error.to_string()));
                                worker_failed.store(true, Ordering::SeqCst);
                                worker_failures.fetch_add(1, Ordering::Relaxed);
                                tracing::error!(%error, "background persistence failed");
                            }
                        }
                        if let Some(ack) = ack {
                            let _ = ack.send(result);
                        }
                    }
                    PersistJob::Collaboration(collab, ack) => {
                        let result = stores.collab.persist(&collab);
                        if let Err(error) = &result {
                            worker_failed.store(true, Ordering::SeqCst);
                            worker_failures.fetch_add(1, Ordering::Relaxed);
                            tracing::error!(%error, "background collaboration persistence failed");
                        }
                        let _ = ack.send(result);
                    }
                    PersistJob::Flush(ack) => {
                        let result = match &failure {
                            Some((kind, message)) => {
                                Err(std::io::Error::new(*kind, message.clone()))
                            }
                            None => Ok(durable),
                        };
                        let _ = ack.send(result);
                    }
                    PersistJob::Barrier(ack) => {
                        let _ = ack.send(WorkerBarrier { durable });
                    }
                    PersistJob::RecoveryConfirmed {
                        workspace_version,
                        ack,
                    } => {
                        if durable
                            .is_some_and(|current| workspace_version < current.workspace_version)
                        {
                            let _ = ack.send(Err(io::Error::new(
                                io::ErrorKind::InvalidData,
                                "stale recovery confirmation cannot replace a newer durable revision",
                            )));
                            continue;
                        }
                        failure = None;
                        worker_failed.store(false, Ordering::SeqCst);
                        durable = Some(DurableRevision { workspace_version });
                        let _ = ack.send(Ok(()));
                    }
                }
            }
        });
        self.persistence.async_writer = Some(AsyncPersist {
            tx: Some(tx),
            failures,
            failed,
            queued,
            handle: Some(handle),
        });
    }

    /// Return the current persistence health (spec 0731).
    pub fn persistence_health(&self) -> PersistenceHealth {
        PersistenceHealth::from_u8(self.persistence.health.load(Ordering::SeqCst))
    }

    fn set_persistence_health(&self, health: PersistenceHealth) {
        self.persistence
            .health
            .store(health as u8, Ordering::SeqCst);
    }

    /// Central admission gate for ordinary writes. Recovery writes run only
    /// inside the coordinator's authorized recovery flow (spec 0751).
    pub(super) fn ensure_persistence_write_admitted(&self) -> io::Result<()> {
        let health = self.persistence_health();
        if health == PersistenceHealth::Healthy {
            Ok(())
        } else {
            Err(io::Error::new(
                io::ErrorKind::WouldBlock,
                format!("persistence is unavailable while recovering: {health:?}"),
            ))
        }
    }

    /// Fail closed while a previous failure awaits a coherent durable reload.
    pub(super) fn ensure_persistence_ready(&mut self) -> io::Result<()> {
        if self.persistence_health() == PersistenceHealth::Healthy {
            let worker_failed = self
                .persistence
                .async_writer
                .as_ref()
                .is_some_and(|writer| writer.failed.load(Ordering::SeqCst));
            if worker_failed && self.runtime.persistence_recovery.is_some() {
                self.recover_failed_async_mutation()?;
            }
            return Ok(());
        }
        self.recover_failed_async_mutation()
    }

    fn has_unrecovered_snapshot_failure(&self) -> bool {
        self.runtime.persistence_recovery.is_some()
            && self
                .persistence
                .async_writer
                .as_ref()
                .is_some_and(|writer| writer.failed.load(Ordering::SeqCst))
    }

    /// Recover a rejected snapshot before a retry, or fail closed while its
    /// durable baseline has not been restored (spec 0778).
    #[cfg(any(feature = "desktop", feature = "android"))]
    pub(super) fn prepare_snapshot_mutation(&mut self) -> io::Result<()> {
        self.ensure_persistence_ready()?;
        if self.has_unrecovered_snapshot_failure() {
            self.recover_failed_async_mutation()?;
        }
        let worker_failed = self
            .persistence
            .async_writer
            .as_ref()
            .is_some_and(|writer| writer.failed.load(Ordering::SeqCst));
        if !worker_failed {
            self.runtime.persistence_recovery = None;
        }
        self.ensure_persistence_write_admitted()
    }

    /// Confirm prior writes and clear a previous background failure only from
    /// a durable snapshot that was actually reloaded (specs 0724 and 0731).
    pub(super) fn prepare_keyed_mutation(&mut self) -> io::Result<()> {
        self.ensure_persistence_ready()?;
        let Some(writer) = &self.persistence.async_writer else {
            return Ok(());
        };
        if writer.failed.load(Ordering::SeqCst) {
            self.recover_failed_async_mutation()?;
            return Err(io::Error::other(
                "the previous background write failed and was recovered",
            ));
        }
        match self.flush_persistence() {
            Ok(_) => Ok(()),
            Err(error) => {
                let _ = self.recover_failed_async_mutation();
                Err(error)
            }
        }
    }

    pub fn configure_persistence_flush_timeout(&mut self, timeout: Duration) {
        self.persistence.flush_timeout_millis.store(
            u64::try_from(timeout.as_millis())
                .unwrap_or(u64::MAX)
                .max(1),
            Ordering::SeqCst,
        );
    }

    fn persistence_flush_timeout(&self) -> Duration {
        Duration::from_millis(self.persistence.flush_timeout_millis.load(Ordering::SeqCst))
    }

    /// Confirm writes ahead of this barrier. Returns no revision if the worker
    /// has not confirmed a write or background persistence is disabled.
    pub fn flush_persistence(&self) -> FlushResult {
        self.flush_persistence_with_timeout(self.persistence_flush_timeout())
    }

    /// Apply one deadline to both admission of the barrier and its acknowledgment.
    pub fn flush_persistence_with_timeout(&self, timeout: Duration) -> FlushResult {
        match &self.persistence.async_writer {
            Some(writer) => writer.flush(timeout),
            None => Ok(None),
        }
    }

    /// Request an ordered barrier without waiting for queue capacity or storage.
    #[cfg(any(feature = "desktop", feature = "android"))]
    pub(crate) fn begin_persistence_barrier(
        &self,
    ) -> io::Result<Option<mpsc::Receiver<FlushResult>>> {
        let Some(writer) = &self.persistence.async_writer else {
            return Ok(None);
        };
        let (ack, result) = mpsc::sync_channel(1);
        writer.try_send(PersistJob::Flush(ack))?;
        Ok(Some(result))
    }

    /// Queue the full snapshot that can recover an earlier background failure.
    #[cfg(any(feature = "desktop", feature = "android"))]
    pub(crate) fn begin_persistence_recovery(&self) -> io::Result<()> {
        self.ensure_persistence_write_admitted()?;
        self.try_queue_snapshot_authorized()
    }

    #[cfg(any(feature = "desktop", feature = "android"))]
    pub(super) fn try_queue_snapshot(&self) -> io::Result<()> {
        self.ensure_persistence_write_admitted()?;
        self.try_queue_snapshot_authorized()
    }

    #[cfg(any(feature = "desktop", feature = "android"))]
    fn try_queue_snapshot_authorized(&self) -> io::Result<()> {
        let writer = self
            .persistence
            .async_writer
            .as_ref()
            .ok_or_else(persistence_worker_stopped)?;
        writer.try_send(PersistJob::Write(self.persist_write(None, None), None))
    }

    /// Immediate admission capacity. A synchronous server has no worker queue.
    ///
    /// This is a snapshot for the desktop's sole producer. It does not reserve
    /// capacity when multiple callers can submit jobs.
    pub fn persistence_write_slots(&self) -> usize {
        self.persistence
            .async_writer
            .as_ref()
            .map_or(usize::MAX, |writer| {
                PERSIST_QUEUE_CAPACITY.saturating_sub(writer.queued.load(Ordering::Relaxed))
            })
    }

    /// Number of background writes that failed since the worker started.
    pub fn async_persistence_failures(&self) -> u64 {
        self.persistence
            .async_writer
            .as_ref()
            .map(|writer| writer.failures.load(Ordering::Relaxed))
            .unwrap_or(0)
    }

    pub(super) fn schedule_persist(
        &self,
        page_id: &str,
        block_id: Option<&str>,
    ) -> std::io::Result<()> {
        self.ensure_persistence_write_admitted()?;
        if let Some(writer) = &self.persistence.async_writer {
            return writer.send(PersistJob::Write(
                self.persist_write(Some(page_id.to_string()), block_id.map(str::to_string)),
                None,
            ));
        }
        self.persist_workspace(Some(page_id), block_id)
    }

    // The queued state keeps its revision. Page bodies, the block lookup
    // index and historical JSON bodies share storage across snapshots.
    fn persist_write(
        &self,
        page_id: Option<String>,
        block_id: Option<String>,
    ) -> Box<PersistWrite> {
        Box::new(PersistWrite {
            workspace: self.workspace.clone(),
            collab: self.collab.clone(),
            page_id,
            block_id,
            outcome: self.pending_mutation_outcome_for(self.collab.version),
        })
    }

    fn pending_mutation_outcome_for(
        &self,
        collaboration_revision: u64,
    ) -> Option<ClusterMutationOutcome> {
        if self.cluster.is_some() {
            return None;
        }
        self.runtime
            .cluster_mutation
            .lock_or_log()
            .as_ref()
            .map(|pending| pending.outcome(self.workspace.version, collaboration_revision))
    }

    /// Use an adapter that can commit workspace and collaboration state
    /// atomically (SQLite today). Without it the two ports are written in
    /// sequence.
    pub fn use_snapshot_store<S>(&mut self, store: S)
    where
        S: crate::store::SnapshotStore + 'static,
    {
        self.persistence.snapshot_store = Some(Arc::new(store));
    }

    /// Use the atomic document store and its durable cluster publication queue.
    pub fn use_cluster_document_store<S: ClusterDocumentStore + 'static>(&mut self, store: S) {
        let store = Arc::new(store);
        self.persistence.snapshot_store = Some(store.clone());
        self.persistence.cluster_documents = Some(store);
    }

    /// Retain an in-memory durable-style outcome for a snapshot submission
    /// when persistence has no transactional store (spec 0762).
    #[cfg(any(feature = "desktop", feature = "android"))]
    pub(super) fn remember_memory_snapshot_outcome(
        &self,
        identity: &ClusterMutationIdentity,
        created_at: u64,
    ) {
        let key = format!(
            "{}:{}:{}",
            self.workspace.settings.id, identity.member_id, identity.id
        );
        let outcome = ClusterMutationOutcome {
            identity: identity.clone(),
            workspace_revision: self.workspace.version,
            collaboration_revision: self.collab.version,
            created_at,
            response: None,
            resource: None,
        };
        let mut cache = self.runtime.idempotent_responses.lock_or_log();
        cache.remember_memory_mutation(&key, outcome, std::time::Instant::now());
    }

    pub(super) fn with_cluster_mutation<T>(
        &mut self,
        identity: Option<ClusterMutationIdentity>,
        created_at: u64,
        operation: impl FnOnce(&mut Self) -> T,
    ) -> (T, Option<CommittedMutationResource>) {
        let mutation = identity.map(|identity| PendingMutation::new(identity, created_at));
        let previous =
            std::mem::replace(&mut *self.runtime.cluster_mutation.lock_or_log(), mutation);
        let result = operation(self);
        let resource = self
            .runtime
            .cluster_mutation
            .lock_or_log()
            .as_ref()
            .and_then(|pending| pending.resource.clone())
            .map(|mut resource| {
                resource.committed_revision = self.workspace.version;
                resource
            });
        *self.runtime.cluster_mutation.lock_or_log() = previous;
        (result, resource)
    }

    pub(super) fn prepare_mutation_response(&self, status: u16, data: impl serde::Serialize) {
        if let Some(pending) = self.runtime.cluster_mutation.lock_or_log().as_mut() {
            pending.response = Some(super::response::json(status, super::Envelope::ok(data)));
        }
    }

    pub(super) fn prepare_committed_resource(&self, kind: &str, id: &str) {
        if let Some(pending) = self.runtime.cluster_mutation.lock_or_log().as_mut() {
            pending.resource = Some(CommittedMutationResource {
                resource_kind: kind.to_string(),
                resource_id: id.to_string(),
                committed_revision: 0,
            });
        }
    }

    pub(super) fn begin_cluster_write(
        &mut self,
        cluster: &crate::cluster::ClusterWiring,
        lease: &crate::cluster::WorkspaceLease,
    ) {
        *self.runtime.cluster_write.lock_or_log() = Some(crate::cluster::ClusterWriteContext {
            workspace_id: self.workspace.settings.id.clone(),
            node_id: cluster.node_id().to_string(),
            lease_token: lease.token().to_string(),
            expected_workspace_revision: self.workspace.version,
            expected_collaboration_revision: self.collab.version,
        });
    }

    pub(super) fn end_cluster_write(&mut self) {
        *self.runtime.cluster_write.lock_or_log() = None;
    }

    fn cluster_write_context(&self) -> io::Result<crate::cluster::ClusterWriteContext> {
        self.runtime
            .cluster_write
            .lock_or_log()
            .clone()
            .ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    "cluster write requires an active workspace lease",
                )
            })
    }

    fn update_cluster_write_expected(&self, workspace: Option<&Workspace>, collab_version: u64) {
        if let Some(context) = self.runtime.cluster_write.lock_or_log().as_mut() {
            if let Some(workspace) = workspace {
                context.expected_workspace_revision = workspace.version;
            }
            context.expected_collaboration_revision = collab_version;
        }
    }

    pub(super) fn cluster_mutation_outcome(
        &self,
        identity: &ClusterMutationIdentity,
    ) -> Result<Option<ClusterMutationOutcome>, ClusterFailure> {
        if let Some(store) = self.persistence.cluster_documents.as_ref() {
            return store
                .cluster_mutation_outcome(
                    &self.workspace.settings.id,
                    &identity.member_id,
                    &identity.id,
                )
                .map_err(ClusterFailure::MutationOutcomeUnavailable);
        }
        let Some(store) = self.persistence.snapshot_store.as_ref() else {
            return Ok(None);
        };
        store
            .load_mutation_outcome(
                &self.workspace.settings.id,
                &identity.member_id,
                &identity.id,
            )
            .map_err(ClusterFailure::MutationOutcomeUnavailable)
    }

    pub(super) fn persist_cluster_document(
        &self,
        workspace: Option<&Workspace>,
        collab: &CollabState,
        event: ClusterEvent,
        crdt: &ClusterCrdtChanges,
    ) -> io::Result<()> {
        self.persist_cluster_document_scoped(
            workspace,
            collab,
            event,
            crdt,
            &crate::cluster::ClusterWriteScope::Full,
        )
        .map(|_| ())
    }

    /// Persist one fenced cluster document write and return the exact
    /// revisions committed by that transaction when the adapter supports it.
    pub(super) fn persist_cluster_document_scoped_revisions(
        &self,
        workspace: Option<&Workspace>,
        collab: &CollabState,
        event: ClusterEvent,
        crdt: &ClusterCrdtChanges,
        scope: &crate::cluster::ClusterWriteScope,
    ) -> io::Result<Option<crate::store::ClusterRevisions>> {
        let store = self.persistence.cluster_documents.as_ref().ok_or_else(|| {
            io::Error::other("cluster document store with durable publication is unavailable")
        })?;
        let context = self.cluster_write_context()?;
        let resolved_scope = self.resolve_cluster_write_scope(workspace, scope);
        let record = ClusterPublication {
            id: uuid::Uuid::new_v4().to_string(),
            event,
        };
        let outcome = self
            .runtime
            .cluster_mutation
            .lock_or_log()
            .take()
            .map(|pending| pending.outcome(self.workspace.version, collab.version));
        let baseline = if workspace.is_some() {
            self.runtime.persisted_workspace.lock_or_log().clone()
        } else {
            None
        };
        let revisions = match store.persist_cluster_documents_fenced_scoped_baseline(
            &context,
            &self.workspace.settings.id,
            workspace,
            baseline.as_ref(),
            collab,
            &record,
            outcome.as_ref(),
            crdt,
            &resolved_scope,
        ) {
            Ok(revisions) => revisions,
            Err(error) => {
                self.require_cluster_recovery();
                return Err(io::Error::new(
                    error.kind(),
                    ClusterFailure::MutationOutcomeUnknown(error),
                ));
            }
        };
        if let Some(workspace) = workspace {
            *self.runtime.persisted_workspace.lock_or_log() = Some(workspace.clone());
        }
        if let Some(revisions) = &revisions {
            self.remember_cluster_projection(revisions.clone());
            if workspace.is_some() {
                self.invalidate_cluster_page_markers(&resolved_scope);
            }
        } else {
            self.forget_cluster_projection();
        }
        self.update_cluster_write_expected(workspace, collab.version);
        if let Err(error) = self.flush_cluster_publications() {
            tracing::warn!(%error, publication = %record.id, "cluster publication remains pending");
        }
        Ok(revisions)
    }

    pub(super) fn persist_cluster_document_scoped(
        &self,
        workspace: Option<&Workspace>,
        collab: &CollabState,
        event: ClusterEvent,
        crdt: &ClusterCrdtChanges,
        scope: &crate::cluster::ClusterWriteScope,
    ) -> io::Result<()> {
        self.persist_cluster_document_scoped_revisions(workspace, collab, event, crdt, scope)
            .map(|_| ())
    }

    fn resolve_cluster_write_scope(
        &self,
        workspace: Option<&Workspace>,
        requested: &crate::cluster::ClusterWriteScope,
    ) -> crate::cluster::ClusterWriteScope {
        use crate::cluster::ClusterWriteScope;
        if !matches!(requested, ClusterWriteScope::Full) {
            return requested.clone();
        }
        let Some(workspace) = workspace else {
            return ClusterWriteScope::Full;
        };
        let guard = self.runtime.persisted_workspace.lock_or_log();
        let Some(baseline) = guard.as_ref() else {
            return ClusterWriteScope::Full;
        };
        let changes = baseline.changes_since(workspace);
        if changes.is_empty() {
            ClusterWriteScope::MetadataOnly
        } else {
            ClusterWriteScope::Pages {
                changed: changes.changed_pages,
                removed: changes.removed_pages,
            }
        }
    }

    pub(super) fn remember_persisted_workspace(&self) {
        *self.runtime.persisted_workspace.lock_or_log() = Some(self.workspace.clone());
    }

    pub(super) fn persist_cluster_crdt_document_fenced(
        &self,
        workspace_id: &str,
        page_id: &str,
        update: &[u8],
    ) -> io::Result<()> {
        let store = self.persistence.cluster_documents.as_ref().ok_or_else(|| {
            io::Error::other("cluster document store with durable publication is unavailable")
        })?;
        let context = self.cluster_write_context()?;
        match store.persist_cluster_crdt_document_fenced(&context, workspace_id, page_id, update) {
            Ok(()) => Ok(()),
            Err(error) => {
                self.require_cluster_recovery();
                Err(error)
            }
        }
    }

    pub(super) fn persist_cluster_event(
        &self,
        workspace: Option<&Workspace>,
        event: ClusterEvent,
    ) -> io::Result<()> {
        self.persist_cluster_event_with_crdt(workspace, event, &ClusterCrdtChanges::default())
    }

    pub(super) fn persist_cluster_event_with_crdt(
        &self,
        workspace: Option<&Workspace>,
        event: ClusterEvent,
        crdt: &ClusterCrdtChanges,
    ) -> io::Result<()> {
        self.persist_cluster_document(workspace, &self.collab, event, crdt)
    }

    pub(super) fn persist_cluster_event_with_crdt_scoped(
        &self,
        workspace: Option<&Workspace>,
        event: ClusterEvent,
        crdt: &ClusterCrdtChanges,
        scope: &crate::cluster::ClusterWriteScope,
    ) -> io::Result<()> {
        self.persist_cluster_document_scoped(workspace, &self.collab, event, crdt, scope)
    }

    pub(super) fn cluster_node_id(&self) -> String {
        self.cluster
            .as_ref()
            .map(|cluster| cluster.node_id().to_string())
            .unwrap_or_else(|| "local".to_string())
    }

    pub(super) fn access_changed_event(&self, reason: &str) -> ClusterEvent {
        ClusterEvent::AccessChanged {
            node_id: self.cluster_node_id(),
            reason: reason.to_string(),
        }
    }

    pub(super) fn auth_changed_event(&self, member_id: Option<&str>) -> ClusterEvent {
        ClusterEvent::AuthChanged {
            node_id: self.cluster_node_id(),
            member_id: member_id.map(str::to_string),
        }
    }

    /// Every persistent collaboration mutation advances the authoritative
    /// collaboration generation even when its domain fields do not. Callers
    /// that already bumped the candidate keep that single increment.
    pub(super) fn advance_collab_generation(current: u64, collab: &mut CollabState) {
        if collab.version <= current {
            collab.version = current.saturating_add(1);
        }
    }

    /// Persist a candidate collaboration document through the cluster document
    /// transaction and durable publication path when clustered; otherwise use
    /// the ordinary collaboration store.
    pub(super) fn persist_collab_candidate(
        &self,
        collab: &CollabState,
        event: ClusterEvent,
    ) -> io::Result<Option<crate::store::ClusterRevisions>> {
        self.ensure_persistence_write_admitted()?;
        if self.cluster.is_some() {
            self.persist_cluster_document_scoped_revisions(
                None,
                collab,
                event,
                &ClusterCrdtChanges::default(),
                &crate::cluster::ClusterWriteScope::Full,
            )
        } else if let Some(store) = self.persistence.snapshot_store.as_ref() {
            let outcome = self.pending_mutation_outcome_for(collab.version);
            store.persist_with_outcome(&self.workspace, collab, None, None, outcome.as_ref())?;
            Ok(None)
        } else {
            self.persist_collab_state(collab)?;
            Ok(None)
        }
    }

    /// Flush prior writes, persist a candidate collaboration document with its
    /// cluster event, and publish it in memory only after success.
    pub(super) fn commit_collab_candidate(
        &mut self,
        mut collab: CollabState,
        event: ClusterEvent,
    ) -> io::Result<()> {
        self.ensure_persistence_write_admitted()?;
        if let Err(error) = self.flush_persistence() {
            self.require_cluster_recovery();
            return Err(error);
        }
        let encrypted_change = CollabState::encrypted_catalog_diff(&self.collab, &collab);
        Self::advance_collab_generation(self.collab.version, &mut collab);
        if let Some((pages, directory_changed)) = encrypted_change {
            collab.record_encrypted_catalog_change(pages, directory_changed);
        }
        let revisions = match self.persist_collab_candidate(&collab, event) {
            Ok(revisions) => revisions,
            Err(error) => {
                self.require_cluster_recovery();
                return Err(error);
            }
        };
        self.collab = collab;
        if let Some(revisions) = revisions {
            self.remember_cluster_projection(revisions);
        } else {
            self.forget_cluster_projection();
        }
        Ok(())
    }

    /// Reload the durable collaboration state after an uncertain write and
    /// report whether authoritative state could be read back.
    pub(super) fn reconcile_collab_from_store(&mut self) -> bool {
        match self.persistence.collab_store.load() {
            Ok(Some(collab)) => {
                self.collab = collab;
                true
            }
            Ok(None) => false,
            Err(error) => {
                tracing::warn!(%error, "could not reload collaboration state for reconciliation");
                false
            }
        }
    }

    pub(super) fn begin_pending_recovery(
        &mut self,
        identity: &ClusterMutationIdentity,
        baseline_workspace_version: u64,
        baseline_collab_version: u64,
        deferred_effects: Vec<super::DeferredEffect>,
    ) {
        self.runtime.persistence_recovery = Some(PendingPersistenceRecovery {
            identity: identity.clone(),
            baseline_workspace_version,
            baseline_collab_version,
            deferred_effects,
        });
    }

    fn finish_pending_recovery(&mut self, confirmed: bool) {
        if let Some(recovery) = self.runtime.persistence_recovery.take()
            && confirmed
        {
            self.apply_deferred_effects(recovery.deferred_effects);
        }
    }

    /// Reload a coherent durable snapshot immediately after a failed async
    /// mutation. A durable outcome matching the pending identity confirms an
    /// uncertain commit and unblocks the server; a rollback keeps the worker
    /// failure observable until the next request acknowledges recovery.
    pub(super) fn reload_failed_async_mutation(
        &mut self,
    ) -> io::Result<Option<ClusterMutationOutcome>> {
        self.set_persistence_health(PersistenceHealth::ReloadRequired);
        match self.reload_durable_state(RECOVERY_PROBE_TIMEOUT) {
            Ok(DurableReload::CommitConfirmed(outcome)) => {
                if let Err(error) = self.confirm_async_recovery() {
                    self.crdt.reset_all();
                    self.set_persistence_health(PersistenceHealth::RecoveryFailed);
                    tracing::warn!(%error, "persistence worker recovery acknowledgement failed");
                    return Err(error);
                }
                self.set_persistence_health(PersistenceHealth::Healthy);
                self.finish_pending_recovery(true);
                self.crdt.reset_all();
                Ok(Some(*outcome))
            }
            Ok(DurableReload::RolledBack) => {
                self.finish_pending_recovery(false);
                self.crdt.reset_all();
                Ok(None)
            }
            Ok(DurableReload::OutcomeUnknown) => {
                self.crdt.reset_all();
                self.set_persistence_health(PersistenceHealth::OutcomeUnknown);
                Err(io::Error::new(
                    io::ErrorKind::WouldBlock,
                    "persistence outcome is still pending",
                ))
            }
            Err(error) => {
                self.crdt.reset_all();
                self.set_persistence_health(PersistenceHealth::RecoveryFailed);
                tracing::warn!(
                    %error,
                    "durable persistence recovery failed; mutations remain closed"
                );
                Err(error)
            }
        }
    }

    /// Restore a coherent durable snapshot after an async mutation failed.
    /// No mutation is admitted again until the worker barrier drained all
    /// earlier writes, both documents reloaded coherently and the worker
    /// acknowledged that exact durable revision.
    pub(super) fn recover_failed_async_mutation(&mut self) -> io::Result<()> {
        self.set_persistence_health(PersistenceHealth::ReloadRequired);
        let timeout = self.persistence_flush_timeout().min(RECOVERY_RETRY_TIMEOUT);
        let resolution = match self.reload_durable_state(timeout) {
            Ok(DurableReload::OutcomeUnknown) => {
                self.crdt.reset_all();
                self.set_persistence_health(PersistenceHealth::OutcomeUnknown);
                return Err(io::Error::new(
                    io::ErrorKind::WouldBlock,
                    "persistence outcome is still pending",
                ));
            }
            Ok(resolution) => resolution,
            Err(error) => {
                self.crdt.reset_all();
                self.set_persistence_health(PersistenceHealth::RecoveryFailed);
                tracing::warn!(
                    %error,
                    "durable persistence recovery failed; mutations remain closed"
                );
                return Err(error);
            }
        };
        if let Err(error) = self.confirm_async_recovery() {
            self.crdt.reset_all();
            self.set_persistence_health(PersistenceHealth::RecoveryFailed);
            tracing::warn!(%error, "persistence worker recovery acknowledgement failed");
            return Err(error);
        }
        self.set_persistence_health(PersistenceHealth::Healthy);
        self.finish_pending_recovery(matches!(resolution, DurableReload::CommitConfirmed(_)));
        self.crdt.reset_all();
        self.publish_snapshot();
        Ok(())
    }

    fn confirm_async_recovery(&self) -> io::Result<()> {
        let Some(writer) = &self.persistence.async_writer else {
            return Ok(());
        };
        let (ack, wait) = mpsc::sync_channel(1);
        writer.send(PersistJob::RecoveryConfirmed {
            workspace_version: self.workspace.version,
            ack,
        })?;
        wait.recv().map_err(|_| persistence_worker_stopped())??;
        Ok(())
    }

    fn reload_durable_state(&mut self, barrier_timeout: Duration) -> io::Result<DurableReload> {
        self.require_cluster_recovery();
        if self.cluster.is_some() {
            return self
                .sync_cluster_state()
                .map(|_| DurableReload::RolledBack)
                .map_err(|error| io::Error::other(error.to_string()));
        }
        if let Some(writer) = &self.persistence.async_writer {
            match writer.barrier(barrier_timeout) {
                Ok(barrier) => {
                    if let Some(durable) = barrier.durable {
                        tracing::debug!(
                            workspace_version = durable.workspace_version,
                            "persistence worker barrier drained"
                        );
                    }
                }
                Err(error) if error.kind() == io::ErrorKind::TimedOut => {
                    return Ok(DurableReload::OutcomeUnknown);
                }
                Err(error) => return Err(error),
            }
        }
        let expected_workspace = self.workspace.settings.id.clone();
        let maximum_workspace_version = self.workspace.version;
        let maximum_collab_version = self.collab.version;
        let workspace = self.persistence.workspace_store.load()?.ok_or_else(|| {
            io::Error::new(io::ErrorKind::NotFound, "durable workspace is unavailable")
        })?;
        if workspace.settings.id != expected_workspace {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "reloaded workspace belongs to a different workspace",
            ));
        }
        let collab = self.persistence.collab_store.load()?.ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::NotFound,
                "durable collaboration is unavailable",
            )
        })?;
        let ahead = workspace.version > maximum_workspace_version
            || collab.version > maximum_collab_version;
        if let Some(recovery) = self.runtime.persistence_recovery.as_ref() {
            let identity = recovery.identity.clone();
            if let Some(outcome) = self
                .cluster_mutation_outcome(&identity)
                .map_err(|error| io::Error::other(error.to_string()))?
            {
                if outcome.identity.fingerprint != identity.fingerprint
                    || outcome.workspace_revision != workspace.version
                    || outcome.collaboration_revision != collab.version
                {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        "durable mutation outcome does not match the reloaded revisions",
                    ));
                }
                self.workspace = workspace;
                self.collab = collab;
                self.remember_persisted_workspace();
                return Ok(DurableReload::CommitConfirmed(Box::new(outcome)));
            }
            if ahead {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "reloaded state is ahead without a durable mutation outcome",
                ));
            }
            if workspace.version < recovery.baseline_workspace_version
                || collab.version < recovery.baseline_collab_version
            {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "reloaded revisions are older than the confirmed baseline",
                ));
            }
        } else if ahead {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "reloaded state is ahead of the failed mutation",
            ));
        }
        self.workspace = workspace;
        self.collab = collab;
        self.remember_persisted_workspace();
        Ok(DurableReload::RolledBack)
    }

    /// Reload the durable snapshots after a failed write, when the adapters
    /// can read them back. This keeps the in-memory state from drifting ahead
    /// of the store.
    pub(super) fn reload_after_failure(&mut self) {
        self.require_cluster_recovery();
        if self.cluster.is_some() {
            if let Err(error) = self.sync_cluster_state() {
                tracing::warn!(
                    %error,
                    "clustered authoritative recovery failed; requests remain fail-closed"
                );
            }
            self.publish_snapshot();
            return;
        }
        if let Ok(Some(workspace)) = self.persistence.workspace_store.load() {
            self.workspace = workspace;
            self.remember_persisted_workspace();
        }
        if let Ok(Some(collab)) = self.persistence.collab_store.load() {
            self.collab = collab;
        }
        self.publish_snapshot();
    }

    /// Persist only the collaboration document, advancing its authoritative
    /// generation even for direct callers that mutated fields in place.
    pub fn persist_collab(&mut self) -> std::io::Result<()> {
        if self.has_unrecovered_snapshot_failure() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::WouldBlock,
                "a rejected snapshot must be recovered before another full write",
            ));
        }
        self.ensure_persistence_write_admitted()?;
        let current = self.collab.version;
        Self::advance_collab_generation(current, &mut self.collab);
        let node_id = self
            .cluster
            .as_ref()
            .map(|cluster| cluster.node_id().to_string());
        if let Some(node_id) = node_id {
            return self.persist_cluster_event(
                None,
                ClusterEvent::AccessChanged {
                    node_id,
                    reason: "collaboration state changed".into(),
                },
            );
        }
        if let Some(store) = self.persistence.snapshot_store.as_ref() {
            let outcome = self.pending_mutation_outcome_for(self.collab.version);
            return store.persist_with_outcome(
                &self.workspace,
                &self.collab,
                None,
                None,
                outcome.as_ref(),
            );
        }
        self.persist_collab_state(&self.collab)
    }

    pub(super) fn persist_collab_state(&self, collab: &CollabState) -> io::Result<()> {
        if let Some(writer) = &self.persistence.async_writer {
            let (ack, wait) = mpsc::sync_channel(1);
            writer.send(PersistJob::Collaboration(Box::new(collab.clone()), ack))?;
            return wait.recv().map_err(|_| persistence_worker_stopped())?;
        }
        self.persistence.collab_store.persist(collab)
    }

    fn persist_workspace(&self, page_id: Option<&str>, block_id: Option<&str>) -> io::Result<()> {
        self.ensure_persistence_write_admitted()?;
        let outcome = self.pending_mutation_outcome_for(self.collab.version);
        persist_workspace(
            self.persistence.workspace_store.as_ref(),
            self.persistence.collab_store.as_ref(),
            self.persistence.snapshot_store.as_deref(),
            &self.workspace,
            &self.collab,
            PersistSelection {
                page_id,
                block_id,
                outcome: outcome.as_ref(),
            },
        )
    }
}
