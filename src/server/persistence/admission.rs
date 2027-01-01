//! Persistence admission, flush, scheduling and full-document writes (spec 0787).

use std::io;
use std::sync::atomic::Ordering;
use std::sync::mpsc;
use std::time::Duration;

use super::snapshots::{PersistSelection, persist_workspace};
use super::worker::{PERSIST_QUEUE_CAPACITY, PersistJob, PersistWrite, persistence_worker_stopped};
use super::{FlushResult, PersistenceHealth, WorkspaceServer};
use crate::cluster::{ClusterEvent, ClusterMutationOutcome};
use crate::collab::CollabState;
use crate::lock::LockExt;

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

    /// Return the current persistence health (spec 0731).
    pub fn persistence_health(&self) -> PersistenceHealth {
        PersistenceHealth::from_u8(self.persistence.health.load(Ordering::SeqCst))
    }

    pub(super) fn set_persistence_health(&self, health: PersistenceHealth) {
        self.persistence
            .health
            .store(health as u8, Ordering::SeqCst);
    }

    /// Central admission gate for ordinary writes. Recovery writes run only
    /// inside the coordinator's authorized recovery flow (spec 0751).
    pub(crate) fn ensure_persistence_write_admitted(&self) -> io::Result<()> {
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
    pub(crate) fn ensure_persistence_ready(&mut self) -> io::Result<()> {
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
    pub(crate) fn prepare_snapshot_mutation(&mut self) -> io::Result<()> {
        // OutcomeUnknown/RecoveryFailed admission stays fail-closed: only a
        // healthy server with a rejected snapshot worker failure is recovered
        // here before retry (specs 0778 and 0794).
        self.ensure_persistence_write_admitted()?;
        self.ensure_persistence_ready()?;
        if self.has_unrecovered_snapshot_failure() {
            self.recover_failed_async_mutation()?;
        }
        if self
            .persistence
            .async_writer
            .as_ref()
            .is_some_and(|writer| writer.pending_snapshots.load(Ordering::SeqCst) > 0)
        {
            return Err(io::Error::new(
                io::ErrorKind::WouldBlock,
                "a previous workspace snapshot is awaiting durable confirmation",
            ));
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
    pub(crate) fn prepare_keyed_mutation(&mut self) -> io::Result<()> {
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

    pub(super) fn persistence_flush_timeout(&self) -> Duration {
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
        self.try_queue_snapshot_authorized(false)
    }

    #[cfg(any(feature = "desktop", feature = "android"))]
    pub(crate) fn try_queue_snapshot(&self) -> io::Result<()> {
        self.ensure_persistence_write_admitted()?;
        self.try_queue_snapshot_authorized(true)
    }

    #[cfg(any(feature = "desktop", feature = "android"))]
    fn try_queue_snapshot_authorized(&self, structural_snapshot: bool) -> io::Result<()> {
        let writer = self
            .persistence
            .async_writer
            .as_ref()
            .ok_or_else(persistence_worker_stopped)?;
        if structural_snapshot {
            writer.pending_snapshots.fetch_add(1, Ordering::SeqCst);
        }
        let mut write = self.persist_write(None, None);
        write.structural_snapshot = structural_snapshot;
        if let Err(error) = writer.try_send(PersistJob::Write(write, None)) {
            if structural_snapshot {
                writer.pending_snapshots.fetch_sub(1, Ordering::SeqCst);
            }
            return Err(error);
        }
        Ok(())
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

    /// Queue or synchronously commit a complete workspace snapshot for a
    /// structural mutation affecting multiple pages or page order (spec 0797).
    pub(crate) fn schedule_full_persist(&self) -> std::io::Result<()> {
        self.ensure_persistence_write_admitted()?;
        if let Some(writer) = &self.persistence.async_writer {
            return writer.send(PersistJob::Write(self.persist_write(None, None), None));
        }
        self.persist_workspace(None, None)
    }

    pub(crate) fn schedule_persist(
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
    pub(super) fn persist_write(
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
            structural_snapshot: false,
        })
    }

    pub(super) fn pending_mutation_outcome_for(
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

    pub(crate) fn persist_collab_state(&self, collab: &CollabState) -> io::Result<()> {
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
