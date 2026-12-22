//! Transaction-level cluster write fencing and expected-revision validation.

use crate::cluster::ClusterWriteContext;
use postgres::Transaction;
use std::io;

pub(super) fn validate_cluster_write_start(
    transaction: &mut Transaction<'_>,
    context: &ClusterWriteContext,
    workspace_id: &str,
) -> io::Result<()> {
    if context.workspace_id != workspace_id {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "cluster write context does not match the workspace",
        ));
    }
    let row = transaction
        .query_opt(
            "SELECT owner, token, expires_at_ms
             FROM cluster_workspace_leases WHERE workspace_id = $1",
            &[&workspace_id],
        )
        .map_err(io::Error::other)?
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::PermissionDenied,
                "cluster write requires an active workspace lease",
            )
        })?;
    let owner: String = row.get(0);
    let token: String = row.get(1);
    let expires_at_ms = u64::try_from(row.get::<_, i64>(2)).unwrap_or(0);
    let now = crate::cluster::postgres::db_now_ms(transaction)?;
    if owner != context.node_id || token != context.lease_token || expires_at_ms <= now {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "cluster write lease is expired or owned by another fencing token",
        ));
    }
    // Lock both authoritative revision rows in a fixed order before checking
    // expected revisions. Concurrent writers sharing one lease then serialize
    // here, and the second observes the first commit and is rejected instead
    // of both accepting conflicting documents (spec 487 / R14-03).
    let workspace_revision: u64 = transaction
        .query_opt(
            "SELECT (json::jsonb->>'version')::bigint
             FROM workspace_meta WHERE id = 1 FOR UPDATE",
            &[],
        )
        .map_err(io::Error::other)?
        .map(|row| u64::try_from(row.get::<_, Option<i64>>(0).unwrap_or(0)).unwrap_or(0))
        .unwrap_or(0);
    let collaboration_revision: u64 = transaction
        .query_opt(
            "SELECT (json::jsonb->>'version')::bigint
             FROM collab WHERE id = 1 FOR UPDATE",
            &[],
        )
        .map_err(io::Error::other)?
        .map(|row| u64::try_from(row.get::<_, Option<i64>>(0).unwrap_or(0)).unwrap_or(0))
        .unwrap_or(0);
    if workspace_revision != context.expected_workspace_revision
        || collaboration_revision != context.expected_collaboration_revision
    {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            format!(
                "stale cluster write context: expected revisions {}/{}, durable revisions are {}/{}",
                context.expected_workspace_revision,
                context.expected_collaboration_revision,
                workspace_revision,
                collaboration_revision
            ),
        ));
    }
    Ok(())
}

pub(super) fn validate_cluster_write_commit(
    transaction: &mut Transaction<'_>,
    context: &ClusterWriteContext,
    workspace_id: &str,
) -> io::Result<()> {
    let row = transaction
        .query_opt(
            "SELECT owner, token, expires_at_ms
             FROM cluster_workspace_leases WHERE workspace_id = $1 FOR UPDATE",
            &[&workspace_id],
        )
        .map_err(io::Error::other)?
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::PermissionDenied,
                "cluster write lease disappeared before commit",
            )
        })?;
    let owner: String = row.get(0);
    let token: String = row.get(1);
    let expires_at_ms = u64::try_from(row.get::<_, i64>(2)).unwrap_or(0);
    let now = crate::cluster::postgres::db_now_ms(transaction)?;
    if owner != context.node_id || token != context.lease_token || expires_at_ms <= now {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "cluster write lease expired or was fenced before commit",
        ));
    }
    Ok(())
}
