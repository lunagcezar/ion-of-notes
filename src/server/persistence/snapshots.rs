//! Transactional snapshot and mutation-outcome persistence helpers.

use super::worker::{PersistStores, PersistWrite};
use crate::cluster::ClusterMutationOutcome;
use crate::collab::CollabState;
use crate::model::Workspace;
use crate::store::{CollabStore, SnapshotStore, WorkspaceStore};
use std::io;

pub(super) struct PersistSelection<'a> {
    pub(super) page_id: Option<&'a str>,
    pub(super) block_id: Option<&'a str>,
    pub(super) outcome: Option<&'a ClusterMutationOutcome>,
}

pub(super) fn run_persist_job(stores: &PersistStores, job: &PersistWrite) -> io::Result<()> {
    persist_workspace(
        stores.workspace.as_ref(),
        stores.collab.as_ref(),
        stores.snapshot.as_deref(),
        &job.workspace,
        &job.collab,
        PersistSelection {
            page_id: job.page_id.as_deref(),
            block_id: job.block_id.as_deref(),
            outcome: job.outcome.as_ref(),
        },
    )
}

pub(super) fn persist_workspace(
    workspace_store: &dyn WorkspaceStore,
    collab_store: &dyn CollabStore,
    snapshot: Option<&dyn SnapshotStore>,
    workspace: &Workspace,
    collab: &CollabState,
    selection: PersistSelection<'_>,
) -> io::Result<()> {
    if let Some(store) = snapshot {
        let (page_id, block_id) = if selection.page_id == Some("*") {
            (None, None)
        } else {
            (selection.page_id, selection.block_id)
        };
        return store.persist_with_outcome(workspace, collab, page_id, block_id, selection.outcome);
    }
    workspace_store.persist(workspace)?;
    collab_store.persist(collab)
}
