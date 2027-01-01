//! Background persistence worker, queue and barrier operations (spec 0787).

use std::io;
use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
    mpsc::{self, SyncSender},
};
use std::{thread, time::Duration};

use super::snapshots::run_persist_job;
use super::{DurableRevision, FlushResult, WorkspaceServer};
use crate::cluster::ClusterMutationOutcome;
use crate::collab::CollabState;
use crate::model::Workspace;
use crate::store::{CollabStore, WorkspaceStore};

/// Shared store handles moved into the background persistence worker.
#[derive(Clone)]
pub(super) struct PersistStores {
    pub(super) workspace: Arc<dyn WorkspaceStore>,
    pub(super) collab: Arc<dyn CollabStore>,
    pub(super) snapshot: Option<Arc<dyn crate::store::SnapshotStore>>,
}

pub(super) const PERSIST_QUEUE_CAPACITY: usize = 64;

pub(super) enum PersistJob {
    Write(Box<PersistWrite>, Option<SyncSender<std::io::Result<()>>>),
    Collaboration(Box<CollabState>, SyncSender<io::Result<()>>),
    Flush(SyncSender<FlushResult>),
    Barrier(SyncSender<WorkerBarrier>),
    RecoveryConfirmed {
        workspace_version: u64,
        ack: SyncSender<io::Result<()>>,
    },
}

pub(super) struct WorkerBarrier {
    pub(super) durable: Option<DurableRevision>,
}

pub(super) struct PersistWrite {
    pub(super) workspace: Workspace,
    pub(super) collab: CollabState,
    pub(super) page_id: Option<String>,
    pub(super) block_id: Option<String>,
    pub(super) outcome: Option<ClusterMutationOutcome>,
    /// True for an explicit desktop workspace snapshot submission. Only one
    /// such snapshot may await a durable result, and its failure blocks later
    /// queued writes that may depend on the rejected snapshot (spec 0795).
    pub(super) structural_snapshot: bool,
}

pub(crate) struct AsyncPersist {
    tx: Option<SyncSender<PersistJob>>,
    pub(super) failures: Arc<AtomicU64>,
    pub(super) failed: Arc<AtomicBool>,
    pub(super) queued: Arc<AtomicUsize>,
    #[cfg_attr(not(any(feature = "desktop", feature = "android")), allow(dead_code))]
    pub(super) pending_snapshots: Arc<AtomicUsize>,
    handle: Option<thread::JoinHandle<()>>,
}

impl AsyncPersist {
    pub(super) fn send(&self, job: PersistJob) -> std::io::Result<()> {
        let sender = self.sender()?;
        self.queued.fetch_add(1, Ordering::Relaxed);
        sender.send(job).map_err(|_| {
            self.queued.fetch_sub(1, Ordering::Relaxed);
            persistence_worker_stopped()
        })
    }

    #[cfg(any(feature = "desktop", feature = "android"))]
    pub(super) fn try_send(&self, job: PersistJob) -> io::Result<()> {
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

    pub(super) fn flush(&self, timeout: Duration) -> FlushResult {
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

    pub(super) fn barrier(&self, timeout: Duration) -> io::Result<WorkerBarrier> {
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

pub(super) fn persistence_worker_stopped() -> std::io::Error {
    std::io::Error::new(std::io::ErrorKind::BrokenPipe, "persistence worker stopped")
}

pub(super) fn persistence_flush_timeout() -> std::io::Error {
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
        let pending_snapshots = Arc::new(AtomicUsize::new(0));
        let worker_pending_snapshots = Arc::clone(&pending_snapshots);
        let handle = thread::spawn(move || {
            let mut durable = None;
            // Failure details plus whether it came from a structural snapshot
            // whose rejected content must not leak through later queued writes.
            let mut failure: Option<(io::ErrorKind, String, bool)> = None;
            while let Ok(job) = rx.recv() {
                worker_queue.fetch_sub(1, Ordering::Relaxed);
                match job {
                    PersistJob::Write(write, ack) => {
                        if let Some((kind, message, blocked)) = &failure {
                            if *blocked {
                                if write.structural_snapshot {
                                    worker_pending_snapshots.fetch_sub(1, Ordering::SeqCst);
                                }
                                let error = io::Error::new(*kind, message.clone());
                                tracing::warn!(
                                    page = write.page_id.as_deref().unwrap_or("__snapshot__"),
                                    "rejecting persistence write queued behind a rejected snapshot"
                                );
                                if let Some(ack) = ack {
                                    let _ = ack.send(Err(error));
                                }
                                continue;
                            }
                        }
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
                                failure = Some((
                                    error.kind(),
                                    error.to_string(),
                                    write.structural_snapshot,
                                ));
                                worker_failed.store(true, Ordering::SeqCst);
                                worker_failures.fetch_add(1, Ordering::Relaxed);
                                tracing::error!(%error, "background persistence failed");
                            }
                        }
                        if write.structural_snapshot {
                            worker_pending_snapshots.fetch_sub(1, Ordering::SeqCst);
                        }
                        if let Some(ack) = ack {
                            let _ = ack.send(result);
                        }
                    }
                    PersistJob::Collaboration(collab, ack) => {
                        if let Some((kind, message, blocked)) = &failure
                            && *blocked
                        {
                            let _ = ack.send(Err(io::Error::new(*kind, message.clone())));
                            continue;
                        }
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
                            Some((kind, message, _)) => {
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
            pending_snapshots,
            handle: Some(handle),
        });
    }
}
