//! Atomic cluster document mutations, durable publication/outcome records and CRDT storage.

use super::PostgresStore;
use super::collaboration::write_collab;
use super::fencing::{validate_cluster_write_commit, validate_cluster_write_start};
use super::snapshots::read_cluster_revisions;
use super::workspace::{
    WorkspaceMeta, write_all_pages_with_baseline, write_block_scoped, write_meta, write_page_scoped,
};
use crate::cluster::{
    ClusterMutationOutcome, ClusterPublication, ClusterWriteContext, ClusterWriteScope,
};
use crate::collab::CollabState;
use crate::model::{Workspace, now_iso};
use crate::store::{
    ClusterCrdtChanges, ClusterDocumentStore, ClusterProjectionSnapshot, ClusterRevisions,
    ClusterSnapshot,
};
use postgres::Transaction;
use std::io;

impl ClusterDocumentStore for PostgresStore {
    #[allow(clippy::too_many_arguments)]
    fn persist_cluster_documents_fenced(
        &self,
        context: &ClusterWriteContext,
        workspace_id: &str,
        workspace: Option<&Workspace>,
        collab: &CollabState,
        publication: &ClusterPublication,
        outcome: Option<&ClusterMutationOutcome>,
        crdt: &ClusterCrdtChanges,
    ) -> io::Result<()> {
        self.persist_cluster_documents_fenced_scoped(
            context,
            workspace_id,
            workspace,
            collab,
            publication,
            outcome,
            crdt,
            &ClusterWriteScope::Full,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn persist_cluster_documents_fenced_scoped(
        &self,
        context: &ClusterWriteContext,
        workspace_id: &str,
        workspace: Option<&Workspace>,
        collab: &CollabState,
        publication: &ClusterPublication,
        outcome: Option<&ClusterMutationOutcome>,
        crdt: &ClusterCrdtChanges,
        scope: &ClusterWriteScope,
    ) -> io::Result<()> {
        self.persist_cluster_documents_fenced_scoped_revisions(
            context,
            workspace_id,
            workspace,
            collab,
            publication,
            outcome,
            crdt,
            scope,
        )?;
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn persist_cluster_documents_fenced_scoped_revisions(
        &self,
        context: &ClusterWriteContext,
        workspace_id: &str,
        workspace: Option<&Workspace>,
        collab: &CollabState,
        publication: &ClusterPublication,
        outcome: Option<&ClusterMutationOutcome>,
        crdt: &ClusterCrdtChanges,
        scope: &ClusterWriteScope,
    ) -> io::Result<Option<ClusterRevisions>> {
        self.persist_cluster_documents_fenced_scoped_baseline(
            context,
            workspace_id,
            workspace,
            None,
            collab,
            publication,
            outcome,
            crdt,
            scope,
        )
    }

    fn persist_cluster_documents_fenced_scoped_baseline(
        &self,
        context: &ClusterWriteContext,
        workspace_id: &str,
        workspace: Option<&Workspace>,
        baseline: Option<&Workspace>,
        collab: &CollabState,
        publication: &ClusterPublication,
        outcome: Option<&ClusterMutationOutcome>,
        crdt: &ClusterCrdtChanges,
        scope: &ClusterWriteScope,
    ) -> io::Result<Option<ClusterRevisions>> {
        let mut client = self.pool.checkout()?;
        let mut transaction = client.transaction().map_err(io::Error::other)?;
        validate_cluster_write_start(&mut transaction, context, workspace_id)?;
        persist_cluster_documents_in_transaction_scoped_baseline(
            &mut transaction,
            workspace_id,
            workspace,
            baseline,
            collab,
            publication,
            outcome,
            crdt,
            scope,
        )?;
        validate_cluster_write_commit(&mut transaction, context, workspace_id)?;
        let revisions = read_cluster_revisions(&mut transaction)?;
        transaction.commit().map_err(io::Error::other)?;
        Ok(revisions)
    }

    fn persist_cluster_documents(
        &self,
        workspace_id: &str,
        workspace: Option<&Workspace>,
        collab: &CollabState,
        publication: &ClusterPublication,
        outcome: Option<&ClusterMutationOutcome>,
        crdt: &ClusterCrdtChanges,
    ) -> io::Result<()> {
        let mut client = self.pool.checkout()?;
        let mut transaction = client.transaction().map_err(io::Error::other)?;
        persist_cluster_documents_in_transaction(
            &mut transaction,
            workspace_id,
            workspace,
            collab,
            publication,
            outcome,
            crdt,
        )?;
        transaction.commit().map_err(io::Error::other)
    }

    fn load_cluster_snapshot(&self) -> io::Result<Option<ClusterSnapshot>> {
        PostgresStore::load_cluster_snapshot(self)
    }

    fn load_cluster_projection(&self) -> io::Result<Option<ClusterProjectionSnapshot>> {
        PostgresStore::load_cluster_projection(self)
    }

    fn cluster_revisions(&self) -> io::Result<Option<ClusterRevisions>> {
        PostgresStore::load_cluster_revisions(self)
    }

    fn load_cluster_projection_delta(
        &self,
        previous: &ClusterRevisions,
        known_page_markers: &[crate::store::ClusterPageMarker],
    ) -> io::Result<Option<crate::store::ClusterProjectionDelta>> {
        PostgresStore::load_cluster_projection_delta(self, previous, known_page_markers)
    }

    fn cluster_mutation_outcome(
        &self,
        workspace_id: &str,
        member_id: &str,
        id: &str,
    ) -> io::Result<Option<ClusterMutationOutcome>> {
        let mut client = self.pool.checkout()?;
        client
            .query_opt(
                "SELECT outcome_json FROM cluster_mutations
             WHERE workspace_id = $1 AND member_id = $2 AND mutation_id = $3",
                &[&workspace_id, &member_id, &id],
            )
            .map_err(io::Error::other)?
            .map(|row| serde_json::from_str(row.get(0)).map_err(io::Error::other))
            .transpose()
    }

    fn pending_cluster_publications(
        &self,
        workspace_id: &str,
        limit: usize,
    ) -> io::Result<Vec<ClusterPublication>> {
        let limit = i64::try_from(limit).unwrap_or(i64::MAX);
        let mut client = self.pool.checkout()?;
        client
            .query(
                "SELECT publication_id, event_json FROM cluster_publications
                 WHERE workspace_id = $1 ORDER BY sequence LIMIT $2",
                &[&workspace_id, &limit],
            )
            .map_err(io::Error::other)?
            .into_iter()
            .map(|row| ClusterPublication::from_storage(row.get(0), row.get(1)))
            .collect()
    }

    fn acknowledge_cluster_publication(&self, workspace_id: &str, id: &str) -> io::Result<()> {
        let mut client = self.pool.checkout()?;
        client
            .execute(
                "DELETE FROM cluster_publications WHERE workspace_id = $1 AND publication_id = $2",
                &[&workspace_id, &id],
            )
            .map_err(io::Error::other)?;
        Ok(())
    }

    fn load_cluster_crdt_document(
        &self,
        workspace_id: &str,
        page_id: &str,
    ) -> io::Result<Option<Vec<u8>>> {
        let mut client = self.pool.checkout()?;
        Ok(client
            .query_opt(
                "SELECT update_blob FROM cluster_crdt_documents
                 WHERE workspace_id = $1 AND page_id = $2",
                &[&workspace_id, &page_id],
            )
            .map_err(io::Error::other)?
            .map(|row| row.get(0)))
    }

    fn persist_cluster_crdt_document(
        &self,
        workspace_id: &str,
        page_id: &str,
        update: &[u8],
    ) -> io::Result<()> {
        let mut client = self.pool.checkout()?;
        client
            .execute(
                "INSERT INTO cluster_crdt_documents (workspace_id, page_id, update_blob, updated_at)
                 VALUES ($1, $2, $3, $4)
                 ON CONFLICT (workspace_id, page_id) DO UPDATE SET
                     update_blob = EXCLUDED.update_blob,
                     updated_at = EXCLUDED.updated_at",
                &[&workspace_id, &page_id, &update, &now_iso()],
            )
            .map_err(io::Error::other)?;
        Ok(())
    }

    fn persist_cluster_crdt_document_fenced(
        &self,
        context: &ClusterWriteContext,
        workspace_id: &str,
        page_id: &str,
        update: &[u8],
    ) -> io::Result<()> {
        let mut client = self.pool.checkout()?;
        let mut transaction = client.transaction().map_err(io::Error::other)?;
        validate_cluster_write_start(&mut transaction, context, workspace_id)?;
        transaction
            .execute(
                "INSERT INTO cluster_crdt_documents (workspace_id, page_id, update_blob, updated_at)
                 VALUES ($1, $2, $3, $4)
                 ON CONFLICT (workspace_id, page_id) DO UPDATE SET
                     update_blob = EXCLUDED.update_blob,
                     updated_at = EXCLUDED.updated_at",
                &[&workspace_id, &page_id, &update, &now_iso()],
            )
            .map_err(io::Error::other)?;
        validate_cluster_write_commit(&mut transaction, context, workspace_id)?;
        transaction.commit().map_err(io::Error::other)
    }

    fn cluster_crdt_documents(&self, workspace_id: &str) -> io::Result<Vec<(String, Vec<u8>)>> {
        let mut client = self.pool.checkout()?;
        client
            .query(
                "SELECT page_id, update_blob FROM cluster_crdt_documents
                 WHERE workspace_id = $1 ORDER BY page_id",
                &[&workspace_id],
            )
            .map_err(io::Error::other)?
            .into_iter()
            .map(|row| Ok((row.get(0), row.get(1))))
            .collect()
    }
}

fn persist_cluster_documents_in_transaction(
    transaction: &mut Transaction<'_>,
    workspace_id: &str,
    workspace: Option<&Workspace>,
    collab: &CollabState,
    publication: &ClusterPublication,
    outcome: Option<&ClusterMutationOutcome>,
    crdt: &ClusterCrdtChanges,
) -> io::Result<()> {
    persist_cluster_documents_in_transaction_scoped(
        transaction,
        workspace_id,
        workspace,
        collab,
        publication,
        outcome,
        crdt,
        &ClusterWriteScope::Full,
    )
}

#[allow(clippy::too_many_arguments)]
fn persist_cluster_documents_in_transaction_scoped(
    transaction: &mut Transaction<'_>,
    workspace_id: &str,
    workspace: Option<&Workspace>,
    collab: &CollabState,
    publication: &ClusterPublication,
    outcome: Option<&ClusterMutationOutcome>,
    crdt: &ClusterCrdtChanges,
    scope: &ClusterWriteScope,
) -> io::Result<()> {
    persist_cluster_documents_in_transaction_scoped_baseline(
        transaction,
        workspace_id,
        workspace,
        None,
        collab,
        publication,
        outcome,
        crdt,
        scope,
    )
}

#[allow(clippy::too_many_arguments)]
fn persist_cluster_documents_in_transaction_scoped_baseline(
    transaction: &mut Transaction<'_>,
    workspace_id: &str,
    workspace: Option<&Workspace>,
    baseline: Option<&Workspace>,
    collab: &CollabState,
    publication: &ClusterPublication,
    outcome: Option<&ClusterMutationOutcome>,
    crdt: &ClusterCrdtChanges,
    scope: &ClusterWriteScope,
) -> io::Result<()> {
    if let Some(workspace) = workspace {
        write_meta(transaction, &WorkspaceMeta::from_workspace(workspace))?;
        match scope {
            ClusterWriteScope::Full => {
                write_all_pages_with_baseline(transaction, workspace, baseline)?;
                transaction
                    .execute(
                        "DELETE FROM cluster_crdt_documents
                         WHERE workspace_id = $1
                           AND page_id NOT IN (SELECT id FROM workspace_pages)",
                        &[&workspace_id],
                    )
                    .map_err(io::Error::other)?;
            }
            ClusterWriteScope::MetadataOnly => {}
            ClusterWriteScope::Page(page_id) => {
                write_page_scoped(transaction, workspace, page_id, baseline)?;
            }
            ClusterWriteScope::Block { page_id, block_id } => {
                write_block_scoped(transaction, workspace, page_id, block_id, baseline)?;
            }
            ClusterWriteScope::Pages { changed, removed } => {
                for page_id in removed {
                    transaction
                        .execute(
                            "DELETE FROM workspace_blocks WHERE page_id = $1",
                            &[&page_id],
                        )
                        .map_err(io::Error::other)?;
                    transaction
                        .execute("DELETE FROM workspace_pages WHERE id = $1", &[&page_id])
                        .map_err(io::Error::other)?;
                    transaction
                        .execute(
                            "DELETE FROM cluster_crdt_documents
                             WHERE workspace_id = $1 AND page_id = $2",
                            &[&workspace_id, &page_id],
                        )
                        .map_err(io::Error::other)?;
                }
                for page_id in changed {
                    write_page_scoped(transaction, workspace, page_id, baseline)?;
                }
            }
        }
    }
    apply_postgres_crdt_changes(transaction, workspace_id, crdt)?;
    write_collab(transaction, collab)?;
    let event = serde_json::to_string(&publication.event).map_err(io::Error::other)?;
    transaction
        .execute(
            "INSERT INTO cluster_publications (workspace_id, publication_id, event_json)
             VALUES ($1, $2, $3)",
            &[&workspace_id, &publication.id, &event],
        )
        .map_err(io::Error::other)?;
    if let Some(outcome) = outcome {
        let json = serde_json::to_string(outcome).map_err(io::Error::other)?;
        transaction
            .execute(
                "INSERT INTO cluster_mutations (workspace_id, member_id, mutation_id, outcome_json)
                 VALUES ($1, $2, $3, $4)",
                &[
                    &workspace_id,
                    &outcome.identity.member_id,
                    &outcome.identity.id,
                    &json,
                ],
            )
            .map_err(io::Error::other)?;
    }
    Ok(())
}

fn apply_postgres_crdt_changes(
    transaction: &mut Transaction<'_>,
    workspace_id: &str,
    crdt: &ClusterCrdtChanges,
) -> io::Result<()> {
    for page_id in &crdt.removed {
        transaction
            .execute(
                "DELETE FROM cluster_crdt_documents WHERE workspace_id = $1 AND page_id = $2",
                &[&workspace_id, page_id],
            )
            .map_err(io::Error::other)?;
    }
    for (page_id, update) in &crdt.documents {
        transaction
            .execute(
                "INSERT INTO cluster_crdt_documents (workspace_id, page_id, update_blob, updated_at)
                 VALUES ($1, $2, $3, $4)
                 ON CONFLICT (workspace_id, page_id) DO UPDATE SET
                     update_blob = EXCLUDED.update_blob,
                     updated_at = EXCLUDED.updated_at",
                &[&workspace_id, page_id, update, &now_iso()],
            )
            .map_err(io::Error::other)?;
    }
    Ok(())
}
