//! Persistence port traits and cluster snapshot DTOs (spec 0658).

use std::io;

use serde::{Deserialize, Serialize};

use crate::collab::CollabState;
use crate::model::{Page, Workspace};

/// Persistence port for workspace snapshots.
///
/// The trait is deliberately small (Interface Segregation): the core only
/// needs to persist a snapshot after a successful mutation.
pub trait WorkspaceStore: Send + Sync {
    /// Persist one full workspace snapshot.
    fn persist(&self, workspace: &Workspace) -> io::Result<()>;

    /// Reload the last durable workspace snapshot, when the adapter supports it.
    fn load(&self) -> io::Result<Option<Workspace>> {
        Ok(None)
    }
}

/// Persistence port for collaboration state.
pub trait CollabStore: Send + Sync {
    /// Persist one full collaboration snapshot.
    ///
    /// Durable adapters accept identical retries and prune revisions omitted
    /// from the snapshot. A retained (page ID, version) pair is immutable.
    /// Conflicting contents or duplicate incoming keys fail the whole write.
    fn persist(&self, state: &CollabState) -> io::Result<()>;

    /// Reload the last durable collaboration snapshot, when supported.
    fn load(&self) -> io::Result<Option<CollabState>> {
        Ok(None)
    }
}

/// Stored response for a retry-safe v2 mutation (spec 0681).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoredIdempotentResponse {
    pub fingerprint: String,
    pub status: u16,
    pub body: String,
    /// Unix timestamp when this receipt was recorded; zero for legacy rows.
    #[serde(default)]
    pub created_at: u64,
}

/// Atomic snapshot port for adapters that can commit both documents together.
pub trait SnapshotStore: Send + Sync {
    /// Persist workspace and collaboration state in one durable commit.
    fn persist_snapshots(&self, workspace: &Workspace, collab: &CollabState) -> io::Result<()>;

    /// Persist one page (plus workspace metadata and collaboration state).
    ///
    /// Adapters that store whole documents can use the default full snapshot.
    fn persist_page(
        &self,
        workspace: &Workspace,
        collab: &CollabState,
        page_id: &str,
    ) -> io::Result<()> {
        let _ = page_id;
        self.persist_snapshots(workspace, collab)
    }

    /// Persist one block plus its page metadata and collaboration state.
    ///
    /// Adapters without a block table can fall back to the page write.
    fn persist_block(
        &self,
        workspace: &Workspace,
        collab: &CollabState,
        page_id: &str,
        block_id: &str,
    ) -> io::Result<()> {
        let _ = block_id;
        self.persist_page(workspace, collab, page_id)
    }

    /// Persist a workspace/collaboration snapshot together with an optional
    /// retryable mutation outcome in one durable transaction (spec 0697).
    ///
    /// `page_id`/`block_id` narrow the workspace write like `persist_page` and
    /// `persist_block`. Adapters that can commit the outcome atomically
    /// override this method; the default preserves old adapters by storing the
    /// outcome after the snapshot write.
    fn persist_with_outcome(
        &self,
        workspace: &Workspace,
        collab: &CollabState,
        page_id: Option<&str>,
        block_id: Option<&str>,
        outcome: Option<&crate::cluster::ClusterMutationOutcome>,
    ) -> io::Result<()> {
        match (page_id, block_id) {
            (Some(page_id), Some(block_id)) => {
                self.persist_block(workspace, collab, page_id, block_id)?
            }
            (Some(page_id), None) => self.persist_page(workspace, collab, page_id)?,
            _ => self.persist_snapshots(workspace, collab)?,
        }
        if let Some(outcome) = outcome {
            self.store_mutation_outcome(&workspace.settings.id, outcome)?;
        }
        Ok(())
    }

    /// Load a previously stored retryable mutation outcome (spec 0697).
    fn load_mutation_outcome(
        &self,
        workspace_id: &str,
        member_id: &str,
        mutation_id: &str,
    ) -> io::Result<Option<crate::cluster::ClusterMutationOutcome>> {
        let _ = (workspace_id, member_id, mutation_id);
        Ok(None)
    }

    /// Store one retryable mutation outcome when the adapter does not override
    /// the atomic `persist_with_outcome` path (spec 0697).
    fn store_mutation_outcome(
        &self,
        workspace_id: &str,
        outcome: &crate::cluster::ClusterMutationOutcome,
    ) -> io::Result<()> {
        let _ = (workspace_id, outcome);
        Ok(())
    }

    /// Load a previously stored idempotent mutation response when the
    /// adapter supports durable retry receipts (spec 0681).
    fn load_idempotent_response(
        &self,
        workspace_id: &str,
        member_id: &str,
        mutation_id: &str,
    ) -> io::Result<Option<StoredIdempotentResponse>> {
        let _ = (workspace_id, member_id, mutation_id);
        Ok(None)
    }

    /// Store one idempotent mutation response so another node or a restart
    /// can replay it without repeating the write (spec 0681).
    fn store_idempotent_response(
        &self,
        workspace_id: &str,
        member_id: &str,
        mutation_id: &str,
        response: &StoredIdempotentResponse,
    ) -> io::Result<()> {
        let _ = (workspace_id, member_id, mutation_id, response);
        Ok(())
    }

    /// Delete one expired durable idempotency receipt (spec 0702).
    fn delete_idempotent_response(
        &self,
        workspace_id: &str,
        member_id: &str,
        mutation_id: &str,
    ) -> io::Result<()> {
        let _ = (workspace_id, member_id, mutation_id);
        Ok(())
    }

    /// Delete durable idempotency receipts older than the retention cutoff
    /// and return how many rows were removed (spec 0702).
    fn prune_idempotent_responses(
        &self,
        workspace_id: &str,
        older_than_unix: u64,
    ) -> io::Result<usize> {
        let _ = (workspace_id, older_than_unix);
        Ok(0)
    }
}

/// Authoritative collaborative document changes committed with a cluster
/// snapshot (ADR-025). The workspace, collaboration, outbox, outcome and CRDT
/// documents share one transaction.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ClusterCrdtChanges {
    pub documents: Vec<(String, Vec<u8>)>,
    pub removed: Vec<String>,
}

impl ClusterCrdtChanges {
    pub fn is_empty(&self) -> bool {
        self.documents.is_empty() && self.removed.is_empty()
    }
}

/// Authoritative document revisions and row identities read cheaply without
/// loading documents. Markers change on every committed rewrite even when a
/// logical document version counter (for example collaboration membership
/// shares) stays unchanged.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClusterRevisions {
    pub workspace: u64,
    pub collaboration: u64,
    pub workspace_marker: String,
    pub collaboration_marker: String,
}

/// Workspace and collaboration state loaded from one committed snapshot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClusterSnapshot {
    pub workspace: Workspace,
    pub collaboration: CollabState,
}

/// One committed snapshot paired with the authoritative revisions read from
/// the same repeatable-read transaction (spec 524).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClusterProjectionSnapshot {
    pub snapshot: ClusterSnapshot,
    pub revisions: ClusterRevisions,
    /// Per-page change markers read with the projection so later revision
    /// changes can load only affected pages (spec 559).
    pub page_markers: Vec<ClusterPageMarker>,
}

/// Stable identity of one page's committed content and block rows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClusterPageMarker {
    pub page_id: String,
    pub marker: String,
}

/// One changed page and its new marker.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClusterPageSnapshot {
    pub page: Page,
    pub marker: String,
}

/// Incremental projection update between a cached projection and the current
/// authoritative snapshot. `workspace_head` contains metadata with no pages.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClusterProjectionDelta {
    pub workspace_head: Workspace,
    pub page_order: Vec<String>,
    pub changed_pages: Vec<ClusterPageSnapshot>,
    pub removed_pages: Vec<String>,
    pub collaboration: Option<CollabState>,
    pub revisions: ClusterRevisions,
}

/// Atomic document persistence and ordered publication for a shared workspace.
pub trait ClusterDocumentStore: SnapshotStore {
    #[allow(clippy::too_many_arguments)]
    fn persist_cluster_documents_fenced(
        &self,
        context: &crate::cluster::ClusterWriteContext,
        workspace_id: &str,
        workspace: Option<&Workspace>,
        collab: &CollabState,
        publication: &crate::cluster::ClusterPublication,
        outcome: Option<&crate::cluster::ClusterMutationOutcome>,
        crdt: &ClusterCrdtChanges,
    ) -> io::Result<()> {
        let _ = context;
        self.persist_cluster_documents(workspace_id, workspace, collab, publication, outcome, crdt)
    }

    /// Scoped variant of a fenced write. Adapters may persist only affected
    /// pages/blocks for ordinary edits; the default preserves full-snapshot
    /// behavior so existing adapters remain correct.
    #[allow(clippy::too_many_arguments)]
    fn persist_cluster_documents_fenced_scoped(
        &self,
        context: &crate::cluster::ClusterWriteContext,
        workspace_id: &str,
        workspace: Option<&Workspace>,
        collab: &CollabState,
        publication: &crate::cluster::ClusterPublication,
        outcome: Option<&crate::cluster::ClusterMutationOutcome>,
        crdt: &ClusterCrdtChanges,
        scope: &crate::cluster::ClusterWriteScope,
    ) -> io::Result<()> {
        let _ = scope;
        self.persist_cluster_documents_fenced(
            context,
            workspace_id,
            workspace,
            collab,
            publication,
            outcome,
            crdt,
        )
    }

    /// Fenced scoped write that reports the exact authoritative revisions
    /// committed by this transaction, so the caller can cache its own
    /// projection without a racing follow-up read (spec 524).
    #[allow(clippy::too_many_arguments)]
    fn persist_cluster_documents_fenced_scoped_revisions(
        &self,
        context: &crate::cluster::ClusterWriteContext,
        workspace_id: &str,
        workspace: Option<&Workspace>,
        collab: &CollabState,
        publication: &crate::cluster::ClusterPublication,
        outcome: Option<&crate::cluster::ClusterMutationOutcome>,
        crdt: &ClusterCrdtChanges,
        scope: &crate::cluster::ClusterWriteScope,
    ) -> io::Result<Option<ClusterRevisions>> {
        self.persist_cluster_documents_fenced_scoped(
            context,
            workspace_id,
            workspace,
            collab,
            publication,
            outcome,
            crdt,
            scope,
        )?;
        Ok(None)
    }

    /// Fenced scoped write with the last persisted workspace baseline. Full
    /// snapshot adapters may reuse unchanged rows whose payloads are shared
    /// with that baseline (spec 560).
    #[allow(clippy::too_many_arguments)]
    fn persist_cluster_documents_fenced_scoped_baseline(
        &self,
        context: &crate::cluster::ClusterWriteContext,
        workspace_id: &str,
        workspace: Option<&Workspace>,
        baseline: Option<&Workspace>,
        collab: &CollabState,
        publication: &crate::cluster::ClusterPublication,
        outcome: Option<&crate::cluster::ClusterMutationOutcome>,
        crdt: &ClusterCrdtChanges,
        scope: &crate::cluster::ClusterWriteScope,
    ) -> io::Result<Option<ClusterRevisions>> {
        let _ = baseline;
        self.persist_cluster_documents_fenced_scoped_revisions(
            context,
            workspace_id,
            workspace,
            collab,
            publication,
            outcome,
            crdt,
            scope,
        )
    }

    fn persist_cluster_documents(
        &self,
        workspace_id: &str,
        workspace: Option<&Workspace>,
        collab: &CollabState,
        publication: &crate::cluster::ClusterPublication,
        outcome: Option<&crate::cluster::ClusterMutationOutcome>,
        crdt: &ClusterCrdtChanges,
    ) -> io::Result<()>;

    fn cluster_mutation_outcome(
        &self,
        workspace_id: &str,
        member_id: &str,
        id: &str,
    ) -> io::Result<Option<crate::cluster::ClusterMutationOutcome>>;

    fn pending_cluster_publications(
        &self,
        workspace_id: &str,
        limit: usize,
    ) -> io::Result<Vec<crate::cluster::ClusterPublication>>;

    fn acknowledge_cluster_publication(&self, workspace_id: &str, id: &str) -> io::Result<()>;

    /// Load the authoritative collaborative document state for one page.
    fn load_cluster_crdt_document(
        &self,
        workspace_id: &str,
        page_id: &str,
    ) -> io::Result<Option<Vec<u8>>>;

    /// Persist one authoritative collaborative document state outside a
    /// workspace mutation transaction (for example when a page seeds lazily).
    fn persist_cluster_crdt_document(
        &self,
        workspace_id: &str,
        page_id: &str,
        update: &[u8],
    ) -> io::Result<()>;

    fn persist_cluster_crdt_document_fenced(
        &self,
        context: &crate::cluster::ClusterWriteContext,
        workspace_id: &str,
        page_id: &str,
        update: &[u8],
    ) -> io::Result<()> {
        let _ = context;
        self.persist_cluster_crdt_document(workspace_id, page_id, update)
    }

    /// Load workspace and collaboration state through one consistent snapshot.
    fn load_cluster_snapshot(&self) -> io::Result<Option<ClusterSnapshot>> {
        Ok(None)
    }

    /// Load one coherent projection snapshot and its authoritative revision
    /// markers from the same transaction. Adapters that cannot provide both
    /// atomically return `None` and the server falls back to a full snapshot
    /// load without caching its markers.
    fn load_cluster_projection(&self) -> io::Result<Option<ClusterProjectionSnapshot>> {
        Ok(None)
    }

    /// Read only the authoritative workspace and collaboration revisions from
    /// one consistent lightweight query. Adapters that cannot answer without a
    /// full snapshot return `None`, preserving the full-load fallback.
    fn cluster_revisions(&self) -> io::Result<Option<ClusterRevisions>> {
        Ok(None)
    }

    /// Load only the metadata, changed pages and collaboration document since
    /// a cached coherent projection. Adapters that cannot compare per-page
    /// markers return `None`, preserving the full coherent snapshot fallback.
    fn load_cluster_projection_delta(
        &self,
        previous: &ClusterRevisions,
        known_page_markers: &[ClusterPageMarker],
    ) -> io::Result<Option<ClusterProjectionDelta>> {
        let _ = (previous, known_page_markers);
        Ok(None)
    }

    /// Load every authoritative collaborative document state in the workspace.
    fn cluster_crdt_documents(&self, workspace_id: &str) -> io::Result<Vec<(String, Vec<u8>)>>;
}

/// One shared rate-limit decision.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RateLimitHit {
    pub allowed: bool,
    pub retry_after: u64,
}

/// Shared rate-limit store (in-process or SQLite today; Redis later).
pub trait RateLimitStore: Send + Sync {
    /// Account for one request under `key` in a fixed `window_secs` window.
    fn check(&self, key: &str, window_secs: u64, limit: u32, now: u64) -> io::Result<RateLimitHit>;

    /// Readiness probe for the shared store; local stores need no probe.
    fn health(&self) -> io::Result<()> {
        Ok(())
    }
}
