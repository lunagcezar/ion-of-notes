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
    CleanupMetricCounters, DeferredWorkspaceCleanup, MAX_DEFERRED_WORKSPACE_CLEANUPS,
    drain_deferred_workspace_cleanups, enqueue_deferred_workspace_cleanup,
    load_deferred_workspace_cleanups, persist_deferred_workspace_cleanup,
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
use database_time::{apply_transaction_deadline, map_deadline_error, to_i64};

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
/// Deterministic keyset page size for maintenance workspace discovery.
pub(super) const MAINTENANCE_WORKSPACE_PAGE_SIZE: usize = 128;
pub const PUBLICATION_MAINTENANCE_DEFAULT_WORKSPACES: usize = 1_000;
pub const PUBLICATION_MAINTENANCE_DEFAULT_BATCHES: usize = 100;
pub const PUBLICATION_MAINTENANCE_DEFAULT_TIME: Duration = Duration::from_secs(30);

/// Independent limits for one maintenance run: rows deleted, workspaces
/// discovered/scanned, committed batches and an elapsed deadline (spec 546).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PublicationMaintenanceBudget {
    pub max_deleted_rows: u64,
    pub max_workspaces: usize,
    pub max_batches: usize,
    pub deadline: Instant,
}

impl PublicationMaintenanceBudget {
    pub fn new(max_deleted_rows: u64) -> Self {
        Self {
            max_deleted_rows,
            max_workspaces: PUBLICATION_MAINTENANCE_DEFAULT_WORKSPACES,
            max_batches: PUBLICATION_MAINTENANCE_DEFAULT_BATCHES,
            deadline: Instant::now() + PUBLICATION_MAINTENANCE_DEFAULT_TIME,
        }
    }

    pub fn with_max_workspaces(mut self, max_workspaces: usize) -> Self {
        self.max_workspaces = max_workspaces;
        self
    }

    pub fn with_max_batches(mut self, max_batches: usize) -> Self {
        self.max_batches = max_batches;
        self
    }

    pub fn with_deadline(mut self, deadline: Instant) -> Self {
        self.deadline = deadline;
        self
    }

    pub fn with_time_budget(mut self, budget: Duration) -> Self {
        self.deadline = Instant::now() + budget;
        self
    }

    pub fn expired(&self) -> bool {
        Instant::now() >= self.deadline
    }
}

/// Resumable progress from one paginated maintenance workspace discovery page
/// (spec 545/547). `next_cursor` is the last processed workspace and is passed
/// back as `after_workspace` to continue deterministically.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublicationMaintenanceProgress {
    pub deleted_rows: u64,
    pub scanned_workspaces: usize,
    pub next_cursor: Option<String>,
    pub has_more: bool,
}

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
        .map_err(|error| map_deadline_error(error, "publication identity cleanup"))?;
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
        client: &mut Client,
        workspace_id: &str,
        node_id: &str,
        token: &str,
    ) {
        let entry = DeferredWorkspaceCleanup {
            workspace_id: workspace_id.to_string(),
            node_id: node_id.to_string(),
            token: token.to_string(),
        };
        enqueue_deferred_workspace_cleanup(&self.deferred_workspace_cleanups, entry.clone());
        let mut persisted = persist_deferred_workspace_cleanup(client, &entry);
        if persisted.is_err()
            && let Ok(mut fresh) = self.pool.checkout_before(
                Instant::now() + Duration::from_millis(OWNERSHIP_CLEANUP_POOL_TIMEOUT_MS),
            )
        {
            persisted = persist_deferred_workspace_cleanup(&mut fresh, &entry);
        }
        if let Err(error) = persisted {
            tracing::warn!(
                %error,
                workspace = workspace_id,
                "deferred ownership cleanup could not be persisted; keeping in-process recovery"
            );
        }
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
    /// complete inside the immediate cleanup budget (specs 543 and 556).
    /// Durable entries are loaded from PostgreSQL so recovery works after a
    /// process restart. Returns the number of entries resolved. Retained work
    /// is bounded and lease TTL remains the final safeguard.
    pub fn retry_deferred_ownership_cleanups(&self) -> io::Result<u64> {
        let deadline = Instant::now() + Duration::from_millis(OWNERSHIP_CLEANUP_POOL_TIMEOUT_MS);
        let mut client = self.pool.checkout_before(deadline)?;
        let durable =
            load_deferred_workspace_cleanups(&mut client, MAX_DEFERRED_WORKSPACE_CLEANUPS)?;
        for entry in durable {
            enqueue_deferred_workspace_cleanup(&self.deferred_workspace_cleanups, entry);
        }
        Ok(self.drain_deferred_workspace_cleanups(&mut client, 16) as u64)
    }

    /// Number of token-specific workspace cleanups waiting in this adapter's
    /// in-process queue.
    pub fn deferred_workspace_cleanup_count(&self) -> usize {
        self.deferred_workspace_cleanups.lock_or_log().len()
    }

    /// Number of durable deferred cleanup entries stored in PostgreSQL.
    pub fn durable_deferred_workspace_cleanup_count(&self) -> io::Result<u64> {
        let mut client = self.pool.checkout_before(
            Instant::now() + Duration::from_millis(OWNERSHIP_CLEANUP_POOL_TIMEOUT_MS),
        )?;
        let count: i64 = client
            .query_one(
                "SELECT COUNT(*) FROM cluster_deferred_ownership_cleanups",
                &[],
            )
            .map_err(io::Error::other)?
            .get(0);
        Ok(count.max(0) as u64)
    }
}

impl crate::cluster::ClusterMaintenance for PostgresSharedAdapters {
    fn run_cluster_maintenance(
        &self,
        after_workspace: Option<&str>,
    ) -> io::Result<crate::cluster::ClusterMaintenanceReport> {
        let deferred_cleanups_resolved = self.retry_deferred_ownership_cleanups()?;
        let budget = PublicationMaintenanceBudget::new(PUBLICATION_PRUNE_MAINTENANCE_BUDGET)
            .with_time_budget(Duration::from_secs(5));
        let progress =
            self.prune_expired_publications_all_budgeted_from(after_workspace, budget)?;
        Ok(crate::cluster::ClusterMaintenanceReport {
            deferred_cleanups_resolved,
            publications_deleted: progress.deleted_rows,
            next_cursor: progress.next_cursor,
            has_more: progress.has_more,
        })
    }
}

impl PostgresSharedAdapters {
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
        self.prune_expired_publications_with_limits(
            workspace_id,
            PublicationMaintenanceBudget::new(max_rows),
        )
    }

    /// Prune expired identities for one workspace under independent row,
    /// batch and elapsed-time limits (spec 546).
    pub fn prune_expired_publications_with_limits(
        &self,
        workspace_id: &str,
        budget: PublicationMaintenanceBudget,
    ) -> io::Result<u64> {
        if budget.max_deleted_rows == 0
            || budget.max_workspaces == 0
            || budget.max_batches == 0
            || budget.expired()
        {
            return Ok(0);
        }
        let mut client = match self.pool.checkout_before(budget.deadline) {
            Ok(client) => client,
            Err(error) if error.kind() == io::ErrorKind::TimedOut => return Ok(0),
            Err(error) => return Err(error),
        };
        let mut batches = budget.max_batches;
        self.prune_workspace_batches(
            &mut client,
            workspace_id,
            budget.max_deleted_rows,
            &mut batches,
            budget.deadline,
        )
    }

    fn prune_workspace_batches(
        &self,
        client: &mut postgres::Client,
        workspace_id: &str,
        max_rows: u64,
        batches: &mut usize,
        deadline: Instant,
    ) -> io::Result<u64> {
        if max_rows == 0 {
            return Ok(0);
        }
        const OPERATION: &str = "publication maintenance";
        let mut total = 0u64;
        while total < max_rows {
            if *batches == 0 || Instant::now() >= deadline {
                break;
            }
            let remaining = max_rows - total;
            let batch_limit = remaining
                .min(PUBLICATION_PRUNE_BATCH as u64)
                .min(i64::MAX as u64) as i64;
            let mut transaction = client.transaction().map_err(io::Error::other)?;
            if let Err(error) = apply_transaction_deadline(&mut transaction, deadline, OPERATION) {
                if error.kind() == io::ErrorKind::TimedOut {
                    break;
                }
                return Err(error);
            }
            if let Err(error) = transaction
                .query_one(
                    "SELECT pg_advisory_xact_lock(0, hashtext($1))",
                    &[&workspace_id],
                )
                .map_err(|error| map_deadline_error(error, OPERATION))
            {
                if error.kind() == io::ErrorKind::TimedOut {
                    break;
                }
                return Err(error);
            }
            let now_ms = match db_now_ms(&mut transaction) {
                Ok(now_ms) => now_ms,
                Err(error) if error.kind() == io::ErrorKind::TimedOut => break,
                Err(error) => return Err(error),
            };
            let cutoff = now_ms.saturating_sub(self.publication_retention_ms);
            let deleted = match delete_expired_publication_identities(
                &mut transaction,
                workspace_id,
                to_i64(cutoff),
                batch_limit,
            ) {
                Ok(deleted) => deleted,
                Err(error) if error.kind() == io::ErrorKind::TimedOut => break,
                Err(error) => return Err(error),
            };
            if let Err(error) = transaction.commit() {
                let mapped = map_deadline_error(error, OPERATION);
                if mapped.kind() == io::ErrorKind::TimedOut {
                    break;
                }
                return Err(mapped);
            }
            *batches -= 1;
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
    /// batches. Workspace discovery is paged deterministically by workspace id
    /// (spec 545).
    pub fn prune_expired_publications_all_with_budget(&self, max_rows: u64) -> io::Result<u64> {
        if max_rows == 0 {
            return Ok(0);
        }
        let progress = self
            .prune_expired_publications_all_budgeted(PublicationMaintenanceBudget::new(max_rows))?;
        Ok(progress.deleted_rows)
    }

    /// Run all-workspace publication maintenance under independent row,
    /// workspace, batch and elapsed-time budgets (spec 546). The returned
    /// progress is resumable with `next_cursor`.
    pub fn prune_expired_publications_all_budgeted(
        &self,
        budget: PublicationMaintenanceBudget,
    ) -> io::Result<PublicationMaintenanceProgress> {
        self.prune_expired_publications_all_budgeted_from(None, budget)
    }

    /// Start or resume all-workspace publication maintenance from a
    /// deterministic workspace cursor under independent budgets (spec 547).
    pub fn prune_expired_publications_all_budgeted_from(
        &self,
        after_workspace: Option<&str>,
        budget: PublicationMaintenanceBudget,
    ) -> io::Result<PublicationMaintenanceProgress> {
        let mut progress = PublicationMaintenanceProgress {
            deleted_rows: 0,
            scanned_workspaces: 0,
            next_cursor: after_workspace.map(str::to_string),
            has_more: false,
        };
        if budget.max_deleted_rows == 0
            || budget.max_workspaces == 0
            || budget.max_batches == 0
            || budget.expired()
        {
            return Ok(progress);
        }
        let mut client = match self.pool.checkout_before(budget.deadline) {
            Ok(client) => client,
            Err(error) if error.kind() == io::ErrorKind::TimedOut => {
                progress.has_more = true;
                return Ok(progress);
            }
            Err(error) => return Err(error),
        };
        let mut cursor: Option<String> = after_workspace.map(str::to_string);
        let mut scanned = 0usize;
        let mut batches = budget.max_batches;
        loop {
            if progress.deleted_rows >= budget.max_deleted_rows
                || scanned >= budget.max_workspaces
                || batches == 0
                || budget.expired()
            {
                progress.has_more = true;
                progress.next_cursor = cursor;
                break;
            }
            let remaining_workspaces = budget.max_workspaces - scanned;
            let limit = remaining_workspaces.min(MAINTENANCE_WORKSPACE_PAGE_SIZE);
            let page = match self.fetch_publication_workspace_page_within(
                &mut client,
                cursor.as_deref().unwrap_or(""),
                limit.saturating_add(1),
                budget.deadline,
            ) {
                Ok(page) => page,
                Err(error) if error.kind() == io::ErrorKind::TimedOut => {
                    progress.has_more = true;
                    progress.next_cursor = cursor;
                    break;
                }
                Err(error) => return Err(error),
            };
            if page.is_empty() {
                progress.has_more = false;
                progress.next_cursor = None;
                break;
            }
            let page_has_more = page.len() > limit;
            let page: Vec<String> = page.into_iter().take(limit).collect();
            let mut stopped = false;
            for workspace_id in page {
                if progress.deleted_rows >= budget.max_deleted_rows
                    || scanned >= budget.max_workspaces
                    || batches == 0
                    || budget.expired()
                {
                    stopped = true;
                    break;
                }
                let remaining_rows = budget.max_deleted_rows - progress.deleted_rows;
                let deleted = self.prune_workspace_batches(
                    &mut client,
                    &workspace_id,
                    remaining_rows,
                    &mut batches,
                    budget.deadline,
                )?;
                progress.deleted_rows = progress.deleted_rows.saturating_add(deleted);
                scanned += 1;
                progress.scanned_workspaces = scanned;
                let budget_exhausted = batches == 0
                    || progress.deleted_rows >= budget.max_deleted_rows
                    || budget.expired();
                if deleted >= remaining_rows || budget_exhausted {
                    // The budget may have stopped before this workspace was
                    // exhausted; keep the cursor before it for safe resumption.
                    stopped = true;
                    break;
                }
                cursor = Some(workspace_id);
                progress.next_cursor = cursor.clone();
            }
            if stopped {
                progress.has_more = true;
                progress.next_cursor = cursor;
                break;
            }
            if page_has_more {
                continue;
            }
            progress.has_more = false;
            progress.next_cursor = None;
            break;
        }
        Ok(progress)
    }

    fn query_publication_workspace_page<C: postgres::GenericClient>(
        &self,
        client: &mut C,
        after_workspace: &str,
        limit: usize,
    ) -> io::Result<Vec<String>> {
        let limit = i64::try_from(limit.max(1)).unwrap_or(i64::MAX);
        let retention_ms = to_i64(self.publication_retention_ms);
        let rows = client
            .query(
                "SELECT DISTINCT p.workspace_id
                 FROM cluster_event_publications p
                 WHERE p.workspace_id > $1
                   AND p.recorded_at_ms
                       < (extract(epoch FROM clock_timestamp()) * 1000)::bigint - $3
                   AND NOT EXISTS (
                       SELECT 1 FROM cluster_publications c
                       WHERE c.workspace_id = p.workspace_id
                         AND c.publication_id = p.publication_id
                   )
                 ORDER BY p.workspace_id
                 LIMIT $2",
                &[&after_workspace, &limit, &retention_ms],
            )
            .map_err(|error| map_deadline_error(error, "publication maintenance discovery"))?;
        Ok(rows.into_iter().map(|row| row.get(0)).collect())
    }

    fn fetch_publication_workspace_page(
        &self,
        client: &mut postgres::Client,
        after_workspace: &str,
        limit: usize,
    ) -> io::Result<Vec<String>> {
        self.query_publication_workspace_page(client, after_workspace, limit)
    }

    fn fetch_publication_workspace_page_within(
        &self,
        client: &mut postgres::Client,
        after_workspace: &str,
        limit: usize,
        deadline: Instant,
    ) -> io::Result<Vec<String>> {
        let mut transaction = client.transaction().map_err(io::Error::other)?;
        apply_transaction_deadline(
            &mut transaction,
            deadline,
            "publication maintenance discovery",
        )?;
        let page =
            self.query_publication_workspace_page(&mut transaction, after_workspace, limit)?;
        transaction.commit().map_err(io::Error::other)?;
        Ok(page)
    }

    /// Process one deterministic page of workspaces for publication-identity
    /// maintenance. The page requests at most `max_workspaces + 1` ordered
    /// identifiers so `has_more` and `next_cursor` allow resumable progress
    /// without loading the complete workspace set (spec 545).
    pub fn prune_expired_publications_page(
        &self,
        after_workspace: Option<&str>,
        max_workspaces: usize,
        max_rows: u64,
    ) -> io::Result<PublicationMaintenanceProgress> {
        let after = after_workspace.unwrap_or("");
        if max_rows == 0 {
            let page = {
                let mut client = self.pool.checkout()?;
                self.fetch_publication_workspace_page(&mut client, after, 1)?
            };
            return Ok(PublicationMaintenanceProgress {
                deleted_rows: 0,
                scanned_workspaces: 0,
                next_cursor: after_workspace.map(str::to_string),
                has_more: !page.is_empty(),
            });
        }
        if max_workspaces == 0 {
            return Ok(PublicationMaintenanceProgress {
                deleted_rows: 0,
                scanned_workspaces: 0,
                next_cursor: after_workspace.map(str::to_string),
                has_more: false,
            });
        }
        let page = {
            let mut client = self.pool.checkout()?;
            self.fetch_publication_workspace_page(
                &mut client,
                after,
                max_workspaces.saturating_add(1),
            )?
        };
        let has_more_after_page = page.len() > max_workspaces;
        let page: Vec<String> = page.into_iter().take(max_workspaces).collect();
        let mut deleted_rows = 0u64;
        let mut scanned_workspaces = 0usize;
        let mut next_cursor = after_workspace.map(str::to_string);
        let mut stopped_for_row_budget = false;
        for workspace_id in page {
            let remaining = max_rows.saturating_sub(deleted_rows);
            if remaining == 0 {
                stopped_for_row_budget = true;
                break;
            }
            let deleted = self.prune_expired_publications_with_budget(&workspace_id, remaining)?;
            deleted_rows = deleted_rows.saturating_add(deleted);
            scanned_workspaces += 1;
            if deleted < remaining {
                // The workspace was exhausted; advancing the cursor past it
                // preserves deterministic, resumable progress.
                next_cursor = Some(workspace_id);
            } else {
                // The row budget may not have exhausted this workspace; keep
                // the cursor before it so the next invocation retries it.
                stopped_for_row_budget = true;
                break;
            }
        }
        let has_more = has_more_after_page || stopped_for_row_budget;
        let next_cursor = if has_more { next_cursor } else { None };
        Ok(PublicationMaintenanceProgress {
            deleted_rows,
            scanned_workspaces,
            next_cursor,
            has_more,
        })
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
