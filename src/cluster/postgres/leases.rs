//! Workspace revision leases and owner-token fencing.

use super::PostgresSharedAdapters;
use super::database_time::{
    apply_transaction_deadline, db_now_ms, db_now_ms_bounded, deadline_error, from_i64,
    map_deadline_error, to_i64,
};
use super::ownership::{
    CleanupOutcome, DeferredWorkspaceCleanup, OWNERSHIP_CLEANUP_POOL_TIMEOUT_MS,
    cleanup_workspace_token, enqueue_deferred_workspace_cleanup, log_cleanup_failure,
    validate_returned_ownership,
};
use crate::cluster::revision::{RevisionCoordinator, WorkspaceLease};
use postgres::Client;
use std::io;
use std::sync::Arc;
use std::time::{Duration, Instant};

const OPERATION: &str = "workspace revision lease";

fn map_acquire_db_error(error: postgres::Error) -> io::Error {
    map_deadline_error(error, OPERATION)
}

/// Apply the caller's remaining monotonic acquisition budget to every lock
/// wait and statement inside this transaction. PostgreSQL interprets bare
/// integer `SET` values as milliseconds.
fn apply_acquire_deadline(
    transaction: &mut postgres::Transaction<'_>,
    deadline: Instant,
) -> io::Result<()> {
    apply_transaction_deadline(transaction, deadline, OPERATION)
}

impl PostgresSharedAdapters {
    fn cleanup_workspace_ownership(
        &self,
        client: &mut Client,
        workspace_id: &str,
        node_id: &str,
        token: &str,
    ) -> CleanupOutcome {
        let outcome = cleanup_workspace_token(client, workspace_id, node_id, token);
        self.record_cleanup_outcome(outcome);
        if outcome.is_failure() {
            self.enqueue_deferred_workspace_cleanup(client, workspace_id, node_id, token);
        }
        log_cleanup_failure(outcome, workspace_id);
        outcome
    }

    fn commit_with_token(
        &self,
        workspace_id: &str,
        node_id: &str,
        lease_token: Option<&str>,
        revision: u64,
    ) -> io::Result<u64> {
        let mut client = self.pool.checkout()?;
        let mut transaction = client.transaction().map_err(io::Error::other)?;
        Self::advisory_lock(&mut transaction, workspace_id)?;
        let row = transaction
            .query_opt(
                "SELECT owner, token, expires_at_ms, revision
                 FROM cluster_workspace_leases WHERE workspace_id = $1 FOR UPDATE",
                &[&workspace_id],
            )
            .map_err(io::Error::other)?
            .ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    "workspace revision commit requires the active node lease",
                )
            })?;
        let owner: String = row.get(0);
        let token: String = row.get(1);
        let expires_at_ms = from_i64(row.get::<_, i64>(2));
        let current = from_i64(row.get::<_, i64>(3));
        let now = db_now_ms(&mut transaction)?;
        if owner != node_id
            || !validate_returned_ownership(expires_at_ms, now)
            || lease_token.is_some_and(|expected| expected != token)
        {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "workspace revision commit requires the active lease token",
            ));
        }
        if revision < current {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("stale workspace revision {revision}; authoritative revision is {current}"),
            ));
        }
        let expires = to_i64(now.saturating_add(self.lease_ttl_ms));
        transaction
            .execute(
                "UPDATE cluster_workspace_leases
                 SET revision = $2, expires_at_ms = $3 WHERE workspace_id = $1",
                &[&workspace_id, &to_i64(revision), &expires],
            )
            .map_err(io::Error::other)?;
        transaction.commit().map_err(io::Error::other)?;
        Ok(revision)
    }
}

impl RevisionCoordinator for PostgresSharedAdapters {
    fn acquire(
        &self,
        workspace_id: &str,
        node_id: &str,
        timeout: Duration,
    ) -> io::Result<WorkspaceLease> {
        if node_id.trim().is_empty() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "node id must not be empty",
            ));
        }
        let deadline = Instant::now() + timeout;
        loop {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "workspace revision lease timed out",
                ));
            }
            let token = uuid::Uuid::new_v4().to_string();
            let mut client = self.pool.checkout_before(deadline)?;
            let mut transaction = client.transaction().map_err(map_acquire_db_error)?;
            apply_acquire_deadline(&mut transaction, deadline)?;
            if !Self::try_advisory_lock(&mut transaction, workspace_id)? {
                drop(transaction);
                drop(client);
                let remaining = deadline.saturating_duration_since(Instant::now());
                if remaining.is_zero() {
                    return Err(io::Error::new(
                        io::ErrorKind::TimedOut,
                        "workspace revision lease timed out",
                    ));
                }
                std::thread::sleep(remaining.min(Duration::from_millis(10)));
                continue;
            }
            // Reset the statement/lock timeout immediately before the blocking
            // row lock so the full row wait cannot exceed the caller budget
            // (spec 490).
            apply_acquire_deadline(&mut transaction, deadline)?;
            let ttl = self.lease_ttl_ms;
            let existing = transaction
                .query_opt(
                    "SELECT owner, expires_at_ms, revision
                     FROM cluster_workspace_leases WHERE workspace_id = $1 FOR UPDATE",
                    &[&workspace_id],
                )
                .map_err(map_acquire_db_error)?;
            // Evaluate the authoritative time after acquiring the lease-row
            // lock: a row-lock wait may outlive a previously read timestamp
            // and must not return an already-expired lease (spec 488).
            let now = db_now_ms(&mut transaction)?;
            let (revision, expires_at_ms) = match existing {
                None => {
                    // Calculate expiry inside the ownership write so a lock
                    // wait on INSERT cannot return ownership based on a stale
                    // pre-wait timestamp (spec 505 / R15-01).
                    let inserted = transaction
                        .query_one(
                            "INSERT INTO cluster_workspace_leases
                             (workspace_id, owner, token, expires_at_ms, revision)
                             VALUES ($1, $2, $3,
                                (extract(epoch FROM clock_timestamp()) * 1000)::bigint + $4, 0)
                             RETURNING expires_at_ms",
                            &[&workspace_id, &node_id, &token, &to_i64(ttl)],
                        )
                        .map_err(map_acquire_db_error)?;
                    (0, from_i64(inserted.get(0)))
                }
                Some(row) => {
                    let owner: String = row.get(0);
                    let expires_at_ms = from_i64(row.get::<_, i64>(1));
                    let revision = from_i64(row.get::<_, i64>(2));
                    let existing_window = super::ownership::LeaseWindow::from_expiry(expires_at_ms);
                    if owner == node_id && existing_window.is_active_at(now) {
                        return Err(io::Error::new(
                            io::ErrorKind::WouldBlock,
                            "node already holds this workspace lease",
                        ));
                    }
                    if owner.is_empty() || !existing_window.is_active_at(now) {
                        // A blocked UPDATE must also compute its lifetime at
                        // execution time, not from the pre-write timestamp.
                        let updated = transaction
                            .query_one(
                                "UPDATE cluster_workspace_leases
                                 SET owner = $2, token = $3,
                                     expires_at_ms =
                                        (extract(epoch FROM clock_timestamp()) * 1000)::bigint + $4
                                 WHERE workspace_id = $1
                                 RETURNING expires_at_ms",
                                &[&workspace_id, &node_id, &token, &to_i64(ttl)],
                            )
                            .map_err(map_acquire_db_error)?;
                        (revision, from_i64(updated.get(0)))
                    } else {
                        drop(transaction);
                        drop(client);
                        let remaining = deadline.saturating_duration_since(Instant::now());
                        if remaining.is_zero() {
                            return Err(io::Error::new(
                                io::ErrorKind::TimedOut,
                                "workspace revision lease timed out",
                            ));
                        }
                        std::thread::sleep(remaining.min(Duration::from_millis(25)));
                        continue;
                    }
                }
            };
            if Instant::now() >= deadline {
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "workspace revision lease timed out",
                ));
            }
            apply_acquire_deadline(&mut transaction, deadline)?;
            if let Err(error) = transaction.commit() {
                let error = map_acquire_db_error(error);
                if error.kind() == io::ErrorKind::TimedOut {
                    self.cleanup_workspace_ownership(&mut client, workspace_id, node_id, &token);
                }
                return Err(error);
            }
            if Instant::now() >= deadline {
                self.cleanup_workspace_ownership(&mut client, workspace_id, node_id, &token);
                return Err(deadline_error(OPERATION));
            }
            // A commit/connection wait can still consume the lease lifetime.
            // Never return ownership PostgreSQL would already consider expired,
            // and keep the post-commit clock read inside the same budget
            // (spec 531).
            let delay = self.take_post_commit_validation_delay();
            let after_commit_ms = match db_now_ms_bounded(&mut client, deadline, OPERATION, delay) {
                Ok(now) => now,
                Err(error) => {
                    self.cleanup_workspace_ownership(&mut client, workspace_id, node_id, &token);
                    return Err(error);
                }
            };
            if Instant::now() >= deadline {
                self.cleanup_workspace_ownership(&mut client, workspace_id, node_id, &token);
                return Err(deadline_error(OPERATION));
            }
            if !validate_returned_ownership(expires_at_ms, after_commit_ms) {
                self.cleanup_workspace_ownership(&mut client, workspace_id, node_id, &token);
                if Instant::now() >= deadline {
                    return Err(deadline_error(OPERATION));
                }
                continue;
            }
            let pool = Arc::clone(&self.pool);
            let cleanup_metrics = Arc::clone(&self.cleanup_metrics);
            let deferred_cleanups = Arc::clone(&self.deferred_workspace_cleanups);
            let workspace = workspace_id.to_string();
            let owner = node_id.to_string();
            let release_token = token.clone();
            return Ok(WorkspaceLease::new(
                workspace_id.to_string(),
                node_id.to_string(),
                token,
                revision,
                move || {
                    let deadline =
                        Instant::now() + Duration::from_millis(OWNERSHIP_CLEANUP_POOL_TIMEOUT_MS);
                    let outcome = match pool.checkout_before(deadline) {
                        Ok(mut client) => {
                            let outcome = cleanup_workspace_token(
                                &mut client,
                                &workspace,
                                &owner,
                                &release_token,
                            );
                            cleanup_metrics.record(outcome);
                            log_cleanup_failure(outcome, &workspace);
                            outcome
                        }
                        Err(error) => {
                            let outcome = CleanupOutcome::Deferred;
                            cleanup_metrics.record(outcome);
                            log_cleanup_failure(outcome, &workspace);
                            tracing::warn!(
                                %error,
                                workspace = %workspace,
                                "workspace lease release could not acquire a connection within the cleanup budget"
                            );
                            outcome
                        }
                    };
                    if outcome.is_failure() {
                        enqueue_deferred_workspace_cleanup(
                            &deferred_cleanups,
                            DeferredWorkspaceCleanup {
                                workspace_id: workspace,
                                node_id: owner,
                                token: release_token,
                            },
                        );
                    }
                },
            ));
        }
    }

    fn revision(&self, workspace_id: &str) -> io::Result<u64> {
        let mut client = self.pool.checkout()?;
        let row = client
            .query_opt(
                "SELECT revision FROM cluster_workspace_leases WHERE workspace_id = $1",
                &[&workspace_id],
            )
            .map_err(io::Error::other)?;
        Ok(row.map(|row| from_i64(row.get(0))).unwrap_or(0))
    }

    fn commit(&self, workspace_id: &str, node_id: &str, revision: u64) -> io::Result<u64> {
        self.commit_with_token(workspace_id, node_id, None, revision)
    }

    fn commit_lease(&self, lease: &WorkspaceLease, revision: u64) -> io::Result<u64> {
        self.commit_with_token(
            lease.workspace_id(),
            lease.node_id(),
            Some(lease.token()),
            revision,
        )
    }
}
