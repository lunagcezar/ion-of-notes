//! Persistence adapter coordination, worker queue and durability barriers.

use std::io;
use std::sync::{
    Arc,
    atomic::{AtomicU8, AtomicU64},
};

use super::WorkspaceServer;
use crate::cluster::{
    ClusterEvent, ClusterFailure, ClusterMutationIdentity, ClusterMutationOutcome,
    ClusterPublication, CommittedMutationResource,
};
use crate::collab::CollabState;
use crate::lock::LockExt;
use crate::model::Workspace;
use crate::store::{ClusterCrdtChanges, ClusterDocumentStore, CollabStore, WorkspaceStore};

mod admission;
mod outcomes;
mod recovery;
mod snapshots;
mod worker;
pub(super) use outcomes::PendingMutation;
use worker::AsyncPersist;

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

/// Workspace version confirmed by a successful background write.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DurableRevision {
    pub workspace_version: u64,
}

pub(crate) type FlushResult = std::io::Result<Option<DurableRevision>>;

impl WorkspaceServer {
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
        let plan = crate::model::WorkspaceMutationPlan::between(baseline, workspace);
        if plan.is_empty() {
            ClusterWriteScope::MetadataOnly
        } else {
            ClusterWriteScope::Pages {
                changed: plan.changed_pages,
                removed: plan.removed_pages,
            }
        }
    }

    pub(super) fn remember_persisted_workspace(&self) {
        *self.runtime.persisted_workspace.lock_or_log() = Some(self.workspace.clone());
        *self.runtime.edit_revision_baseline.lock_or_log() = self.workspace.clone();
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
}
