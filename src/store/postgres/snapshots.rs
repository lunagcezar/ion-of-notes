//! Repeatable-read snapshots and atomic snapshot-store persistence.

use super::PostgresStore;
use super::collaboration::{read_collab, write_collab};
use super::workspace::{
    WorkspaceMeta, delete_block_subtree, find_block_slot, read_workspace, refresh_positions,
    write_all_pages, write_block_row, write_blocks_recursive, write_meta, write_page,
};
use crate::collab::CollabState;
use crate::model::Workspace;
use crate::store::{ClusterSnapshot, SnapshotStore};
use std::io;

impl PostgresStore {
    /// Load the workspace snapshot, if present, from one repeatable-read
    /// transaction so metadata, pages and blocks cannot mix commits.
    pub fn load_workspace(&self) -> io::Result<Option<Workspace>> {
        let mut client = self.pool.checkout()?;
        let mut transaction = client
            .build_transaction()
            .isolation_level(postgres::IsolationLevel::RepeatableRead)
            .start()
            .map_err(io::Error::other)?;
        let workspace = read_workspace(&mut transaction)?;
        transaction.commit().map_err(io::Error::other)?;
        Ok(workspace)
    }

    /// Load workspace and collaboration state from one committed snapshot.
    pub fn load_cluster_snapshot(&self) -> io::Result<Option<ClusterSnapshot>> {
        let mut client = self.pool.checkout()?;
        let mut transaction = client
            .build_transaction()
            .isolation_level(postgres::IsolationLevel::RepeatableRead)
            .start()
            .map_err(io::Error::other)?;
        let workspace = read_workspace(&mut transaction)?;
        let collaboration = read_collab(&mut transaction)?;
        transaction.commit().map_err(io::Error::other)?;
        match (workspace, collaboration) {
            (Some(workspace), Some(collaboration)) => Ok(Some(ClusterSnapshot {
                workspace,
                collaboration,
            })),
            _ => Ok(None),
        }
    }

    /// Persist one workspace snapshot.
    pub fn persist_workspace(&self, workspace: &Workspace) -> io::Result<()> {
        let mut client = self.pool.checkout()?;
        let mut transaction = client.transaction().map_err(io::Error::other)?;
        write_meta(&mut transaction, &WorkspaceMeta::from_workspace(workspace))?;
        write_all_pages(&mut transaction, workspace)?;
        transaction.commit().map_err(io::Error::other)
    }

    /// Load the collaboration document, if present, from one repeatable-read
    /// transaction so metadata and history versions share one snapshot.
    pub fn load_collab(&self) -> io::Result<Option<CollabState>> {
        let mut client = self.pool.checkout()?;
        let mut transaction = client
            .build_transaction()
            .isolation_level(postgres::IsolationLevel::RepeatableRead)
            .start()
            .map_err(io::Error::other)?;
        let collab = read_collab(&mut transaction)?;
        transaction.commit().map_err(io::Error::other)?;
        Ok(collab)
    }

    /// Persist one collaboration snapshot.
    pub fn persist_collab(&self, state: &CollabState) -> io::Result<()> {
        let mut client = self.pool.checkout()?;
        let mut transaction = client.transaction().map_err(io::Error::other)?;
        write_collab(&mut transaction, state)?;
        transaction.commit().map_err(io::Error::other)
    }
}

impl SnapshotStore for PostgresStore {
    fn persist_snapshots(&self, workspace: &Workspace, collab: &CollabState) -> io::Result<()> {
        let mut client = self.pool.checkout()?;
        let mut transaction = client.transaction().map_err(io::Error::other)?;
        write_meta(&mut transaction, &WorkspaceMeta::from_workspace(workspace))?;
        write_all_pages(&mut transaction, workspace)?;
        write_collab(&mut transaction, collab)?;
        transaction.commit().map_err(io::Error::other)
    }

    fn persist_page(
        &self,
        workspace: &Workspace,
        collab: &CollabState,
        page_id: &str,
    ) -> io::Result<()> {
        let mut client = self.pool.checkout()?;
        let mut transaction = client.transaction().map_err(io::Error::other)?;
        write_meta(&mut transaction, &WorkspaceMeta::from_workspace(workspace))?;
        match workspace.pages.iter().position(|page| page.id == page_id) {
            Some(position) => {
                write_page(&mut transaction, &workspace.pages[position], position)?;
                transaction
                    .execute(
                        "DELETE FROM workspace_blocks WHERE page_id = $1",
                        &[&page_id],
                    )
                    .map_err(io::Error::other)?;
                write_blocks_recursive(
                    &mut transaction,
                    page_id,
                    None,
                    &workspace.pages[position].blocks,
                )?;
            }
            None => {
                transaction
                    .execute(
                        "DELETE FROM workspace_blocks WHERE page_id = $1",
                        &[&page_id],
                    )
                    .map_err(io::Error::other)?;
                transaction
                    .execute("DELETE FROM workspace_pages WHERE id = $1", &[&page_id])
                    .map_err(io::Error::other)?;
            }
        }
        refresh_positions(&mut transaction, workspace)?;
        write_collab(&mut transaction, collab)?;
        transaction.commit().map_err(io::Error::other)
    }

    fn persist_block(
        &self,
        workspace: &Workspace,
        collab: &CollabState,
        page_id: &str,
        block_id: &str,
    ) -> io::Result<()> {
        let mut client = self.pool.checkout()?;
        let mut transaction = client.transaction().map_err(io::Error::other)?;
        write_meta(&mut transaction, &WorkspaceMeta::from_workspace(workspace))?;
        let Some(position) = workspace.pages.iter().position(|page| page.id == page_id) else {
            transaction.commit().map_err(io::Error::other)?;
            return Ok(());
        };
        write_page(&mut transaction, &workspace.pages[position], position)?;
        match find_block_slot(&workspace.pages[position].blocks, block_id, None) {
            Some((parent_id, block_position, block)) => {
                write_block_row(
                    &mut transaction,
                    page_id,
                    parent_id.as_deref(),
                    block_position,
                    block,
                )?;
            }
            None => delete_block_subtree(&mut transaction, page_id, block_id)?,
        }
        write_collab(&mut transaction, collab)?;
        transaction.commit().map_err(io::Error::other)
    }
}
