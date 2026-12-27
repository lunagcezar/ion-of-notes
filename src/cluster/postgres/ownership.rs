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
use postgres::{Client, Transaction};
use std::io;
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
}

#[derive(Default)]
pub(super) struct CleanupMetricCounters {
    cleared: AtomicU64,
    already_superseded: AtomicU64,
    already_expired: AtomicU64,
    failed: AtomicU64,
    deferred: AtomicU64,
    uncertain: AtomicU64,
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

    pub(super) fn snapshot(&self) -> OwnershipCleanupMetrics {
        OwnershipCleanupMetrics {
            cleared: self.cleared.load(Ordering::Relaxed),
            already_superseded: self.already_superseded.load(Ordering::Relaxed),
            already_expired: self.already_expired.load(Ordering::Relaxed),
            failed: self.failed.load(Ordering::Relaxed),
            deferred: self.deferred.load(Ordering::Relaxed),
            uncertain: self.uncertain.load(Ordering::Relaxed),
        }
    }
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
        return CleanupOutcome::Uncertain;
    }
    let rows = match cleanup(&mut transaction) {
        Ok(rows) => rows,
        Err(error) if error.kind() == io::ErrorKind::TimedOut => {
            return CleanupOutcome::Deferred;
        }
        Err(error) => {
            tracing::warn!(%error, operation, "ownership cleanup failed");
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
            .map(|rows| rows as u64)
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
            .map(|rows| rows as u64)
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
