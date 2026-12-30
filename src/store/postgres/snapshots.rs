//! Repeatable-read snapshots and atomic snapshot-store persistence.

use super::PostgresStore;
use super::collaboration::{read_collab, write_collab};
use super::workspace::{
    WorkspaceMeta, delete_block_subtree, find_block_slot, read_page_markers,
    read_pages_with_blocks, read_workspace, read_workspace_head, refresh_positions,
    write_all_pages, write_block_row, write_blocks_recursive, write_meta, write_page,
};
use crate::cluster::ClusterMutationOutcome;
use crate::collab::CollabState;
use crate::model::Workspace;
use crate::store::{
    ClusterPageMarker, ClusterPageSnapshot, ClusterProjectionDelta, ClusterProjectionSnapshot,
    ClusterRevisions, ClusterSnapshot, SnapshotStore, StoredIdempotentResponse,
};
use std::collections::HashMap;
use std::io;

/// Read authoritative workspace/collaboration versions and change markers
/// through the caller's transaction so they observe its established snapshot.
pub(super) fn read_cluster_revisions<C: postgres::GenericClient>(
    client: &mut C,
) -> io::Result<Option<ClusterRevisions>> {
    let row = client
        .query_one(
            "SELECT
                (SELECT (json::jsonb->>'version')::bigint FROM workspace_meta WHERE id = 1),
                (SELECT updated_at || ':' || xmin::text
                 FROM workspace_meta WHERE id = 1),
                (SELECT (json::jsonb->>'version')::bigint FROM collab WHERE id = 1),
                (SELECT updated_at || ':' || xmin::text
                 FROM collab WHERE id = 1)",
            &[],
        )
        .map_err(io::Error::other)?;
    let workspace: Option<i64> = row.get(0);
    let workspace_marker: Option<String> = row.get(1);
    let collaboration: Option<i64> = row.get(2);
    let collaboration_marker: Option<String> = row.get(3);
    match (
        workspace,
        workspace_marker,
        collaboration,
        collaboration_marker,
    ) {
        (
            Some(workspace),
            Some(workspace_marker),
            Some(collaboration),
            Some(collaboration_marker),
        ) => Ok(Some(ClusterRevisions {
            workspace: u64::try_from(workspace).unwrap_or(0),
            collaboration: u64::try_from(collaboration).unwrap_or(0),
            workspace_marker,
            collaboration_marker,
        })),
        _ => Ok(None),
    }
}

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

    /// Read only the authoritative workspace/collaboration JSON revisions
    /// from one repeatable-read statement without loading pages/blocks/history.
    pub fn load_cluster_revisions(&self) -> io::Result<Option<ClusterRevisions>> {
        let mut client = self.pool.checkout()?;
        let mut transaction = client
            .build_transaction()
            .isolation_level(postgres::IsolationLevel::RepeatableRead)
            .start()
            .map_err(io::Error::other)?;
        let revisions = read_cluster_revisions(&mut transaction)?;
        transaction.commit().map_err(io::Error::other)?;
        Ok(revisions)
    }

    /// Load workspace and collaboration state from one committed snapshot.
    pub fn load_cluster_snapshot(&self) -> io::Result<Option<ClusterSnapshot>> {
        Ok(self
            .load_cluster_projection()?
            .map(|projection| projection.snapshot))
    }

    /// Load the workspace/collaboration snapshot and the authoritative
    /// revision markers from one repeatable-read transaction (spec 524).
    pub fn load_cluster_projection(&self) -> io::Result<Option<ClusterProjectionSnapshot>> {
        let mut client = self.pool.checkout()?;
        let mut transaction = client
            .build_transaction()
            .isolation_level(postgres::IsolationLevel::RepeatableRead)
            .start()
            .map_err(io::Error::other)?;
        let workspace = read_workspace(&mut transaction)?;
        let collaboration = read_collab(&mut transaction)?;
        let revisions = read_cluster_revisions(&mut transaction)?;
        let page_markers = read_page_markers(&mut transaction)?
            .into_iter()
            .map(|(page_id, marker)| ClusterPageMarker { page_id, marker })
            .collect();
        transaction.commit().map_err(io::Error::other)?;
        match (workspace, collaboration, revisions) {
            (Some(workspace), Some(collaboration), Some(revisions)) => {
                Ok(Some(ClusterProjectionSnapshot {
                    snapshot: ClusterSnapshot {
                        workspace,
                        collaboration,
                    },
                    revisions,
                    page_markers,
                }))
            }
            _ => Ok(None),
        }
    }

    /// Load only changed pages, metadata and (when changed) collaboration
    /// relative to a cached projection's revisions and page markers (spec 559).
    pub fn load_cluster_projection_delta(
        &self,
        previous: &ClusterRevisions,
        known_page_markers: &[ClusterPageMarker],
    ) -> io::Result<Option<ClusterProjectionDelta>> {
        let mut client = self.pool.checkout()?;
        let mut transaction = client
            .build_transaction()
            .isolation_level(postgres::IsolationLevel::RepeatableRead)
            .start()
            .map_err(io::Error::other)?;
        let Some(revisions) = read_cluster_revisions(&mut transaction)? else {
            transaction.commit().map_err(io::Error::other)?;
            return Ok(None);
        };
        let Some(workspace_head) = read_workspace_head(&mut transaction)? else {
            transaction.commit().map_err(io::Error::other)?;
            return Ok(None);
        };
        let markers = read_page_markers(&mut transaction)?;
        let current: HashMap<&str, &str> = markers
            .iter()
            .map(|(id, marker)| (id.as_str(), marker.as_str()))
            .collect();
        let known: HashMap<&str, &str> = known_page_markers
            .iter()
            .map(|entry| (entry.page_id.as_str(), entry.marker.as_str()))
            .collect();
        let mut changed_ids: Vec<String> = markers
            .iter()
            .filter(|(id, marker)| known.get(id.as_str()).is_none_or(|seen| *seen != marker))
            .map(|(id, _)| id.clone())
            .collect();
        let removed_pages: Vec<String> = known
            .keys()
            .filter(|id| !current.contains_key(**id))
            .map(|id| (*id).to_string())
            .collect();
        let page_order: Vec<String> = markers.iter().map(|(id, _)| id.clone()).collect();
        let marker_by_page: HashMap<&str, &str> = current;
        let pages = read_pages_with_blocks(&mut transaction, &changed_ids)?;
        // Order changed pages deterministically by the authoritative page order.
        changed_ids.sort_by_key(|id| page_order.iter().position(|ordered| ordered == id));
        let mut pages_by_id: HashMap<String, crate::model::Page> = pages
            .into_iter()
            .map(|page| (page.id.clone(), page))
            .collect();
        let mut changed_pages = Vec::with_capacity(changed_ids.len());
        for id in &changed_ids {
            let Some(page) = pages_by_id.remove(id) else {
                transaction.commit().map_err(io::Error::other)?;
                return Ok(None);
            };
            let marker = marker_by_page.get(id.as_str()).copied().unwrap_or("");
            changed_pages.push(ClusterPageSnapshot {
                page,
                marker: marker.to_string(),
            });
        }
        let collaboration = if revisions.collaboration != previous.collaboration
            || revisions.collaboration_marker != previous.collaboration_marker
        {
            read_collab(&mut transaction)?
        } else {
            None
        };
        transaction.commit().map_err(io::Error::other)?;
        Ok(Some(ClusterProjectionDelta {
            workspace_head,
            page_order,
            changed_pages,
            removed_pages,
            collaboration,
            revisions,
        }))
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

fn write_snapshot_scope(
    transaction: &mut postgres::Transaction<'_>,
    workspace: &Workspace,
    collab: &CollabState,
    page_id: Option<&str>,
    block_id: Option<&str>,
) -> io::Result<()> {
    write_meta(transaction, &WorkspaceMeta::from_workspace(workspace))?;
    match (page_id, block_id) {
        (None, _) => {
            write_all_pages(transaction, workspace)?;
            write_collab(transaction, collab)?;
        }
        (Some(page_id), None) => {
            match workspace.pages.iter().position(|page| page.id == page_id) {
                Some(position) => {
                    write_page(transaction, &workspace.pages[position], position)?;
                    transaction
                        .execute(
                            "DELETE FROM workspace_blocks WHERE page_id = $1",
                            &[&page_id],
                        )
                        .map_err(io::Error::other)?;
                    write_blocks_recursive(
                        transaction,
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
            refresh_positions(transaction, workspace)?;
            write_collab(transaction, collab)?;
        }
        (Some(page_id), Some(block_id)) => {
            let Some(position) = workspace.pages.iter().position(|page| page.id == page_id) else {
                return Ok(());
            };
            write_page(transaction, &workspace.pages[position], position)?;
            match find_block_slot(&workspace.pages[position].blocks, block_id, None) {
                Some((parent_id, block_position, block)) => {
                    write_block_row(
                        transaction,
                        page_id,
                        parent_id.as_deref(),
                        block_position,
                        block,
                    )?;
                }
                None => delete_block_subtree(transaction, page_id, block_id)?,
            }
            write_collab(transaction, collab)?;
        }
    }
    Ok(())
}

fn write_mutation_outcome(
    client: &mut impl postgres::GenericClient,
    workspace_id: &str,
    outcome: &ClusterMutationOutcome,
) -> io::Result<()> {
    let json = serde_json::to_string(outcome).map_err(io::Error::other)?;
    client
        .execute(
            "INSERT INTO cluster_mutations
             (workspace_id, member_id, mutation_id, outcome_json)
             VALUES ($1, $2, $3, $4)
             ON CONFLICT (workspace_id, member_id, mutation_id)
             DO UPDATE SET outcome_json = EXCLUDED.outcome_json",
            &[
                &workspace_id,
                &outcome.identity.member_id,
                &outcome.identity.id,
                &json,
            ],
        )
        .map_err(io::Error::other)?;
    Ok(())
}

impl SnapshotStore for PostgresStore {
    fn persist_snapshots(&self, workspace: &Workspace, collab: &CollabState) -> io::Result<()> {
        self.persist_with_outcome(workspace, collab, None, None, None)
    }

    fn persist_page(
        &self,
        workspace: &Workspace,
        collab: &CollabState,
        page_id: &str,
    ) -> io::Result<()> {
        self.persist_with_outcome(workspace, collab, Some(page_id), None, None)
    }

    fn persist_block(
        &self,
        workspace: &Workspace,
        collab: &CollabState,
        page_id: &str,
        block_id: &str,
    ) -> io::Result<()> {
        self.persist_with_outcome(workspace, collab, Some(page_id), Some(block_id), None)
    }

    fn persist_with_outcome(
        &self,
        workspace: &Workspace,
        collab: &CollabState,
        page_id: Option<&str>,
        block_id: Option<&str>,
        outcome: Option<&ClusterMutationOutcome>,
    ) -> io::Result<()> {
        let mut client = self.pool.checkout()?;
        let mut transaction = client.transaction().map_err(io::Error::other)?;
        write_snapshot_scope(&mut transaction, workspace, collab, page_id, block_id)?;
        if let Some(outcome) = outcome {
            write_mutation_outcome(&mut transaction, &workspace.settings.id, outcome)?;
        }
        transaction.commit().map_err(io::Error::other)
    }

    fn load_mutation_outcome(
        &self,
        workspace_id: &str,
        member_id: &str,
        mutation_id: &str,
    ) -> io::Result<Option<ClusterMutationOutcome>> {
        let mut client = self.pool.checkout()?;
        client
            .query_opt(
                "SELECT outcome_json FROM cluster_mutations
                 WHERE workspace_id = $1 AND member_id = $2 AND mutation_id = $3",
                &[&workspace_id, &member_id, &mutation_id],
            )
            .map_err(io::Error::other)?
            .map(|row| serde_json::from_str(row.get(0)).map_err(io::Error::other))
            .transpose()
    }

    fn store_mutation_outcome(
        &self,
        workspace_id: &str,
        outcome: &ClusterMutationOutcome,
    ) -> io::Result<()> {
        let mut client = self.pool.checkout()?;
        write_mutation_outcome(&mut *client, workspace_id, outcome)
    }

    fn load_idempotent_response(
        &self,
        workspace_id: &str,
        member_id: &str,
        mutation_id: &str,
    ) -> io::Result<Option<StoredIdempotentResponse>> {
        let key = format!("idempotent:{mutation_id}");
        let mut client = self.pool.checkout()?;
        let json: Option<String> = client
            .query_opt(
                "SELECT outcome_json FROM cluster_mutations
                 WHERE workspace_id = $1 AND member_id = $2 AND mutation_id = $3",
                &[&workspace_id, &member_id, &key],
            )
            .map_err(io::Error::other)?
            .map(|row| row.get(0));
        json.map(|json| serde_json::from_str(&json).map_err(io::Error::other))
            .transpose()
    }

    fn store_idempotent_response(
        &self,
        workspace_id: &str,
        member_id: &str,
        mutation_id: &str,
        response: &StoredIdempotentResponse,
    ) -> io::Result<()> {
        let key = format!("idempotent:{mutation_id}");
        let json = serde_json::to_string(response).map_err(io::Error::other)?;
        let mut client = self.pool.checkout()?;
        client
            .execute(
                "INSERT INTO cluster_mutations
                 (workspace_id, member_id, mutation_id, outcome_json)
                 VALUES ($1, $2, $3, $4)
                 ON CONFLICT (workspace_id, member_id, mutation_id) DO NOTHING",
                &[&workspace_id, &member_id, &key, &json],
            )
            .map_err(io::Error::other)?;
        Ok(())
    }

    fn delete_idempotent_response(
        &self,
        workspace_id: &str,
        member_id: &str,
        mutation_id: &str,
    ) -> io::Result<()> {
        let key = format!("idempotent:{mutation_id}");
        let mut client = self.pool.checkout()?;
        client
            .execute(
                "DELETE FROM cluster_mutations
                 WHERE workspace_id = $1 AND member_id = $2 AND mutation_id = $3",
                &[&workspace_id, &member_id, &key],
            )
            .map_err(io::Error::other)?;
        Ok(())
    }

    fn prune_idempotent_responses(
        &self,
        workspace_id: &str,
        older_than_unix: u64,
    ) -> io::Result<usize> {
        let cutoff = i64::try_from(older_than_unix).unwrap_or(i64::MAX);
        let mut client = self.pool.checkout()?;
        let mut transaction = client.transaction().map_err(io::Error::other)?;
        transaction
            .execute(
                "UPDATE cluster_mutations AS candidate
             SET outcome_json = jsonb_set(outcome_json::jsonb, '{created_at}', to_jsonb(COALESCE(
                 (SELECT NULLIF((peer.outcome_json::jsonb ->> 'created_at')::bigint, 0)
                  FROM cluster_mutations AS peer
                  WHERE peer.workspace_id = candidate.workspace_id
                    AND peer.member_id = candidate.member_id
                    AND peer.mutation_id = CASE
                        WHEN candidate.mutation_id LIKE 'idempotent:%'
                        THEN substr(candidate.mutation_id, 12)
                        ELSE 'idempotent:' || candidate.mutation_id
                    END),
                 floor(extract(epoch FROM clock_timestamp()))::bigint)))::text
             WHERE workspace_id = $1
               AND mutation_id NOT LIKE 'crdt-%'
               AND COALESCE((outcome_json::jsonb ->> 'created_at')::bigint, 0) = 0",
                &[&workspace_id],
            )
            .map_err(io::Error::other)?;
        let count = transaction
            .execute(
                "DELETE FROM cluster_mutations
             WHERE workspace_id = $1
               AND mutation_id NOT LIKE 'crdt-%'
               AND (outcome_json::jsonb ->> 'created_at')::bigint <= $2
               AND (mutation_id LIKE 'idempotent:%' OR NOT EXISTS (
                   SELECT 1 FROM cluster_publications WHERE workspace_id = $1
               ))",
                &[&workspace_id, &cutoff],
            )
            .map_err(io::Error::other)?;
        transaction.commit().map_err(io::Error::other)?;
        Ok(count as usize)
    }
}
