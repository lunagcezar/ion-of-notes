//! Transactional cluster snapshot initialization with post-wait coherent read.

use super::PostgresStore;
use super::collaboration::{read_collab, write_collab};
use super::workspace::{WorkspaceMeta, read_workspace, write_all_pages, write_meta};
use crate::collab::CollabState;
use crate::model::Workspace;
use std::io;

impl PostgresStore {
    /// Atomically initialize missing workspace/collaboration documents under a
    /// database advisory lock, then return both through one fresh
    /// repeatable-read snapshot.
    ///
    /// Initialization ownership is acquired and released in a READ COMMITTED
    /// transaction so the later repeatable-read transaction establishes its
    /// snapshot after any initialization commit it waited for. Existing
    /// documents are never read inside the lock-holding transaction, so a
    /// startup racing active mutations still returns a single committed state.
    pub fn initialize_or_load_snapshot<FW, FC>(
        &self,
        load_workspace: FW,
        load_collab: FC,
    ) -> io::Result<(Workspace, CollabState)>
    where
        FW: FnOnce() -> io::Result<Workspace>,
        FC: FnOnce() -> io::Result<CollabState>,
    {
        let mut client = self.pool.checkout()?;
        {
            let mut transaction = client.transaction().map_err(io::Error::other)?;
            transaction
                .execute("SELECT pg_advisory_xact_lock(4242424243)", &[])
                .map_err(io::Error::other)?;
            let workspace_exists: bool = transaction
                .query_one(
                    "SELECT EXISTS(SELECT 1 FROM workspace_meta WHERE id = 1)",
                    &[],
                )
                .map_err(io::Error::other)?
                .get(0);
            let collab_exists: bool = transaction
                .query_one("SELECT EXISTS(SELECT 1 FROM collab WHERE id = 1)", &[])
                .map_err(io::Error::other)?
                .get(0);
            if !workspace_exists {
                let seeded = load_workspace()?;
                write_meta(&mut transaction, &WorkspaceMeta::from_workspace(&seeded))?;
                write_all_pages(&mut transaction, &seeded)?;
            }
            if !collab_exists {
                let seeded = load_collab()?;
                write_collab(&mut transaction, &seeded)?;
            }
            transaction.commit().map_err(io::Error::other)?;
        }
        let mut transaction = client
            .build_transaction()
            .isolation_level(postgres::IsolationLevel::RepeatableRead)
            .start()
            .map_err(io::Error::other)?;
        let workspace = read_workspace(&mut transaction)?;
        let collaboration = read_collab(&mut transaction)?;
        transaction.commit().map_err(io::Error::other)?;
        match (workspace, collaboration) {
            (Some(workspace), Some(collaboration)) => Ok((workspace, collaboration)),
            _ => Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "cluster snapshot initialization did not produce both documents",
            )),
        }
    }
}
