//! PostgreSQL-backed shared coordination adapters for multi-node operation
//! (spec 472). All nodes share one database pool for lease ownership,
//! monotonic revisions, worker fencing, the ordered event log and upload
//! content bodies.

use super::ContentStore;
use super::content::{validate_id, validate_workspace_id};
use super::events::{
    ClusterEvent, ClusterEventBus, ClusterPublication, ClusterSubscriptionEvent, EventEnvelope,
    EventPage,
};
use super::revision::{RevisionCoordinator, WorkspaceLease};
use super::workers::{JobLease, WorkerCoordinator};
use crate::store::PostgresStore;
use postgres::{Client, IsolationLevel};
use std::io;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::broadcast;

const DEFAULT_EVENT_CAPACITY: usize = 512;
const DEFAULT_LEASE_TTL_MS: u64 = 60_000;
const DEFAULT_PUBLICATION_RETENTION_MS: u64 = 7 * 24 * 60 * 60 * 1000;
const SUBSCRIBE_POLL: Duration = Duration::from_millis(50);

fn to_i64(value: u64) -> i64 {
    i64::try_from(value).unwrap_or(i64::MAX)
}

fn from_i64(value: i64) -> u64 {
    u64::try_from(value).unwrap_or(0)
}

pub(crate) fn db_now_ms<C: postgres::GenericClient>(client: &mut C) -> io::Result<u64> {
    let row = client
        .query_one(
            "SELECT (extract(epoch FROM clock_timestamp()) * 1000)::bigint",
            &[],
        )
        .map_err(io::Error::other)?;
    Ok(from_i64(row.get(0)))
}

fn is_postgres_deadline_error(error: &postgres::Error) -> bool {
    matches!(
        error.code().map(|code| code.code()),
        Some("55P03" | "57014")
    )
}

fn map_acquire_db_error(error: postgres::Error) -> io::Error {
    if is_postgres_deadline_error(&error) {
        io::Error::new(
            io::ErrorKind::TimedOut,
            "workspace revision lease timed out",
        )
    } else {
        io::Error::other(error)
    }
}

/// Apply the caller's remaining monotonic acquisition budget to every lock
/// wait and statement inside this transaction. PostgreSQL interprets bare
/// integer `SET` values as milliseconds.
fn apply_acquire_deadline(
    transaction: &mut postgres::Transaction<'_>,
    deadline: Instant,
) -> io::Result<()> {
    let remaining = deadline.saturating_duration_since(Instant::now());
    if remaining.is_zero() {
        return Err(io::Error::new(
            io::ErrorKind::TimedOut,
            "workspace revision lease timed out",
        ));
    }
    let millis = remaining.as_millis().max(1).min(i64::MAX as u128) as i64;
    transaction
        .batch_execute(&format!(
            "SET LOCAL lock_timeout = {millis}; SET LOCAL statement_timeout = {millis};"
        ))
        .map_err(map_acquire_db_error)
}

/// Best-effort bounded cleanup of an ownership row after a timed-out acquire.
/// It never waits for pool capacity and caps its own database waits so a
/// failed acquisition still respects its caller-facing deadline.
fn cleanup_acquired_lease(client: &mut Client, workspace_id: &str, node_id: &str, token: &str) {
    let Ok(mut transaction) = client.transaction() else {
        return;
    };
    let _ =
        transaction.batch_execute("SET LOCAL lock_timeout = 10; SET LOCAL statement_timeout = 25;");
    let _ = transaction.execute(
        "UPDATE cluster_workspace_leases
         SET owner = '', token = '', expires_at_ms = 0
         WHERE workspace_id = $1 AND owner = $2 AND token = $3",
        &[&workspace_id, &node_id, &token],
    );
    let _ = transaction.commit();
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
        }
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
        self.publication_retention_ms =
            retention.as_millis().min(u64::MAX as u128) as u64;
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

    fn publish_envelope(
        &self,
        workspace_id: &str,
        event: &ClusterEvent,
        publication_id: Option<&str>,
    ) -> io::Result<u64> {
        let mut client = self.pool.checkout()?;
        let mut transaction = client.transaction().map_err(io::Error::other)?;
        Self::advisory_lock(&mut transaction, workspace_id)?;
        if let Some(id) = publication_id {
            if let Some(row) = transaction
                .query_opt(
                    "SELECT seq FROM cluster_event_publications
                     WHERE workspace_id = $1 AND publication_id = $2",
                    &[&workspace_id, &id],
                )
                .map_err(io::Error::other)?
            {
                let seq = from_i64(row.get(0));
                transaction.commit().map_err(io::Error::other)?;
                return Ok(seq);
            }
            // A schema-v7 node can still publish after this node applied
            // schema v8/v9. Recover the retained event's original sequence
            // and record its identity instead of attempting a duplicate insert
            // that would violate cluster_events(workspace_id, publication_id)
            // (spec 485).
            if let Some(row) = transaction
                .query_opt(
                    "SELECT seq FROM cluster_events
                     WHERE workspace_id = $1 AND publication_id = $2",
                    &[&workspace_id, &id],
                )
                .map_err(io::Error::other)?
            {
                let seq = from_i64(row.get(0));
                transaction
                    .execute(
                        "INSERT INTO cluster_event_publications
                            (workspace_id, publication_id, seq, recorded_at_ms)
                         VALUES ($1, $2, $3,
                            (extract(epoch FROM clock_timestamp()) * 1000)::bigint)
                         ON CONFLICT (workspace_id, publication_id) DO NOTHING",
                        &[&workspace_id, &id, &to_i64(seq)],
                    )
                    .map_err(io::Error::other)?;
                transaction.commit().map_err(io::Error::other)?;
                return Ok(seq);
            }
        }
        let seq = from_i64(
            transaction
                .query_one(
                    "INSERT INTO cluster_event_sequences (workspace_id, last_seq)
                     VALUES ($1, 1)
                     ON CONFLICT (workspace_id) DO UPDATE SET
                         last_seq = cluster_event_sequences.last_seq + 1
                     RETURNING last_seq",
                    &[&workspace_id],
                )
                .map_err(io::Error::other)?
                .get(0),
        );
        let json = serde_json::to_string(event).map_err(io::Error::other)?;
        if let Some(id) = publication_id {
            transaction
                .execute(
                    "INSERT INTO cluster_event_publications
                        (workspace_id, publication_id, seq, recorded_at_ms)
                     VALUES ($1, $2, $3,
                        (extract(epoch FROM clock_timestamp()) * 1000)::bigint)",
                    &[&workspace_id, &id, &to_i64(seq)],
                )
                .map_err(io::Error::other)?;
        }
        transaction
            .execute(
                "INSERT INTO cluster_events (workspace_id, seq, publication_id, event_json)
                 VALUES ($1, $2, $3, $4)",
                &[&workspace_id, &to_i64(seq), &publication_id, &json],
            )
            .map_err(io::Error::other)?;
        let cutoff = to_i64(seq).saturating_sub(self.event_capacity as i64);
        transaction
            .execute(
                "DELETE FROM cluster_events WHERE workspace_id = $1 AND seq <= $2",
                &[&workspace_id, &cutoff],
            )
            .map_err(io::Error::other)?;
        let now_ms = db_now_ms(&mut transaction)?;
        let retention_cutoff = now_ms.saturating_sub(self.publication_retention_ms);
        transaction
            .execute(
                "DELETE FROM cluster_event_publications p
                 WHERE p.workspace_id = $1
                   AND p.recorded_at_ms < $2
                   AND NOT EXISTS (
                       SELECT 1 FROM cluster_publications c
                       WHERE c.workspace_id = p.workspace_id
                         AND c.publication_id = p.publication_id
                   )",
                &[&workspace_id, &to_i64(retention_cutoff)],
            )
            .map_err(io::Error::other)?;
        transaction.commit().map_err(io::Error::other)?;
        Ok(seq)
    }
}

impl PostgresSharedAdapters {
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
            || expires_at_ms <= now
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
            let revision = match existing {
                None => {
                    transaction
                        .execute(
                            "INSERT INTO cluster_workspace_leases
                             (workspace_id, owner, token, expires_at_ms, revision)
                             VALUES ($1, $2, $3, $4, 0)",
                            &[&workspace_id, &node_id, &token, &to_i64(now + ttl)],
                        )
                        .map_err(map_acquire_db_error)?;
                    0
                }
                Some(row) => {
                    let owner: String = row.get(0);
                    let expires_at_ms = from_i64(row.get::<_, i64>(1));
                    let revision = from_i64(row.get::<_, i64>(2));
                    if owner == node_id && expires_at_ms > now {
                        return Err(io::Error::new(
                            io::ErrorKind::WouldBlock,
                            "node already holds this workspace lease",
                        ));
                    }
                    if owner.is_empty() || expires_at_ms <= now {
                        transaction
                            .execute(
                                "UPDATE cluster_workspace_leases
                                 SET owner = $2, token = $3, expires_at_ms = $4
                                 WHERE workspace_id = $1",
                                &[
                                    &workspace_id,
                                    &node_id,
                                    &token,
                                    &to_i64(now.saturating_add(ttl)),
                                ],
                            )
                            .map_err(map_acquire_db_error)?;
                        revision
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
                    cleanup_acquired_lease(&mut client, workspace_id, node_id, &token);
                }
                return Err(error);
            }
            if Instant::now() >= deadline {
                cleanup_acquired_lease(&mut client, workspace_id, node_id, &token);
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "workspace revision lease timed out",
                ));
            }
            let pool = Arc::clone(&self.pool);
            let workspace = workspace_id.to_string();
            let owner = node_id.to_string();
            let release_token = token.clone();
            return Ok(WorkspaceLease::new(
                workspace_id.to_string(),
                node_id.to_string(),
                token,
                revision,
                move || {
                    if let Ok(mut client) = pool.checkout() {
                        let _ = client.execute(
                            "UPDATE cluster_workspace_leases
                             SET owner = '', token = '', expires_at_ms = 0
                             WHERE workspace_id = $1 AND owner = $2 AND token = $3",
                            &[&workspace, &owner, &release_token],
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

impl WorkerCoordinator for PostgresSharedAdapters {
    fn claim(
        &self,
        job_id: &str,
        owner: &str,
        _now_ms: u64,
        ttl_ms: u64,
    ) -> io::Result<Option<JobLease>> {
        if owner.trim().is_empty() || ttl_ms == 0 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "worker lease requires an owner and positive ttl",
            ));
        }
        let mut client = self.pool.checkout()?;
        let mut transaction = client.transaction().map_err(io::Error::other)?;
        transaction
            .query_one("SELECT pg_advisory_xact_lock(1, hashtext($1))", &[&job_id])
            .map_err(io::Error::other)?;
        let existing = transaction
            .query_opt(
                "SELECT owner, generation, expires_at_ms
                 FROM cluster_worker_leases WHERE job_id = $1 FOR UPDATE",
                &[&job_id],
            )
            .map_err(io::Error::other)?;
        // Evaluate expiry after obtaining the ownership row lock so a wait on
        // another transaction cannot revive an expired generation (spec 489).
        let now_ms = db_now_ms(&mut transaction)?;
        let expires_at_ms = now_ms.saturating_add(ttl_ms);
        let lease = match existing {
            None => {
                transaction
                    .execute(
                        "INSERT INTO cluster_worker_leases
                            (job_id, owner, generation, expires_at_ms)
                         VALUES ($1, $2, 1, $3)",
                        &[&job_id, &owner, &to_i64(expires_at_ms)],
                    )
                    .map_err(io::Error::other)?;
                Some(JobLease {
                    job_id: job_id.to_string(),
                    owner: owner.to_string(),
                    generation: 1,
                    expires_at_ms,
                })
            }
            Some(row) => {
                let current_owner: String = row.get(0);
                let generation = from_i64(row.get::<_, i64>(1));
                let current_expires = from_i64(row.get::<_, i64>(2));
                if current_owner == owner || current_owner.is_empty() || current_expires <= now_ms {
                    let generation = generation.saturating_add(1);
                    transaction
                        .execute(
                            "UPDATE cluster_worker_leases
                             SET owner = $2, generation = $3, expires_at_ms = $4
                             WHERE job_id = $1",
                            &[&job_id, &owner, &to_i64(generation), &to_i64(expires_at_ms)],
                        )
                        .map_err(io::Error::other)?;
                    Some(JobLease {
                        job_id: job_id.to_string(),
                        owner: owner.to_string(),
                        generation,
                        expires_at_ms,
                    })
                } else {
                    None
                }
            }
        };
        transaction.commit().map_err(io::Error::other)?;
        Ok(lease)
    }

    fn renew(&self, lease: &JobLease, _now_ms: u64, ttl_ms: u64) -> io::Result<Option<JobLease>> {
        if ttl_ms == 0 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "worker lease requires a positive ttl",
            ));
        }
        let mut client = self.pool.checkout()?;
        let mut transaction = client.transaction().map_err(io::Error::other)?;
        let existing = transaction
            .query_opt(
                "SELECT owner, generation, expires_at_ms
                 FROM cluster_worker_leases WHERE job_id = $1 FOR UPDATE",
                &[&lease.job_id],
            )
            .map_err(io::Error::other)?;
        // Fresh database time after waiting for the row lock rejects a renewal
        // whose ownership period expired while blocked (spec 489).
        let now = db_now_ms(&mut transaction)?;
        let renewed = match existing {
            Some(row) => {
                let owner: String = row.get(0);
                let generation = from_i64(row.get::<_, i64>(1));
                let expires_at_ms = from_i64(row.get::<_, i64>(2));
                if !owner.is_empty()
                    && owner == lease.owner
                    && generation == lease.generation
                    && expires_at_ms > now
                {
                    let expires_at_ms = now.saturating_add(ttl_ms);
                    transaction
                        .execute(
                            "UPDATE cluster_worker_leases
                             SET expires_at_ms = $2
                             WHERE job_id = $1 AND owner = $3 AND generation = $4",
                            &[
                                &lease.job_id,
                                &to_i64(expires_at_ms),
                                &lease.owner,
                                &to_i64(lease.generation),
                            ],
                        )
                        .map_err(io::Error::other)?;
                    Some(JobLease {
                        expires_at_ms,
                        ..lease.clone()
                    })
                } else {
                    None
                }
            }
            None => None,
        };
        transaction.commit().map_err(io::Error::other)?;
        Ok(renewed)
    }

    fn release(&self, lease: &JobLease) -> io::Result<()> {
        let mut client = self.pool.checkout()?;
        client
            .execute(
                "UPDATE cluster_worker_leases
                 SET owner = '', expires_at_ms = 0
                 WHERE job_id = $1 AND owner = $2 AND generation = $3",
                &[&lease.job_id, &lease.owner, &to_i64(lease.generation)],
            )
            .map_err(io::Error::other)?;
        Ok(())
    }

    fn owner(&self, job_id: &str, _now_ms: u64) -> io::Result<Option<String>> {
        let mut client = self.pool.checkout()?;
        let row = client
            .query_opt(
                "SELECT owner FROM cluster_worker_leases
                 WHERE job_id = $1 AND owner <> ''
                   AND expires_at_ms > (extract(epoch FROM clock_timestamp()) * 1000)::bigint",
                &[&job_id],
            )
            .map_err(io::Error::other)?;
        Ok(row.map(|row| row.get(0)))
    }
}

impl ClusterEventBus for PostgresSharedAdapters {
    fn publish(&self, workspace_id: &str, event: ClusterEvent) -> io::Result<u64> {
        self.publish_envelope(workspace_id, &event, None)
    }

    fn publish_record(&self, workspace_id: &str, record: &ClusterPublication) -> io::Result<u64> {
        self.publish_envelope(workspace_id, &record.event, Some(&record.id))
    }

    fn resume(&self, workspace_id: &str, since: u64, limit: usize) -> io::Result<EventPage> {
        let mut client = self.pool.checkout()?;
        let mut transaction = client
            .build_transaction()
            .isolation_level(IsolationLevel::RepeatableRead)
            .start()
            .map_err(io::Error::other)?;
        let latest = transaction
            .query_opt(
                "SELECT last_seq FROM cluster_event_sequences WHERE workspace_id = $1",
                &[&workspace_id],
            )
            .map_err(io::Error::other)?
            .map(|row| from_i64(row.get(0)))
            .unwrap_or(0);
        let min_seq = transaction
            .query_one(
                "SELECT MIN(seq) FROM cluster_events WHERE workspace_id = $1",
                &[&workspace_id],
            )
            .map_err(io::Error::other)?
            .get::<_, Option<i64>>(0)
            .map(from_i64);
        let reset_required = min_seq.is_some_and(|earliest| since.saturating_add(1) < earliest);
        let events = if reset_required {
            Vec::new()
        } else {
            let limit = i64::try_from(limit.max(1)).unwrap_or(i64::MAX);
            let rows = transaction
                .query(
                    "SELECT seq, publication_id, event_json
                     FROM cluster_events
                     WHERE workspace_id = $1 AND seq > $2
                     ORDER BY seq LIMIT $3",
                    &[&workspace_id, &to_i64(since), &limit],
                )
                .map_err(io::Error::other)?;
            let mut events = Vec::with_capacity(rows.len());
            for row in rows {
                let seq = from_i64(row.get(0));
                let publication_id: Option<String> = row.get(1);
                let json: String = row.get(2);
                let event: ClusterEvent = serde_json::from_str(&json)
                    .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
                events.push(EventEnvelope {
                    seq,
                    workspace_id: workspace_id.to_string(),
                    publication_id,
                    event,
                });
            }
            events
        };
        transaction.commit().map_err(io::Error::other)?;
        let earliest_seq = min_seq.unwrap_or_else(|| latest.saturating_add(1));
        Ok(EventPage {
            events,
            earliest_seq,
            latest_seq: latest,
            reset_required,
        })
    }

    fn latest_seq(&self, workspace_id: &str) -> io::Result<u64> {
        let mut client = self.pool.checkout()?;
        Ok(client
            .query_opt(
                "SELECT last_seq FROM cluster_event_sequences WHERE workspace_id = $1",
                &[&workspace_id],
            )
            .map_err(io::Error::other)?
            .map(|row| from_i64(row.get(0)))
            .unwrap_or(0))
    }

    fn subscribe(
        &self,
        workspace_id: &str,
    ) -> io::Result<broadcast::Receiver<ClusterSubscriptionEvent>> {
        let last = self.latest_seq(workspace_id).unwrap_or(0);
        self.spawn_subscription(workspace_id, last)
    }
}

impl ContentStore for PostgresSharedAdapters {
    fn health(&self) -> io::Result<()> {
        let mut client = self.pool.checkout()?;
        client
            .query("SELECT last_seq FROM cluster_event_sequences LIMIT 0", &[])
            .map_err(io::Error::other)?;
        Ok(())
    }

    fn put(&self, workspace_id: &str, upload_id: &str, bytes: &[u8]) -> io::Result<()> {
        validate_workspace_id(workspace_id)?;
        validate_id(upload_id)?;
        let mut client = self.pool.checkout()?;
        client
            .execute(
                "INSERT INTO cluster_content_objects (workspace_id, upload_id, bytes)
                 VALUES ($1, $2, $3)
                 ON CONFLICT (workspace_id, upload_id) DO UPDATE SET bytes = EXCLUDED.bytes",
                &[&workspace_id, &upload_id, &bytes],
            )
            .map_err(io::Error::other)?;
        Ok(())
    }

    fn get(&self, workspace_id: &str, upload_id: &str) -> io::Result<Option<Vec<u8>>> {
        validate_workspace_id(workspace_id)?;
        validate_id(upload_id)?;
        let mut client = self.pool.checkout()?;
        let row = client
            .query_opt(
                "SELECT bytes FROM cluster_content_objects
                 WHERE workspace_id = $1 AND upload_id = $2",
                &[&workspace_id, &upload_id],
            )
            .map_err(io::Error::other)?;
        Ok(row.map(|row| row.get(0)))
    }

    fn len(&self, workspace_id: &str, upload_id: &str) -> io::Result<Option<u64>> {
        validate_workspace_id(workspace_id)?;
        validate_id(upload_id)?;
        let mut client = self.pool.checkout()?;
        let row = client
            .query_opt(
                "SELECT COALESCE(size_bytes, octet_length(bytes)::bigint)
                 FROM cluster_content_objects
                 WHERE workspace_id = $1 AND upload_id = $2",
                &[&workspace_id, &upload_id],
            )
            .map_err(io::Error::other)?;
        Ok(row.map(|row| from_i64(row.get(0))))
    }

    fn delete(&self, workspace_id: &str, upload_id: &str) -> io::Result<()> {
        validate_workspace_id(workspace_id)?;
        validate_id(upload_id)?;
        let mut client = self.pool.checkout()?;
        client
            .execute(
                "DELETE FROM cluster_content_objects
                 WHERE workspace_id = $1 AND upload_id = $2",
                &[&workspace_id, &upload_id],
            )
            .map_err(io::Error::other)?;
        Ok(())
    }

    fn list(&self, workspace_id: &str) -> io::Result<Vec<String>> {
        validate_workspace_id(workspace_id)?;
        let mut client = self.pool.checkout()?;
        let rows = client
            .query(
                "SELECT upload_id FROM cluster_content_objects
                 WHERE workspace_id = $1 ORDER BY upload_id",
                &[&workspace_id],
            )
            .map_err(io::Error::other)?;
        Ok(rows.into_iter().map(|row| row.get(0)).collect())
    }

    fn read_range(
        &self,
        workspace_id: &str,
        upload_id: &str,
        offset: u64,
        len: usize,
    ) -> io::Result<Option<Vec<u8>>> {
        validate_workspace_id(workspace_id)?;
        validate_id(upload_id)?;
        let mut client = self.pool.checkout()?;
        let start = i32::try_from(offset.saturating_add(1)).unwrap_or(i32::MAX);
        let count = i32::try_from(len).unwrap_or(i32::MAX);
        let row = client
            .query_opt(
                "SELECT substring(bytes from $3::integer for $4::integer)
                 FROM cluster_content_objects
                 WHERE workspace_id = $1 AND upload_id = $2",
                &[&workspace_id, &upload_id, &start, &count],
            )
            .map_err(io::Error::other)?;
        Ok(row.map(|row| row.get(0)))
    }
}
