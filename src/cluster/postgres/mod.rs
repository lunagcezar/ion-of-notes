//! PostgreSQL-backed shared coordination adapters for multi-node operation
//! (spec 472), organized by coordination port: leases, workers, events,
//! content and authoritative database time.

mod content;
mod database_time;
mod events;
mod leases;
mod ownership;
mod workers;

use ownership::{
    CleanupMetricCounters, DeferredWorkspaceCleanup, drain_deferred_workspace_cleanups,
    enqueue_deferred_workspace_cleanup,
};
pub use ownership::{
    CleanupOutcome, OWNERSHIP_CLEANUP_LOCK_TIMEOUT_MS, OWNERSHIP_CLEANUP_POOL_TIMEOUT_MS,
    OWNERSHIP_CLEANUP_STATEMENT_TIMEOUT_MS, OwnershipCleanupMetrics,
};

use super::events::{ClusterEventBus, ClusterSubscriptionEvent};
use crate::lock::LockExt;
use crate::store::PostgresStore;
use postgres::Client;
use std::collections::VecDeque;
use std::io;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::broadcast;

pub(crate) use database_time::db_now_ms;
use database_time::to_i64;

const DEFAULT_EVENT_CAPACITY: usize = 512;
const DEFAULT_LEASE_TTL_MS: u64 = 60_000;
const DEFAULT_PUBLICATION_RETENTION_MS: u64 = 7 * 24 * 60 * 60 * 1000;
const SUBSCRIBE_POLL: Duration = Duration::from_millis(50);
const PUBLICATION_PRUNE_BATCH: i64 = 1_000;
/// Default maintenance budget for one workspace sweep. Operators can pass an
/// explicit lower budget for bounded background/admin cleaning (spec 530).
pub const PUBLICATION_PRUNE_MAINTENANCE_BUDGET: u64 = 10_000;
/// Ordinary publication cleanup is deliberately bounded so a busy publish
/// path never deletes an unbounded identity backlog in one statement.
pub(super) const PUBLICATION_PRUNE_ON_PUBLISH_BATCH: i64 = 64;

/// Delete at most `limit` expired, non-pending publication identities from the
/// caller's transaction (spec 529/530).
pub(super) fn delete_expired_publication_identities(
    transaction: &mut postgres::Transaction<'_>,
    workspace_id: &str,
    cutoff_ms: i64,
    limit: i64,
) -> io::Result<u64> {
    let deleted = transaction
        .execute(
            "DELETE FROM cluster_event_publications p
             WHERE p.ctid IN (
                 SELECT p2.ctid FROM cluster_event_publications p2
                 WHERE p2.workspace_id = $1
                   AND p2.recorded_at_ms < $2
                   AND NOT EXISTS (
                       SELECT 1 FROM cluster_publications c
                       WHERE c.workspace_id = p2.workspace_id
                         AND c.publication_id = p2.publication_id
                   )
                 ORDER BY p2.recorded_at_ms, p2.publication_id
                 LIMIT $3
             )",
            &[&workspace_id, &cutoff_ms, &limit],
        )
        .map_err(io::Error::other)?;
    Ok(deleted)
}

fn configured_lease_ttl_ms() -> u64 {
    std::env::var("ION_OF_NOTES_CLUSTER_LEASE_TTL_MS")
        .ok()
        .and_then(|value| value.parse::<u64>().ok())
        .filter(|value| (1_000..=300_000).contains(value))
        .unwrap_or(DEFAULT_LEASE_TTL_MS)
}

fn configured_publication_retention_ms() -> u64 {
    std::env::var("ION_OF_NOTES_CLUSTER_PUBLICATION_RETENTION_MS")
        .ok()
        .and_then(|value| value.parse::<u64>().ok())
        .unwrap_or(DEFAULT_PUBLICATION_RETENTION_MS)
}

/// Shared PostgreSQL adapter implementing every multi-node coordination port.
#[derive(Clone)]
pub struct PostgresSharedAdapters {
    pool: Arc<crate::store::pool::Pool<Client>>,
    lease_ttl_ms: u64,
    event_capacity: usize,
    subscribe_poll: Duration,
    publication_retention_ms: u64,
    /// One-shot simulated post-commit validation response delay for deadline
    /// regressions and diagnostics (spec 531); zero in normal operation.
    post_commit_validation_delay_ms: Arc<AtomicU64>,
    cleanup_metrics: Arc<CleanupMetricCounters>,
    deferred_workspace_cleanups: Arc<Mutex<VecDeque<DeferredWorkspaceCleanup>>>,
}

impl PostgresSharedAdapters {
    /// Build shared adapters on the pool of an opened `PostgresStore`.
    pub fn from_store(store: &PostgresStore) -> Self {
        Self {
            pool: store.pool(),
            lease_ttl_ms: configured_lease_ttl_ms(),
            event_capacity: DEFAULT_EVENT_CAPACITY,
            subscribe_poll: SUBSCRIBE_POLL,
            publication_retention_ms: configured_publication_retention_ms(),
            post_commit_validation_delay_ms: Arc::new(AtomicU64::new(0)),
            cleanup_metrics: Arc::new(CleanupMetricCounters::default()),
            deferred_workspace_cleanups: Arc::new(Mutex::new(VecDeque::new())),
        }
    }

    /// Current cumulative ownership-cleanup outcomes for this adapter
    /// instance (spec 542/543).
    pub fn ownership_cleanup_metrics(&self) -> OwnershipCleanupMetrics {
        let mut snapshot = self.cleanup_metrics.snapshot();
        snapshot.deferred_pending = self.deferred_workspace_cleanups.lock_or_log().len() as u64;
        snapshot
    }

    pub(super) fn record_cleanup_outcome(&self, outcome: CleanupOutcome) {
        self.cleanup_metrics.record(outcome);
    }

    pub(super) fn enqueue_deferred_workspace_cleanup(
        &self,
        workspace_id: &str,
        node_id: &str,
        token: &str,
    ) {
        enqueue_deferred_workspace_cleanup(
            &self.deferred_workspace_cleanups,
            DeferredWorkspaceCleanup {
                workspace_id: workspace_id.to_string(),
                node_id: node_id.to_string(),
                token: token.to_string(),
            },
        );
    }

    pub(super) fn drain_deferred_workspace_cleanups(
        &self,
        client: &mut Client,
        limit: usize,
    ) -> usize {
        drain_deferred_workspace_cleanups(
            client,
            &self.deferred_workspace_cleanups,
            &self.cleanup_metrics,
            limit,
        )
    }

    /// Retry bounded, token-specific workspace cleanup entries that could not
    /// complete inside the immediate cleanup budget (spec 543). Returns the
    /// number of entries resolved. Retained work is bounded and lease TTL
    /// remains the final safeguard.
    pub fn retry_deferred_ownership_cleanups(&self) -> io::Result<u64> {
        if self.deferred_workspace_cleanups.lock_or_log().is_empty() {
            return Ok(0);
        }
        let deadline = Instant::now() + Duration::from_millis(OWNERSHIP_CLEANUP_POOL_TIMEOUT_MS);
        let mut client = self.pool.checkout_before(deadline)?;
        Ok(self.drain_deferred_workspace_cleanups(&mut client, 16) as u64)
    }

    /// Number of token-specific workspace cleanups waiting for deferred
    /// recovery.
    pub fn deferred_workspace_cleanup_count(&self) -> usize {
        self.deferred_workspace_cleanups.lock_or_log().len()
    }

    /// Diagnostic/test hook: delay the next post-commit ownership validation
    /// response so deadline and cleanup behavior can be exercised
    /// deterministically. The delay is consumed once.
    #[doc(hidden)]
    pub fn with_post_commit_validation_delay(mut self, delay: Duration) -> Self {
        self.post_commit_validation_delay_ms = Arc::new(AtomicU64::new(
            delay.as_millis().min(u64::MAX as u128) as u64,
        ));
        self
    }

    pub(super) fn take_post_commit_validation_delay(&self) -> Duration {
        let millis = self
            .post_commit_validation_delay_ms
            .swap(0, Ordering::SeqCst);
        Duration::from_millis(millis)
    }

    /// Override the workspace lease lifetime (tests and tuning).
    pub fn with_lease_ttl(mut self, ttl: Duration) -> Self {
        self.lease_ttl_ms = ttl.as_millis().clamp(1, u64::MAX as u128) as u64;
        self
    }

    /// Override the retained event log length (tests and tuning).
    pub fn with_event_capacity(mut self, capacity: usize) -> Self {
        self.event_capacity = capacity.max(1);
        self
    }

    /// Override how long durable publication identities remain retryable after
    /// acknowledgement (unless a matching pending publication still exists).
    pub fn with_publication_retention(mut self, retention: Duration) -> Self {
        self.publication_retention_ms = retention.as_millis().min(u64::MAX as u128) as u64;
        self
    }

    /// Override the event-subscription polling interval (tests and tuning).
    pub fn with_subscribe_poll(mut self, poll: Duration) -> Self {
        self.subscribe_poll = poll.max(Duration::from_millis(1));
        self
    }

    /// Open a subscription from an explicit cursor. Used to model a paused
    /// subscriber and to test retained-history reset semantics deterministically.
    pub fn subscribe_from(
        &self,
        workspace_id: &str,
        since: u64,
    ) -> io::Result<broadcast::Receiver<ClusterSubscriptionEvent>> {
        self.spawn_subscription(workspace_id, since)
    }

    /// Proactively prune expired publication identities for one workspace
    /// (maintenance/startup sweep; pending publication identities are kept).
    /// Each batch commits independently so lock/transaction duration stays
    /// bounded (spec 530).
    pub fn prune_expired_publications(&self, workspace_id: &str) -> io::Result<u64> {
        self.prune_expired_publications_with_budget(
            workspace_id,
            PUBLICATION_PRUNE_MAINTENANCE_BUDGET,
        )
    }

    /// Prune at most `max_rows` expired publication identities for one
    /// workspace. Batches are committed independently in transaction-sized
    /// units (at most `PUBLICATION_PRUNE_BATCH` rows each), and pending
    /// publication identities are always protected.
    pub fn prune_expired_publications_with_budget(
        &self,
        workspace_id: &str,
        max_rows: u64,
    ) -> io::Result<u64> {
        if max_rows == 0 {
            return Ok(0);
        }
        let mut client = self.pool.checkout()?;
        let mut total = 0u64;
        while total < max_rows {
            let remaining = max_rows - total;
            let batch_limit = remaining
                .min(PUBLICATION_PRUNE_BATCH as u64)
                .min(i64::MAX as u64) as i64;
            let mut transaction = client.transaction().map_err(io::Error::other)?;
            Self::advisory_lock(&mut transaction, workspace_id)?;
            let now_ms = db_now_ms(&mut transaction)?;
            let cutoff = now_ms.saturating_sub(self.publication_retention_ms);
            let deleted = delete_expired_publication_identities(
                &mut transaction,
                workspace_id,
                to_i64(cutoff),
                batch_limit,
            )?;
            transaction.commit().map_err(io::Error::other)?;
            total = total.saturating_add(deleted);
            if deleted < batch_limit as u64 {
                break;
            }
        }
        Ok(total)
    }

    /// Proactively prune expired identities across all workspaces recorded in
    /// the identity table. Called on startup so dormant workspaces do not keep
    /// expired rows indefinitely.
    pub fn prune_expired_publications_all(&self) -> io::Result<u64> {
        self.prune_expired_publications_all_with_budget(PUBLICATION_PRUNE_MAINTENANCE_BUDGET)
    }

    /// Prune at most `max_rows` expired identities across all workspaces,
    /// sharing the caller's admin budget between independently committed
    /// batches.
    pub fn prune_expired_publications_all_with_budget(&self, max_rows: u64) -> io::Result<u64> {
        if max_rows == 0 {
            return Ok(0);
        }
        let mut client = self.pool.checkout()?;
        let workspaces: Vec<String> = client
            .query(
                "SELECT DISTINCT workspace_id FROM cluster_event_publications",
                &[],
            )
            .map_err(io::Error::other)?
            .into_iter()
            .map(|row| row.get(0))
            .collect();
        drop(client);
        let mut total = 0u64;
        for workspace_id in workspaces {
            let remaining = max_rows.saturating_sub(total);
            if remaining == 0 {
                break;
            }
            total = total.saturating_add(
                self.prune_expired_publications_with_budget(&workspace_id, remaining)?,
            );
        }
        Ok(total)
    }

    fn spawn_subscription(
        &self,
        workspace_id: &str,
        initial_seq: u64,
    ) -> io::Result<broadcast::Receiver<ClusterSubscriptionEvent>> {
        let (sender, receiver) = broadcast::channel(256);
        let bus = self.clone();
        let workspace = workspace_id.to_string();
        let poll = bus.subscribe_poll;
        std::thread::Builder::new()
            .name("ion-cluster-subscribe".into())
            .spawn(move || {
                let mut last = initial_seq;
                loop {
                    if sender.receiver_count() == 0 {
                        break;
                    }
                    std::thread::sleep(poll);
                    if sender.receiver_count() == 0 {
                        break;
                    }
                    match bus.resume(&workspace, last, 128) {
                        Ok(page) => {
                            if page.reset_required {
                                last = page.latest_seq;
                                if sender
                                    .send(ClusterSubscriptionEvent::ResetRequired {
                                        latest_seq: page.latest_seq,
                                    })
                                    .is_err()
                                {
                                    return;
                                }
                                continue;
                            }
                            for envelope in page.events {
                                last = last.max(envelope.seq);
                                if sender
                                    .send(ClusterSubscriptionEvent::Event(envelope))
                                    .is_err()
                                {
                                    return;
                                }
                            }
                        }
                        Err(error) => {
                            tracing::warn!(%error, workspace = %workspace, "cluster event subscription poll failed");
                        }
                    }
                }
            })
            .map_err(io::Error::other)?;
        Ok(receiver)
    }

    fn advisory_lock(
        transaction: &mut postgres::Transaction<'_>,
        workspace_id: &str,
    ) -> io::Result<()> {
        transaction
            .query_one(
                "SELECT pg_advisory_xact_lock(0, hashtext($1))",
                &[&workspace_id],
            )
            .map_err(io::Error::other)?;
        Ok(())
    }

    fn try_advisory_lock(
        transaction: &mut postgres::Transaction<'_>,
        workspace_id: &str,
    ) -> io::Result<bool> {
        Ok(transaction
            .query_one(
                "SELECT pg_try_advisory_xact_lock(0, hashtext($1))",
                &[&workspace_id],
            )
            .map_err(io::Error::other)?
            .get(0))
    }
}
