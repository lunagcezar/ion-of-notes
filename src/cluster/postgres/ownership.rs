//! Shared ownership-window validity helpers for PostgreSQL leases.
//!
//! Workspace leases and worker leases keep different identities and renewal
//! contracts, but both must report usable ownership only while the
//! authoritative database clock is inside the returned expiry window.

/// A lease validity window expressed in PostgreSQL milliseconds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct LeaseWindow {
    pub(super) expires_at_ms: u64,
}

impl LeaseWindow {
    pub(super) fn from_expiry(expires_at_ms: u64) -> Self {
        Self { expires_at_ms }
    }

    /// Whether ownership is usable at `now_ms` (strictly before expiry).
    pub(super) fn is_active_at(&self, now_ms: u64) -> bool {
        self.expires_at_ms > now_ms
    }

    /// Remaining lifetime in milliseconds, clamped to zero.
    pub(super) fn remaining_ms(&self, now_ms: u64) -> u64 {
        self.expires_at_ms.saturating_sub(now_ms)
    }
}

/// Validate that a returned ownership expiration is still in the future at
/// the authoritative post-commit timestamp.
pub(super) fn validate_returned_ownership(expires_at_ms: u64, now_ms: u64) -> bool {
    LeaseWindow::from_expiry(expires_at_ms).remaining_ms(now_ms) > 0
}

use super::database_time::{map_deadline_error, to_i64};
use crate::lock::LockExt;
use postgres::{Client, Transaction};
use std::collections::VecDeque;
use std::io;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

/// Ownership cleanup uses a separate, bounded compensation budget:
/// connection checkout may wait at most 50 ms, the row lock at most 10 ms and
/// the compensation statement at most 25 ms (spec 542). Cleanup failure is
/// reported through [`CleanupOutcome`] and [`OwnershipCleanupMetrics`]; it
/// never changes a primary operation error (spec 530/531/542).
pub const OWNERSHIP_CLEANUP_POOL_TIMEOUT_MS: u64 = 50;
pub const OWNERSHIP_CLEANUP_LOCK_TIMEOUT_MS: u64 = 10;
pub const OWNERSHIP_CLEANUP_STATEMENT_TIMEOUT_MS: u64 = 25;

/// Classified result of a bounded ownership compensation attempt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CleanupOutcome {
    /// The exact ownership row was cleared.
    Cleared,
    /// The row no longer belongs to the operation being compensated.
    AlreadySuperseded,
    /// The row already expired/released before compensation.
    AlreadyExpired,
    /// Row contention or the cleanup budget prevented an immediate attempt.
    Deferred,
    /// A non-deadline database error left the outcome uncertain.
    Uncertain,
}

impl CleanupOutcome {
    pub fn is_failure(self) -> bool {
        matches!(self, Self::Deferred | Self::Uncertain)
    }
}

/// Observable ownership cleanup counters exposed by the shared adapters.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct OwnershipCleanupMetrics {
    pub cleared: u64,
    pub already_superseded: u64,
    pub already_expired: u64,
    pub failed: u64,
    pub deferred: u64,
    pub uncertain: u64,
    pub deferred_recovered: u64,
    pub deferred_pending: u64,
}

#[derive(Default)]
pub(super) struct CleanupMetricCounters {
    cleared: AtomicU64,
    already_superseded: AtomicU64,
    already_expired: AtomicU64,
    failed: AtomicU64,
    deferred: AtomicU64,
    uncertain: AtomicU64,
    deferred_recovered: AtomicU64,
}

impl CleanupMetricCounters {
    pub(super) fn record(&self, outcome: CleanupOutcome) {
        let counter = match outcome {
            CleanupOutcome::Cleared => &self.cleared,
            CleanupOutcome::AlreadySuperseded => &self.already_superseded,
            CleanupOutcome::AlreadyExpired => &self.already_expired,
            CleanupOutcome::Deferred => &self.deferred,
            CleanupOutcome::Uncertain => &self.uncertain,
        };
        counter.fetch_add(1, Ordering::Relaxed);
        if outcome.is_failure() {
            self.failed.fetch_add(1, Ordering::Relaxed);
        }
    }

    pub(super) fn record_deferred_recovered(&self) {
        self.deferred_recovered.fetch_add(1, Ordering::Relaxed);
    }

    pub(super) fn snapshot(&self) -> OwnershipCleanupMetrics {
        OwnershipCleanupMetrics {
            cleared: self.cleared.load(Ordering::Relaxed),
            already_superseded: self.already_superseded.load(Ordering::Relaxed),
            already_expired: self.already_expired.load(Ordering::Relaxed),
            failed: self.failed.load(Ordering::Relaxed),
            deferred: self.deferred.load(Ordering::Relaxed),
            uncertain: self.uncertain.load(Ordering::Relaxed),
            deferred_recovered: self.deferred_recovered.load(Ordering::Relaxed),
            deferred_pending: 0,
        }
    }
}

/// Token-specific workspace ownership that could not be cleared inside the
/// bounded immediate cleanup budget (spec 543). Retained work is bounded and
/// recovered opportunistically, with lease TTL as the final safeguard.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct DeferredWorkspaceCleanup {
    pub workspace_id: String,
    pub node_id: String,
    pub token: String,
}

pub(super) const MAX_DEFERRED_WORKSPACE_CLEANUPS: usize = 64;

pub(super) fn enqueue_deferred_workspace_cleanup(
    queue: &Mutex<VecDeque<DeferredWorkspaceCleanup>>,
    entry: DeferredWorkspaceCleanup,
) {
    let mut pending = queue.lock_or_log();
    if pending.iter().any(|existing| {
        existing.workspace_id == entry.workspace_id && existing.token == entry.token
    }) {
        return;
    }
    if pending.len() >= MAX_DEFERRED_WORKSPACE_CLEANUPS {
        tracing::warn!(
            workspace = %entry.workspace_id,
            max = MAX_DEFERRED_WORKSPACE_CLEANUPS,
            "deferred ownership cleanup queue full; relying on lease TTL for the oldest entry"
        );
        return;
    }
    pending.push_back(entry);
}

/// Execute one ownership compensation in a transaction with explicit lock and
/// statement limits. The closure returns the number of matched ownership rows.
pub(super) fn bounded_cleanup(
    client: &mut Client,
    operation: &str,
    cleanup: impl FnOnce(&mut Transaction<'_>) -> io::Result<u64>,
) -> CleanupOutcome {
    let Ok(mut transaction) = client.transaction() else {
        return CleanupOutcome::Uncertain;
    };
    let limits = format!(
        "SET LOCAL lock_timeout = {OWNERSHIP_CLEANUP_LOCK_TIMEOUT_MS}; \
         SET LOCAL statement_timeout = {OWNERSHIP_CLEANUP_STATEMENT_TIMEOUT_MS};"
    );
    if transaction.batch_execute(&limits).is_err() {
        let _ = transaction.rollback();
        return CleanupOutcome::Uncertain;
    }
    let rows = match cleanup(&mut transaction) {
        Ok(rows) => rows,
        Err(error) if error.kind() == io::ErrorKind::TimedOut => {
            let _ = transaction.rollback();
            return CleanupOutcome::Deferred;
        }
        Err(error) => {
            tracing::warn!(%error, operation, "ownership cleanup failed");
            let _ = transaction.rollback();
            return CleanupOutcome::Uncertain;
        }
    };
    match transaction.commit() {
        Ok(()) if rows > 0 => CleanupOutcome::Cleared,
        Ok(()) => CleanupOutcome::AlreadySuperseded,
        Err(error) => {
            let mapped = map_deadline_error(error, operation);
            if mapped.kind() == io::ErrorKind::TimedOut {
                CleanupOutcome::Deferred
            } else {
                tracing::warn!(%mapped, operation, "ownership cleanup commit failed");
                CleanupOutcome::Uncertain
            }
        }
    }
}

/// Bounded cleanup helper used when clearing an exact workspace lease token.
pub(super) fn cleanup_workspace_token(
    client: &mut Client,
    workspace_id: &str,
    node_id: &str,
    token: &str,
) -> CleanupOutcome {
    const OPERATION: &str = "workspace ownership cleanup";
    bounded_cleanup(client, OPERATION, |transaction| {
        transaction
            .execute(
                "UPDATE cluster_workspace_leases
                 SET owner = '', token = '', expires_at_ms = 0
                 WHERE workspace_id = $1 AND owner = $2 AND token = $3",
                &[&workspace_id, &node_id, &token],
            )
            .map_err(|error| map_deadline_error(error, OPERATION))
    })
}

/// Bounded cleanup helper used when clearing an exact worker lease operation.
pub(super) fn cleanup_worker_lease(
    client: &mut Client,
    lease: &crate::cluster::JobLease,
) -> CleanupOutcome {
    const OPERATION: &str = "worker ownership cleanup";
    bounded_cleanup(client, OPERATION, |transaction| {
        transaction
            .execute(
                "UPDATE cluster_worker_leases
                 SET owner = '', expires_at_ms = 0
                 WHERE job_id = $1 AND owner = $2 AND generation = $3
                   AND renewal_revision = $4",
                &[
                    &lease.job_id,
                    &lease.owner,
                    &to_i64(lease.generation),
                    &to_i64(lease.renewal_revision),
                ],
            )
            .map_err(|error| map_deadline_error(error, OPERATION))
    })
}

pub(super) fn log_cleanup_failure(outcome: CleanupOutcome, subject: &str) {
    if outcome.is_failure() {
        tracing::warn!(
            outcome = ?outcome,
            subject,
            "ownership cleanup did not complete immediately; ownership may remain until expiry"
        );
    }
}

pub(super) fn persist_deferred_workspace_cleanup(
    client: &mut Client,
    entry: &DeferredWorkspaceCleanup,
) -> io::Result<()> {
    let mut transaction = client.transaction().map_err(io::Error::other)?;
    transaction
        .execute(
            "INSERT INTO cluster_deferred_ownership_cleanups
                (workspace_id, node_id, token, recorded_at_ms)
             VALUES ($1, $2, $3,
                (extract(epoch FROM clock_timestamp()) * 1000)::bigint)
             ON CONFLICT (workspace_id, token) DO NOTHING",
            &[&entry.workspace_id, &entry.node_id, &entry.token],
        )
        .map_err(io::Error::other)?;
    transaction
        .execute(
            "DELETE FROM cluster_deferred_ownership_cleanups
             WHERE ctid IN (
                 SELECT ctid FROM cluster_deferred_ownership_cleanups
                 ORDER BY recorded_at_ms DESC, workspace_id, token
                 OFFSET $1
             )",
            &[&(MAX_DEFERRED_WORKSPACE_CLEANUPS as i64)],
        )
        .map_err(io::Error::other)?;
    transaction.commit().map_err(io::Error::other)
}

pub(super) fn load_deferred_workspace_cleanups(
    client: &mut Client,
    limit: usize,
) -> io::Result<Vec<DeferredWorkspaceCleanup>> {
    let rows = client
        .query(
            "SELECT workspace_id, node_id, token
             FROM cluster_deferred_ownership_cleanups
             ORDER BY recorded_at_ms, workspace_id, token
             LIMIT $1",
            &[&(limit.min(i64::MAX as usize) as i64)],
        )
        .map_err(io::Error::other)?;
    Ok(rows
        .into_iter()
        .map(|row| DeferredWorkspaceCleanup {
            workspace_id: row.get(0),
            node_id: row.get(1),
            token: row.get(2),
        })
        .collect())
}

pub(super) fn delete_deferred_workspace_cleanup(
    client: &mut Client,
    entry: &DeferredWorkspaceCleanup,
) -> io::Result<()> {
    client
        .execute(
            "DELETE FROM cluster_deferred_ownership_cleanups
             WHERE workspace_id = $1 AND node_id = $2 AND token = $3",
            &[&entry.workspace_id, &entry.node_id, &entry.token],
        )
        .map_err(io::Error::other)?;
    Ok(())
}

pub(super) fn drain_deferred_workspace_cleanups(
    client: &mut Client,
    queue: &Mutex<VecDeque<DeferredWorkspaceCleanup>>,
    metrics: &CleanupMetricCounters,
    limit: usize,
) -> usize {
    let mut recovered = 0usize;
    for _ in 0..limit {
        let entry = { queue.lock_or_log().front().cloned() };
        let Some(entry) = entry else {
            break;
        };
        let outcome =
            cleanup_workspace_token(client, &entry.workspace_id, &entry.node_id, &entry.token);
        metrics.record(outcome);
        if outcome.is_failure() {
            log_cleanup_failure(outcome, &entry.workspace_id);
            break;
        }
        if let Err(error) = delete_deferred_workspace_cleanup(client, &entry) {
            tracing::warn!(
                %error,
                workspace = %entry.workspace_id,
                "deferred ownership cleanup succeeded but durable entry removal failed"
            );
        }
        {
            let mut pending = queue.lock_or_log();
            if pending.front() == Some(&entry) {
                pending.pop_front();
            }
        }
        metrics.record_deferred_recovered();
        recovered += 1;
    }
    recovered
}
