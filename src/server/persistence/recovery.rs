//! Persistence failure recovery, durable reload and worker confirmation (spec 0787).

use std::io;
use std::sync::mpsc;
use std::time::Duration;

use super::super::PendingPersistenceRecovery;
use super::super::WorkspaceServer;
use super::PersistenceHealth;
use super::worker::{PersistJob, persistence_worker_stopped};
use crate::cluster::{ClusterMutationIdentity, ClusterMutationOutcome};

enum DurableReload {
    RolledBack,
    CommitConfirmed(Box<ClusterMutationOutcome>),
    OutcomeUnknown,
}

const RECOVERY_PROBE_TIMEOUT: Duration = Duration::from_millis(250);
const RECOVERY_RETRY_TIMEOUT: Duration = Duration::from_secs(2);

impl WorkspaceServer {
    pub(in crate::server) fn begin_pending_recovery(
        &mut self,
        identity: &ClusterMutationIdentity,
        baseline_workspace_version: u64,
        baseline_collab_version: u64,
        deferred_effects: Vec<super::super::DeferredEffect>,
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
    pub(crate) fn reload_failed_async_mutation(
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
    pub(crate) fn recover_failed_async_mutation(&mut self) -> io::Result<()> {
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
    pub(crate) fn reload_after_failure(&mut self) {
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
}
