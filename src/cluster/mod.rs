//! Multi-node coordination ports and adapters (ADR-023, specs 401-408).

pub(crate) mod consumption;
pub mod content;
pub mod deployment;
pub mod events;
mod failure;
mod mutations;
#[cfg(feature = "postgres")]
pub mod postgres;
pub(crate) mod publication;
mod recovery;
pub mod revision;
pub mod workers;

pub use content::{ContentStore, InMemoryContentStore, LocalContentStore};
pub use deployment::{
    DatabaseBackend, DeploymentConfig, DeploymentError, DeploymentMode, MediaBackend,
    RealtimeBackend, RuntimeBackend, RuntimeDatabase, RuntimeFeatures, WorkerBackend,
    deployment_from_env, resolve_runtime_backend, validate_deployment,
};
pub use events::{
    ClusterEvent, ClusterEventBus, ClusterEventProgress, ClusterPublication,
    ClusterSubscriptionEvent, CrdtReseed, EventEnvelope, EventPage, InMemoryEventBus,
};
pub use failure::{ClusterDocument, ClusterFailure};
pub use mutations::{ClusterMutationIdentity, ClusterMutationOutcome, CommittedMutationResource};
#[cfg(feature = "postgres")]
pub use postgres::{
    CleanupOutcome, OWNERSHIP_CLEANUP_LOCK_TIMEOUT_MS, OWNERSHIP_CLEANUP_POOL_TIMEOUT_MS,
    OWNERSHIP_CLEANUP_STATEMENT_TIMEOUT_MS, OwnershipCleanupMetrics,
    PUBLICATION_MAINTENANCE_DEFAULT_BATCHES, PUBLICATION_MAINTENANCE_DEFAULT_TIME,
    PUBLICATION_MAINTENANCE_DEFAULT_WORKSPACES, PostgresSharedAdapters,
    PublicationMaintenanceBudget, PublicationMaintenanceProgress,
};
pub use recovery::{RecoveryMetrics, ReseedOutcome};
pub use revision::{InMemoryRevisionCoordinator, RevisionCoordinator, WorkspaceLease};
pub use workers::{InMemoryWorkerCoordinator, JobLease, WorkerCoordinator};

use std::io;
use std::sync::Arc;

/// Resumable background maintenance work (deferred ownership cleanup and
/// publication-identity pruning). Implementations must be bounded per call
/// and safe to run without the shared server mutex (spec 557).
pub trait ClusterMaintenance: Send + Sync {
    fn run_cluster_maintenance(
        &self,
        after_workspace: Option<&str>,
    ) -> io::Result<ClusterMaintenanceReport>;
}

/// Progress returned by one bounded maintenance slice.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ClusterMaintenanceReport {
    pub deferred_cleanups_resolved: u64,
    pub publications_deleted: u64,
    pub next_cursor: Option<String>,
    pub has_more: bool,
}

/// Durable fencing and expected-revision context for a clustered write.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClusterWriteContext {
    pub workspace_id: String,
    pub node_id: String,
    pub lease_token: String,
    pub expected_workspace_revision: u64,
    pub expected_collaboration_revision: u64,
}

/// Scope hint carried from the server mutation path to document adapters.
/// Structural or unknown changes use `Full`; ordinary page/block edits allow
/// row-scoped persistence without scanning/serializing the whole workspace.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum ClusterWriteScope {
    #[default]
    Full,
    MetadataOnly,
    Page(String),
    Block {
        page_id: String,
        block_id: String,
    },
    /// Explicit page-level structural diff: changed pages (added/modified/
    /// moved/repositioned) and removed pages. Used for create/delete/move/
    /// import/replace paths detected from copy-on-write page handles.
    Pages {
        changed: Vec<String>,
        removed: Vec<String>,
    },
}

/// Optional multi-node adapters attached to a [`crate::server::WorkspaceServer`].
#[derive(Clone)]
pub struct ClusterWiring {
    node_id: String,
    revision: Arc<dyn RevisionCoordinator>,
    content: Arc<dyn ContentStore>,
    events: Arc<dyn ClusterEventBus>,
    workers: Arc<dyn WorkerCoordinator>,
}

impl ClusterWiring {
    pub fn new(
        node_id: impl Into<String>,
        revision: Arc<dyn RevisionCoordinator>,
        content: Arc<dyn ContentStore>,
        events: Arc<dyn ClusterEventBus>,
        workers: Arc<dyn WorkerCoordinator>,
    ) -> Self {
        Self {
            node_id: node_id.into(),
            revision,
            content,
            events,
            workers,
        }
    }

    pub fn node_id(&self) -> &str {
        &self.node_id
    }

    pub fn revision(&self) -> &Arc<dyn RevisionCoordinator> {
        &self.revision
    }

    pub fn content(&self) -> &Arc<dyn ContentStore> {
        &self.content
    }

    pub fn events(&self) -> &Arc<dyn ClusterEventBus> {
        &self.events
    }

    pub fn workers(&self) -> &Arc<dyn WorkerCoordinator> {
        &self.workers
    }

    /// Claim worker ownership using this wiring's node id. Callers that hold a
    /// shared server lock should clone the wiring, release the lock and call
    /// this method outside it (spec 555).
    pub fn claim_worker(
        &self,
        job_id: &str,
        now_ms: u64,
        ttl_ms: u64,
    ) -> io::Result<Option<crate::cluster::JobLease>> {
        self.workers.claim(job_id, &self.node_id, now_ms, ttl_ms)
    }

    /// Renew worker ownership outside any shared server lock (spec 555).
    pub fn renew_worker(
        &self,
        lease: &crate::cluster::JobLease,
        now_ms: u64,
        ttl_ms: u64,
    ) -> io::Result<Option<crate::cluster::JobLease>> {
        self.workers.renew(lease, now_ms, ttl_ms)
    }

    /// Release worker ownership outside any shared server lock (spec 555).
    pub fn release_worker(&self, lease: &crate::cluster::JobLease) -> io::Result<()> {
        self.workers.release(lease)
    }
}
