//! PostgreSQL ownership integration scenarios (spec 550).

use crate::common;
use crate::support::{TRUNCATE, reset_database};
use ion_of_notes::cluster::{
    ClusterMaintenance, PostgresSharedAdapters, RevisionCoordinator, WorkerCoordinator,
};
use ion_of_notes::store::PostgresStore;
use std::io;
use std::time::{Duration, Instant};

#[test]
fn postgres_overlapping_renewals_equal_expiry_and_reassignment_preserve_ownership() {
    let Some(url) = common::postgres_test_url() else {
        return;
    };
    reset_database(&url);
    let store = PostgresStore::open(&url).unwrap();
    let adapters = PostgresSharedAdapters::from_store(&store);
    let mut monitor = postgres::Client::connect(&url, postgres::NoTls).unwrap();

    // Three successive renewals: only the exact newest representation may
    // release ownership, even when expiration timestamps are equal.
    let claimed = adapters
        .claim("job-three-renewals", "worker-a", 0, 5_000)
        .unwrap()
        .expect("claim");
    let first = adapters.renew(&claimed, 0, 5_000).unwrap().expect("first");
    let second = adapters.renew(&first, 0, 5_000).unwrap().expect("second");
    let third = adapters.renew(&second, 0, 5_000).unwrap().expect("third");
    assert_eq!(
        (
            first.renewal_revision,
            second.renewal_revision,
            third.renewal_revision
        ),
        (1, 2, 3)
    );
    monitor
        .execute(
            "UPDATE cluster_worker_leases SET expires_at_ms = $2 WHERE job_id = $1",
            &[&"job-three-renewals", &(first.expires_at_ms as i64)],
        )
        .unwrap();
    for old in [&claimed, &first, &second] {
        adapters.release(old).unwrap();
        assert_eq!(
            adapters.owner("job-three-renewals", 0).unwrap().as_deref(),
            Some("worker-a"),
            "stale release must not clear the newest renewal"
        );
    }
    adapters.release(&third).unwrap();
    assert!(adapters.owner("job-three-renewals", 0).unwrap().is_none());

    // A renewal whose validation completes after ownership was reassigned
    // must not clear the new generation.
    let expiring = PostgresSharedAdapters::from_store(&store)
        .with_post_commit_validation_delay(Duration::from_millis(800));
    let short = adapters
        .claim("job-reassigned", "worker-a", 0, 250)
        .unwrap()
        .expect("short claim");
    let expiring_clone = expiring.clone();
    let renewal = std::thread::spawn(move || {
        expiring_clone.renew_with_timeout(&short, 0, 250, Duration::from_secs(3))
    });
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        let (expires, revision): (i64, i64) = monitor
            .query_one(
                "SELECT expires_at_ms, renewal_revision
                 FROM cluster_worker_leases WHERE job_id = $1",
                &[&"job-reassigned"],
            )
            .map(|row| (row.get(0), row.get(1)))
            .unwrap();
        let now: i64 = monitor
            .query_one(
                "SELECT (extract(epoch FROM clock_timestamp()) * 1000)::bigint",
                &[],
            )
            .unwrap()
            .get(0);
        if revision == 1 && now >= expires {
            break;
        }
        assert!(Instant::now() < deadline, "renewal did not expire");
        std::thread::sleep(Duration::from_millis(10));
    }
    let replacement = adapters
        .claim("job-reassigned", "worker-b", 0, 5_000)
        .unwrap()
        .expect("replacement claim");
    assert!(replacement.generation > claimed.generation);
    let renewal_result = renewal.join().unwrap();
    assert!(
        renewal_result.is_ok(),
        "delayed expired validation should return None/Ok: {renewal_result:?}"
    );
    assert!(renewal_result.unwrap().is_none());
    assert_eq!(
        adapters.owner("job-reassigned", 0).unwrap().as_deref(),
        Some("worker-b"),
        "old renewal cleanup must preserve the new owner generation"
    );
    adapters.release(&replacement).unwrap();
    assert!(adapters.owner("job-reassigned", 0).unwrap().is_none());
    monitor.batch_execute(TRUNCATE).unwrap();
}

#[test]
fn postgres_post_commit_contention_matrix_verifies_bounded_cleanup_and_ttl_fallback() {
    let Some(url) = common::postgres_test_url() else {
        return;
    };
    reset_database(&url);
    let store = PostgresStore::open(&url).unwrap();
    let normal = PostgresSharedAdapters::from_store(&store);
    let delayed = PostgresSharedAdapters::from_store(&store)
        .with_post_commit_validation_delay(Duration::from_millis(800));
    let claimed = normal
        .claim("job-ttl-fallback", "worker-a", 0, 250)
        .unwrap()
        .expect("claim");
    let started = Instant::now();
    let delayed_adapters = delayed.clone();
    let renewal_lease = claimed.clone();
    let renewal = std::thread::spawn(move || {
        delayed_adapters.renew_with_timeout(&renewal_lease, 0, 250, Duration::from_secs(3))
    });
    let mut monitor = postgres::Client::connect(&url, postgres::NoTls).unwrap();
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        let revision: i64 = monitor
            .query_one(
                "SELECT renewal_revision FROM cluster_worker_leases WHERE job_id = $1",
                &[&"job-ttl-fallback"],
            )
            .unwrap()
            .get(0);
        if revision == 1 {
            break;
        }
        assert!(Instant::now() < deadline, "renewal did not commit");
        std::thread::sleep(Duration::from_millis(5));
    }
    let lock = common::postgres_interleaving::DatabaseRowLock::hold(
        &url,
        "SELECT 1 FROM cluster_worker_leases
         WHERE job_id = 'job-ttl-fallback' FOR UPDATE",
    );
    let renewal = renewal.join().unwrap();
    assert!(
        renewal.is_ok(),
        "expired post-commit validation must not return a usable lease: {renewal:?}"
    );
    assert!(renewal.unwrap().is_none());
    assert!(
        started.elapsed() < Duration::from_millis(1_500),
        "bounded worker cleanup blocked: {:?}",
        started.elapsed()
    );
    assert!(delayed.ownership_cleanup_metrics().deferred >= 1);
    lock.release();

    // Even when deferred cleanup did not clear the row, the expired lease is
    // no longer usable and a newer owner can take over with a new generation.
    let db_now: i64 = monitor
        .query_one(
            "SELECT (extract(epoch FROM clock_timestamp()) * 1000)::bigint",
            &[],
        )
        .unwrap()
        .get(0);
    let (owner, expires): (String, i64) = monitor
        .query_one(
            "SELECT owner, expires_at_ms FROM cluster_worker_leases WHERE job_id = $1",
            &[&"job-ttl-fallback"],
        )
        .map(|row| (row.get(0), row.get(1)))
        .unwrap();
    assert_eq!(owner, "worker-a");
    assert!(expires <= db_now, "renewal should have expired naturally");
    assert!(normal.owner("job-ttl-fallback", 0).unwrap().is_none());
    let replacement = normal
        .claim("job-ttl-fallback", "worker-b", 0, 5_000)
        .unwrap()
        .expect("expired ownership takeover");
    assert!(replacement.generation > claimed.generation);
    assert_eq!(replacement.renewal_revision, 0);
    normal.release(&replacement).unwrap();
    monitor.batch_execute(TRUNCATE).unwrap();
}

#[test]
fn postgres_workspace_cleanup_uncertainty_is_observable_and_recoverable() {
    let Some(url) = common::postgres_test_url() else {
        return;
    };
    reset_database(&url);
    let store = PostgresStore::open(&url).unwrap();
    let adapters = PostgresSharedAdapters::from_store(&store)
        .with_lease_ttl(Duration::from_secs(15))
        .with_post_commit_validation_delay(Duration::from_millis(800));
    let started = Instant::now();
    let acquire_adapters = adapters.clone();
    let acquire = std::thread::spawn(move || {
        acquire_adapters.acquire("ws-cleanup-uncertain", "node-a", Duration::from_millis(120))
    });
    let mut monitor = postgres::Client::connect(&url, postgres::NoTls).unwrap();
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        let count: i64 = monitor
            .query_one(
                "SELECT COUNT(*) FROM cluster_workspace_leases
                 WHERE workspace_id = 'ws-cleanup-uncertain' AND owner = 'node-a'",
                &[],
            )
            .unwrap()
            .get(0);
        if count == 1 {
            break;
        }
        assert!(Instant::now() < deadline, "acquisition did not commit");
        std::thread::sleep(Duration::from_millis(5));
    }
    let lock = common::postgres_interleaving::DatabaseRowLock::hold(
        &url,
        "SELECT 1 FROM cluster_workspace_leases
         WHERE workspace_id = 'ws-cleanup-uncertain' FOR UPDATE",
    );
    let result = acquire.join().unwrap();
    let elapsed = started.elapsed();
    assert_eq!(
        result.unwrap_err().kind(),
        io::ErrorKind::TimedOut,
        "acquisition deadline must be reported"
    );
    let cleanup_bound = Duration::from_millis(
        ion_of_notes::cluster::OWNERSHIP_CLEANUP_LOCK_TIMEOUT_MS
            + ion_of_notes::cluster::OWNERSHIP_CLEANUP_STATEMENT_TIMEOUT_MS
            + 200,
    );
    assert!(
        elapsed < Duration::from_millis(800) + cleanup_bound,
        "bounded cleanup blocked beyond its budget: {elapsed:?}"
    );
    let metrics = adapters.ownership_cleanup_metrics();
    assert!(metrics.deferred >= 1 && metrics.failed >= 1, "{metrics:?}");
    assert!(metrics.deferred_pending >= 1, "{metrics:?}");
    assert_eq!(adapters.deferred_workspace_cleanup_count(), 1);
    assert_eq!(
        adapters.durable_deferred_workspace_cleanup_count().unwrap(),
        1
    );
    let (owner, token, expires): (String, String, i64) = monitor
        .query_one(
            "SELECT owner, token, expires_at_ms FROM cluster_workspace_leases
             WHERE workspace_id = 'ws-cleanup-uncertain'",
            &[],
        )
        .map(|row| (row.get(0), row.get(1), row.get(2)))
        .unwrap();
    assert_eq!(owner, "node-a");
    assert!(!token.is_empty());
    let db_now: i64 = monitor
        .query_one(
            "SELECT (extract(epoch FROM clock_timestamp()) * 1000)::bigint",
            &[],
        )
        .unwrap()
        .get(0);
    assert!(expires > db_now, "ownership remained active while locked");
    lock.release();

    let resolved = adapters.retry_deferred_ownership_cleanups().unwrap();
    assert_eq!(resolved, 1, "token-specific deferred cleanup recovered");
    let metrics = adapters.ownership_cleanup_metrics();
    assert!(metrics.deferred_recovered >= 1, "{metrics:?}");
    assert_eq!(metrics.deferred_pending, 0, "{metrics:?}");
    assert_eq!(
        adapters.durable_deferred_workspace_cleanup_count().unwrap(),
        0
    );
    let (owner, token, expires): (String, String, i64) = monitor
        .query_one(
            "SELECT owner, token, expires_at_ms FROM cluster_workspace_leases
             WHERE workspace_id = 'ws-cleanup-uncertain'",
            &[],
        )
        .map(|row| (row.get(0), row.get(1), row.get(2)))
        .unwrap();
    assert!(owner.is_empty());
    assert!(token.is_empty());
    assert_eq!(expires, 0);
    // A retry with nothing pending is a bounded no-op.
    assert_eq!(adapters.retry_deferred_ownership_cleanups().unwrap(), 0);
    monitor.batch_execute(TRUNCATE).unwrap();
}

#[test]
fn postgres_deferred_workspace_cleanup_survives_restart_and_retries() {
    let Some(url) = common::postgres_test_url() else {
        return;
    };
    reset_database(&url);
    let store = PostgresStore::open(&url).unwrap();
    let first = PostgresSharedAdapters::from_store(&store)
        .with_lease_ttl(Duration::from_secs(15))
        .with_post_commit_validation_delay(Duration::from_millis(400));
    let acquire = first.clone();
    let attempt = std::thread::spawn(move || {
        acquire.acquire("ws-deferred-restart", "node-a", Duration::from_millis(100))
    });
    let mut monitor = postgres::Client::connect(&url, postgres::NoTls).unwrap();
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        let count: i64 = monitor
            .query_one(
                "SELECT COUNT(*) FROM cluster_workspace_leases
                 WHERE workspace_id = 'ws-deferred-restart' AND owner = 'node-a'",
                &[],
            )
            .unwrap()
            .get(0);
        if count == 1 {
            break;
        }
        assert!(Instant::now() < deadline, "acquisition did not commit");
        std::thread::sleep(Duration::from_millis(5));
    }
    let lock = common::postgres_interleaving::DatabaseRowLock::hold(
        &url,
        "SELECT 1 FROM cluster_workspace_leases
         WHERE workspace_id = 'ws-deferred-restart' FOR UPDATE",
    );
    assert_eq!(
        attempt.join().unwrap().unwrap_err().kind(),
        io::ErrorKind::TimedOut
    );
    assert_eq!(first.durable_deferred_workspace_cleanup_count().unwrap(), 1);
    drop(first);
    lock.release();

    // A fresh adapter has no in-process queue entry but recovers the durable
    // deferred token-specific cleanup after restart.
    let restarted = PostgresSharedAdapters::from_store(&store);
    assert_eq!(restarted.deferred_workspace_cleanup_count(), 0);
    assert_eq!(
        restarted
            .durable_deferred_workspace_cleanup_count()
            .unwrap(),
        1
    );
    assert_eq!(restarted.retry_deferred_ownership_cleanups().unwrap(), 1);
    assert_eq!(
        restarted
            .durable_deferred_workspace_cleanup_count()
            .unwrap(),
        0
    );
    let metrics = restarted.ownership_cleanup_metrics();
    assert!(metrics.deferred_recovered >= 1, "{metrics:?}");
    assert_eq!(metrics.deferred_pending, 0, "{metrics:?}");
    let (owner, token, expires): (String, String, i64) = monitor
        .query_one(
            "SELECT owner, token, expires_at_ms FROM cluster_workspace_leases
             WHERE workspace_id = 'ws-deferred-restart'",
            &[],
        )
        .map(|row| (row.get(0), row.get(1), row.get(2)))
        .unwrap();
    assert!(owner.is_empty());
    assert!(token.is_empty());
    assert_eq!(expires, 0);
    monitor.batch_execute(TRUNCATE).unwrap();
}

#[test]
fn postgres_cluster_maintenance_recovers_deferred_and_prunes_publications() {
    let Some(url) = common::postgres_test_url() else {
        return;
    };
    reset_database(&url);
    let store = PostgresStore::open(&url).unwrap();
    let adapters = PostgresSharedAdapters::from_store(&store)
        .with_publication_retention(Duration::from_millis(10));
    let mut client = postgres::Client::connect(&url, postgres::NoTls).unwrap();
    client
        .batch_execute(
            "INSERT INTO cluster_workspace_leases
                (workspace_id, owner, token, expires_at_ms, revision)
             VALUES ('ws-maint', 'node-a', 'tok-maint', 9999999999999, 0);
             INSERT INTO cluster_deferred_ownership_cleanups
                (workspace_id, node_id, token, recorded_at_ms)
             VALUES ('ws-maint', 'node-a', 'tok-maint', 1);
             INSERT INTO cluster_event_publications
                (workspace_id, publication_id, seq, recorded_at_ms)
             VALUES ('ws-pub', 'expired', 1, 1);
             INSERT INTO cluster_event_publications
                (workspace_id, publication_id, seq, recorded_at_ms)
             VALUES ('ws-pending', 'pending', 1, 1);
             INSERT INTO cluster_publications (workspace_id, publication_id, event_json)
             VALUES ('ws-pending', 'pending', '{}');",
        )
        .unwrap();
    std::thread::sleep(Duration::from_millis(25));
    let report = adapters.run_cluster_maintenance(None).unwrap();
    assert_eq!(report.deferred_cleanups_resolved, 1);
    assert_eq!(report.publications_deleted, 1);
    assert!(!report.has_more);
    let (owner, token, expires): (String, String, i64) = client
        .query_one(
            "SELECT owner, token, expires_at_ms FROM cluster_workspace_leases
             WHERE workspace_id = 'ws-maint'",
            &[],
        )
        .map(|row| (row.get(0), row.get(1), row.get(2)))
        .unwrap();
    assert!(owner.is_empty());
    assert!(token.is_empty());
    assert_eq!(expires, 0);
    assert_eq!(
        adapters.durable_deferred_workspace_cleanup_count().unwrap(),
        0
    );
    let (expired_rows, pending_rows): (i64, i64) = client
        .query_one(
            "SELECT
                COUNT(*) FILTER (WHERE workspace_id = 'ws-pub')::bigint,
                COUNT(*) FILTER (WHERE workspace_id = 'ws-pending')::bigint
             FROM cluster_event_publications",
            &[],
        )
        .map(|row| (row.get(0), row.get(1)))
        .unwrap();
    assert_eq!(expired_rows, 0);
    assert_eq!(pending_rows, 1);
    let metrics = adapters.ownership_cleanup_metrics();
    assert!(metrics.deferred_recovered >= 1, "{metrics:?}");
    client.batch_execute(TRUNCATE).unwrap();
}

#[test]
fn postgres_worker_cleanup_is_bounded_under_row_contention() {
    let Some(url) = common::postgres_test_url() else {
        return;
    };
    reset_database(&url);
    let store = PostgresStore::open(&url).unwrap();
    let normal = PostgresSharedAdapters::from_store(&store);
    let delayed = PostgresSharedAdapters::from_store(&store)
        .with_post_commit_validation_delay(Duration::from_millis(800));
    let claimed = normal
        .claim("job-cleanup-lock", "worker-a", 0, 5_000)
        .unwrap()
        .expect("claim");

    let started = Instant::now();
    let delayed_thread = delayed.clone();
    let renewal = std::thread::spawn(move || {
        delayed_thread.renew_with_timeout(&claimed, 0, 5_000, Duration::from_millis(120))
    });
    let mut monitor = postgres::Client::connect(&url, postgres::NoTls).unwrap();
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        let revision: i64 = monitor
            .query_one(
                "SELECT renewal_revision FROM cluster_worker_leases WHERE job_id = $1",
                &[&"job-cleanup-lock"],
            )
            .unwrap()
            .get(0);
        if revision == 1 {
            break;
        }
        assert!(Instant::now() < deadline, "renewal did not commit");
        std::thread::sleep(Duration::from_millis(5));
    }
    // Hold the row lock while the delayed renewal reaches its deadline and
    // attempts cleanup. Cleanup must finish within its own bounded budget.
    let lock = common::postgres_interleaving::DatabaseRowLock::hold(
        &url,
        "SELECT 1 FROM cluster_worker_leases
         WHERE job_id = 'job-cleanup-lock' FOR UPDATE",
    );
    let result = renewal.join().unwrap();
    let elapsed = started.elapsed();
    assert_eq!(
        result.unwrap_err().kind(),
        io::ErrorKind::TimedOut,
        "delayed renewal must report its deadline"
    );
    let cleanup_bound = Duration::from_millis(
        ion_of_notes::cluster::OWNERSHIP_CLEANUP_LOCK_TIMEOUT_MS
            + ion_of_notes::cluster::OWNERSHIP_CLEANUP_STATEMENT_TIMEOUT_MS
            + 200,
    );
    assert!(
        elapsed < Duration::from_millis(800) + cleanup_bound,
        "bounded cleanup blocked beyond its budget: {elapsed:?}"
    );
    let metrics = delayed.ownership_cleanup_metrics();
    assert!(
        metrics.deferred >= 1 && metrics.failed >= 1,
        "deferred cleanup must be observable: {metrics:?}"
    );
    let (owner, revision): (String, i64) = monitor
        .query_one(
            "SELECT owner, renewal_revision FROM cluster_worker_leases
             WHERE job_id = 'job-cleanup-lock'",
            &[],
        )
        .map(|row| (row.get(0), row.get(1)))
        .unwrap();
    assert_eq!(owner, "worker-a", "lock prevented immediate cleanup");
    assert_eq!(revision, 1);
    lock.release();

    // A successful exact cleanup increments the cleared counter.
    let cleared_before = normal.ownership_cleanup_metrics().cleared;
    let second = normal
        .claim("job-cleanup-clear", "worker-a", 0, 5_000)
        .unwrap()
        .expect("claim");
    normal.release(&second).unwrap();
    assert_eq!(
        normal.ownership_cleanup_metrics().cleared,
        cleared_before + 1
    );
    assert!(normal.owner("job-cleanup-clear", 0).unwrap().is_none());
    monitor.batch_execute(TRUNCATE).unwrap();
}

#[test]
fn postgres_older_renewal_timeout_cannot_clear_newer_successful_renewal() {
    let Some(url) = common::postgres_test_url() else {
        return;
    };
    reset_database(&url);
    let store = PostgresStore::open(&url).unwrap();
    let normal = PostgresSharedAdapters::from_store(&store);
    let delayed = PostgresSharedAdapters::from_store(&store)
        .with_post_commit_validation_delay(Duration::from_millis(800));
    let claimed = normal
        .claim("job-overlapping-renewal", "worker-a", 0, 5_000)
        .unwrap()
        .expect("claim");
    let delayed_adapters = delayed.clone();
    let delayed_claim = claimed.clone();
    let earlier = std::thread::spawn(move || {
        delayed_adapters.renew_with_timeout(&delayed_claim, 0, 5_000, Duration::from_millis(120))
    });
    let mut monitor = postgres::Client::connect(&url, postgres::NoTls).unwrap();
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        let revision: i64 = monitor
            .query_one(
                "SELECT renewal_revision FROM cluster_worker_leases WHERE job_id = $1",
                &[&"job-overlapping-renewal"],
            )
            .unwrap()
            .get(0);
        if revision == 1 {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "earlier renewal did not commit revision 1"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    // The newer renewal commits within the same ownership generation while
    // the earlier renewal is still waiting on post-commit validation.
    let later = normal
        .renew(&claimed, 0, 5_000)
        .unwrap()
        .expect("newer renewal succeeds");
    assert_eq!(later.generation, claimed.generation);
    assert_eq!(later.renewal_revision, 2);
    let earlier = earlier.join().unwrap();
    let error = earlier.expect_err("earlier renewal exceeds its deadline");
    assert_eq!(error.kind(), io::ErrorKind::TimedOut);

    // The earlier renewal's compensating cleanup must not clear revision 2.
    let (owner, revision, expires): (String, i64, i64) = monitor
        .query_one(
            "SELECT owner, renewal_revision, expires_at_ms
             FROM cluster_worker_leases WHERE job_id = $1",
            &[&"job-overlapping-renewal"],
        )
        .map(|row| (row.get(0), row.get(1), row.get(2)))
        .unwrap();
    assert_eq!(owner, "worker-a");
    assert_eq!(revision, 2);
    let db_now: i64 = monitor
        .query_one(
            "SELECT (extract(epoch FROM clock_timestamp()) * 1000)::bigint",
            &[],
        )
        .unwrap()
        .get(0);
    assert!(
        expires > db_now,
        "newer renewal ownership must remain active: {expires} <= {db_now}"
    );
    assert_eq!(
        normal
            .owner("job-overlapping-renewal", 0)
            .unwrap()
            .as_deref(),
        Some("worker-a")
    );
    normal.release(&later).unwrap();
    assert!(
        normal
            .owner("job-overlapping-renewal", 0)
            .unwrap()
            .is_none()
    );
    monitor.batch_execute(TRUNCATE).unwrap();
}

#[test]
fn postgres_worker_renewal_advances_operation_identity_and_old_release_is_inert() {
    let Some(url) = common::postgres_test_url() else {
        return;
    };
    reset_database(&url);
    let store = PostgresStore::open(&url).unwrap();
    let adapters = PostgresSharedAdapters::from_store(&store);
    let claimed = adapters
        .claim("job-renewal-identity", "worker-a", 0, 5_000)
        .unwrap()
        .expect("claim");
    assert_eq!(claimed.renewal_revision, 0);
    let first = adapters
        .renew(&claimed, 0, 5_000)
        .unwrap()
        .expect("first renewal");
    assert_eq!(first.generation, claimed.generation);
    assert_eq!(first.renewal_revision, 1);
    let mut client = postgres::Client::connect(&url, postgres::NoTls).unwrap();
    let stored_revision: i64 = client
        .query_one(
            "SELECT renewal_revision FROM cluster_worker_leases WHERE job_id = $1",
            &[&"job-renewal-identity"],
        )
        .unwrap()
        .get(0);
    assert_eq!(stored_revision, 1);

    // Renewing again from either the original or the previous representation
    // advances the operation identity monotonically within one generation.
    let second = adapters
        .renew(&claimed, 0, 5_000)
        .unwrap()
        .expect("second renewal");
    assert_eq!(second.renewal_revision, 2);
    assert_eq!(second.generation, claimed.generation);

    // Older lease representations cannot release the newer renewal.
    adapters.release(&claimed).unwrap();
    assert_eq!(
        adapters
            .owner("job-renewal-identity", 0)
            .unwrap()
            .as_deref(),
        Some("worker-a")
    );
    adapters.release(&first).unwrap();
    assert_eq!(
        adapters
            .owner("job-renewal-identity", 0)
            .unwrap()
            .as_deref(),
        Some("worker-a")
    );
    adapters.release(&second).unwrap();
    assert!(adapters.owner("job-renewal-identity", 0).unwrap().is_none());

    // A new ownership generation starts at renewal revision zero.
    let reclaimed = adapters
        .claim("job-renewal-identity", "worker-b", 0, 5_000)
        .unwrap()
        .expect("reclaim");
    assert!(reclaimed.generation > claimed.generation);
    assert_eq!(reclaimed.renewal_revision, 0);
    adapters.release(&reclaimed).unwrap();
    client.batch_execute(TRUNCATE).unwrap();
}

#[test]
fn postgres_deadline_rejection_cleanup_and_contention_are_separately_observable() {
    let Some(url) = common::postgres_test_url() else {
        return;
    };
    reset_database(&url);
    let store = PostgresStore::open(&url).unwrap();
    let cleanup_bound = Duration::from_millis(
        ion_of_notes::cluster::OWNERSHIP_CLEANUP_LOCK_TIMEOUT_MS
            + ion_of_notes::cluster::OWNERSHIP_CLEANUP_STATEMENT_TIMEOUT_MS
            + 150,
    );
    let mut monitor = postgres::Client::connect(&url, postgres::NoTls).unwrap();

    // Property 1: late ownership is rejected, and property 2: when cleanup
    // can run it clears the exact row within the cleanup budget.
    let delayed = PostgresSharedAdapters::from_store(&store)
        .with_post_commit_validation_delay(Duration::from_millis(220));
    let started = Instant::now();
    let error = delayed
        .claim_with_timeout(
            "job-late-reject",
            "worker-a",
            0,
            5_000,
            Duration::from_millis(100),
        )
        .unwrap_err();
    let elapsed = started.elapsed();
    assert_eq!(error.kind(), io::ErrorKind::TimedOut);
    assert!(
        elapsed >= Duration::from_millis(200),
        "diagnostic validation delay must be observed: {elapsed:?}"
    );
    assert!(
        elapsed < Duration::from_millis(220) + cleanup_bound,
        "late rejection plus cleanup exceeded bounded completion: {elapsed:?}"
    );
    let metrics = delayed.ownership_cleanup_metrics();
    assert!(metrics.cleared >= 1, "{metrics:?}");
    assert_eq!(metrics.deferred, 0, "{metrics:?}");
    let (owner, expires): (String, i64) = monitor
        .query_one(
            "SELECT owner, expires_at_ms FROM cluster_worker_leases WHERE job_id = $1",
            &[&"job-late-reject"],
        )
        .map(|row| (row.get(0), row.get(1)))
        .unwrap();
    assert!(owner.is_empty());
    assert_eq!(expires, 0);

    // Property 3: under row contention the same late rejection completes
    // within the delay plus bounded cleanup attempt, records a deferred
    // outcome, and leaves the locked row for TTL/recovery rather than hanging.
    let normal = PostgresSharedAdapters::from_store(&store);
    let claimed = normal
        .claim("job-late-contention", "worker-a", 0, 5_000)
        .unwrap()
        .expect("claim");
    let delayed_renew = PostgresSharedAdapters::from_store(&store)
        .with_post_commit_validation_delay(Duration::from_millis(400));
    let started = Instant::now();
    let renewal_thread = delayed_renew.clone();
    let renewal_lease = claimed.clone();
    let renewal = std::thread::spawn(move || {
        renewal_thread.renew_with_timeout(&renewal_lease, 0, 5_000, Duration::from_millis(100))
    });
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        let revision: i64 = monitor
            .query_one(
                "SELECT renewal_revision FROM cluster_worker_leases WHERE job_id = $1",
                &[&"job-late-contention"],
            )
            .unwrap()
            .get(0);
        if revision == 1 {
            break;
        }
        assert!(Instant::now() < deadline, "renewal did not commit");
        std::thread::sleep(Duration::from_millis(5));
    }
    let lock = common::postgres_interleaving::DatabaseRowLock::hold(
        &url,
        "SELECT 1 FROM cluster_worker_leases
         WHERE job_id = 'job-late-contention' FOR UPDATE",
    );
    let error = renewal.join().unwrap().expect_err("late renewal must fail");
    let elapsed = started.elapsed();
    assert_eq!(error.kind(), io::ErrorKind::TimedOut);
    assert!(
        elapsed >= Duration::from_millis(380),
        "validation delay must be observed: {elapsed:?}"
    );
    assert!(
        elapsed < Duration::from_millis(400) + cleanup_bound,
        "contended late rejection exceeded delay plus cleanup budget: {elapsed:?}"
    );
    let metrics = delayed_renew.ownership_cleanup_metrics();
    assert!(metrics.deferred >= 1 && metrics.failed >= 1, "{metrics:?}");
    let (owner, revision): (String, i64) = monitor
        .query_one(
            "SELECT owner, renewal_revision FROM cluster_worker_leases
             WHERE job_id = 'job-late-contention'",
            &[],
        )
        .map(|row| (row.get(0), row.get(1)))
        .unwrap();
    assert_eq!(owner, "worker-a");
    assert_eq!(revision, 1);
    lock.release();
    monitor.batch_execute(TRUNCATE).unwrap();
}

#[test]
fn postgres_post_commit_ownership_validation_is_deadline_bounded_and_cleans_up() {
    let Some(url) = common::postgres_test_url() else {
        return;
    };
    reset_database(&url);
    let store = PostgresStore::open(&url).unwrap();
    let adapters =
        PostgresSharedAdapters::from_store(&store).with_lease_ttl(Duration::from_secs(5));
    let mut monitor = postgres::Client::connect(&url, postgres::NoTls).unwrap();

    // A delayed post-commit validation response consumes the caller budget;
    // acquisition must return TimedOut and clear the ownership row.
    let delayed = adapters
        .clone()
        .with_post_commit_validation_delay(Duration::from_millis(250));
    let started = Instant::now();
    let error = delayed
        .acquire(
            "ws-post-commit-timeout",
            "node-a",
            Duration::from_millis(120),
        )
        .unwrap_err();
    let elapsed = started.elapsed();
    assert_eq!(error.kind(), io::ErrorKind::TimedOut);
    assert!(
        elapsed >= Duration::from_millis(200),
        "post-commit delay must count against the acquisition deadline: {elapsed:?}"
    );
    let cleanup_bound = Duration::from_millis(
        ion_of_notes::cluster::OWNERSHIP_CLEANUP_LOCK_TIMEOUT_MS
            + ion_of_notes::cluster::OWNERSHIP_CLEANUP_STATEMENT_TIMEOUT_MS
            + 150,
    );
    assert!(
        elapsed < Duration::from_millis(250) + cleanup_bound,
        "post-commit completion exceeded delay plus bounded cleanup: {elapsed:?}"
    );
    let (owner, expires): (String, i64) = monitor
        .query_one(
            "SELECT owner, expires_at_ms FROM cluster_workspace_leases
             WHERE workspace_id = 'ws-post-commit-timeout'",
            &[],
        )
        .map(|row| (row.get(0), row.get(1)))
        .unwrap();
    assert!(
        owner.is_empty(),
        "timed-out acquisition left owner {owner:?}"
    );
    assert_eq!(expires, 0, "timed-out acquisition left a lease expiry");

    // The one-shot delay was consumed; a subsequent acquisition succeeds.
    let lease = delayed
        .acquire("ws-post-commit-timeout", "node-a", Duration::from_secs(1))
        .unwrap();
    adapters.commit_lease(&lease, 0).unwrap();
    drop(lease);

    // A delayed validation that observes an already-expired lease retries and
    // returns the fresh authoritative ownership instead of the expired one.
    let short = PostgresSharedAdapters::from_store(&store)
        .with_lease_ttl(Duration::from_millis(500))
        .with_post_commit_validation_delay(Duration::from_millis(650));
    let lease = short
        .acquire("ws-post-commit-ttl", "node-a", Duration::from_secs(3))
        .unwrap();
    let db_now: i64 = monitor
        .query_one(
            "SELECT (extract(epoch FROM clock_timestamp()) * 1000)::bigint",
            &[],
        )
        .unwrap()
        .get(0);
    let expires: i64 = monitor
        .query_one(
            "SELECT expires_at_ms FROM cluster_workspace_leases
             WHERE workspace_id = 'ws-post-commit-ttl'",
            &[],
        )
        .unwrap()
        .get(0);
    assert!(
        expires > db_now,
        "retried workspace lease must be fresh: expires {expires}, db now {db_now}"
    );
    short.commit_lease(&lease, 0).unwrap();
    drop(lease);

    // Worker claim validates expiry after commit inside its caller deadline
    // and clears ownership on failure.
    let delayed_worker = PostgresSharedAdapters::from_store(&store)
        .with_post_commit_validation_delay(Duration::from_millis(250));
    let started = Instant::now();
    let error = delayed_worker
        .claim_with_timeout(
            "job-post-commit",
            "worker-a",
            0,
            5_000,
            Duration::from_millis(120),
        )
        .unwrap_err();
    let elapsed = started.elapsed();
    assert_eq!(error.kind(), io::ErrorKind::TimedOut);
    let cleanup_bound = Duration::from_millis(
        ion_of_notes::cluster::OWNERSHIP_CLEANUP_LOCK_TIMEOUT_MS
            + ion_of_notes::cluster::OWNERSHIP_CLEANUP_STATEMENT_TIMEOUT_MS
            + 150,
    );
    assert!(elapsed >= Duration::from_millis(200), "{elapsed:?}");
    assert!(
        elapsed < Duration::from_millis(250) + cleanup_bound,
        "delayed completion exceeded validation delay plus bounded cleanup: {elapsed:?}"
    );
    let (owner, expires): (String, i64) = monitor
        .query_one(
            "SELECT owner, expires_at_ms FROM cluster_worker_leases
             WHERE job_id = 'job-post-commit'",
            &[],
        )
        .map(|row| (row.get(0), row.get(1)))
        .unwrap();
    assert!(owner.is_empty());
    assert_eq!(expires, 0);
    assert!(adapters.owner("job-post-commit", 0).unwrap().is_none());

    // Delayed renewal validation also respects its deadline and clears the
    // renewed ownership row instead of returning an unvalidated lease.
    let worker_lease = adapters
        .claim("job-renew-post-commit", "worker-a", 0, 5_000)
        .unwrap()
        .expect("claim before delayed renew");
    let delayed_renew = PostgresSharedAdapters::from_store(&store)
        .with_post_commit_validation_delay(Duration::from_millis(250));
    let error = delayed_renew
        .renew_with_timeout(&worker_lease, 0, 5_000, Duration::from_millis(120))
        .unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::TimedOut);
    let (owner, expires): (String, i64) = monitor
        .query_one(
            "SELECT owner, expires_at_ms FROM cluster_worker_leases
             WHERE job_id = 'job-renew-post-commit'",
            &[],
        )
        .map(|row| (row.get(0), row.get(1)))
        .unwrap();
    assert!(owner.is_empty());
    assert_eq!(expires, 0);
    assert!(
        adapters
            .owner("job-renew-post-commit", 0)
            .unwrap()
            .is_none()
    );

    // A delayed claim whose committed ownership has already expired returns
    // no lease and clears the row.
    let delayed_expire = PostgresSharedAdapters::from_store(&store)
        .with_post_commit_validation_delay(Duration::from_millis(350));
    let claim = delayed_expire
        .claim_with_timeout(
            "job-expire-post-commit",
            "worker-b",
            0,
            200,
            Duration::from_secs(3),
        )
        .unwrap();
    assert!(
        claim.is_none(),
        "delayed post-commit validation must reject an expired claim"
    );
    let (owner, expires): (String, i64) = monitor
        .query_one(
            "SELECT owner, expires_at_ms FROM cluster_worker_leases
             WHERE job_id = 'job-expire-post-commit'",
            &[],
        )
        .map(|row| (row.get(0), row.get(1)))
        .unwrap();
    assert!(owner.is_empty());
    assert_eq!(expires, 0);
    monitor.batch_execute(TRUNCATE).unwrap();
}

#[test]
fn postgres_worker_ownership_times_are_evaluated_after_row_lock_waits() {
    let Some(url) = common::postgres_test_url() else {
        return;
    };
    reset_database(&url);
    let store = PostgresStore::open(&url).unwrap();
    let adapters = PostgresSharedAdapters::from_store(&store);
    let first = adapters
        .claim("job-wait", "worker-1", 0, 500)
        .unwrap()
        .expect("initial claim");
    assert_eq!(first.generation, 1);

    let mut blocker = postgres::Client::connect(&url, postgres::NoTls).unwrap();
    let mut lock = blocker.transaction().unwrap();
    lock.query_one(
        "SELECT 1 FROM cluster_worker_leases WHERE job_id = $1 FOR UPDATE",
        &[&"job-wait"],
    )
    .unwrap();
    let renew_adapters = adapters.clone();
    let renew_lease = first.clone();
    let renewal = std::thread::spawn(move || renew_adapters.renew(&renew_lease, 0, 5_000));
    // Block renewal past the original 500 ms ownership period.
    std::thread::sleep(Duration::from_millis(700));
    lock.commit().unwrap();
    let renewed = renewal.join().unwrap().unwrap();
    assert!(
        renewed.is_none(),
        "renewal blocked past expiry must not revive ownership: {renewed:?}"
    );
    assert!(
        adapters.owner("job-wait", 0).unwrap().is_none(),
        "expired ownership must not remain active"
    );

    // A claim blocked past its requested lifetime evaluates fresh time after
    // the lock and returns a usable lease with a newer generation.
    let mut lock = blocker.transaction().unwrap();
    lock.query_one(
        "SELECT 1 FROM cluster_worker_leases WHERE job_id = $1 FOR UPDATE",
        &[&"job-wait"],
    )
    .unwrap();
    let claim_adapters = adapters.clone();
    let claim = std::thread::spawn(move || claim_adapters.claim("job-wait", "worker-2", 0, 500));
    std::thread::sleep(Duration::from_millis(700));
    lock.commit().unwrap();
    let second = claim
        .join()
        .unwrap()
        .unwrap()
        .expect("expired claim takeover succeeds");
    assert_eq!(second.owner, "worker-2");
    assert_eq!(second.generation, first.generation + 1);
    let db_now: i64 = blocker
        .query_one(
            "SELECT (extract(epoch FROM clock_timestamp()) * 1000)::bigint",
            &[],
        )
        .unwrap()
        .get(0);
    assert!(
        second.expires_at_ms as i64 > db_now,
        "claim returned an already-expired worker lease: {} <= {db_now}",
        second.expires_at_ms
    );
    assert!(
        second.expires_at_ms as i64 <= db_now + 700,
        "claim expiry must use fresh post-lock database time: {} vs {db_now}",
        second.expires_at_ms
    );
    assert_eq!(
        adapters.owner("job-wait", 0).unwrap().as_deref(),
        Some("worker-2")
    );

    // Renewal from the previous owner/generation is rejected after takeover.
    assert!(adapters.renew(&first, 0, 5_000).unwrap().is_none());
    adapters.release(&second).unwrap();
    let third = adapters
        .claim("job-wait", "worker-3", 0, 5_000)
        .unwrap()
        .expect("reclaim after release");
    assert!(third.generation > second.generation);
    assert!(adapters.renew(&second, 0, 5_000).unwrap().is_none());
    adapters.release(&second).unwrap();
    assert_eq!(
        adapters.owner("job-wait", 0).unwrap().as_deref(),
        Some("worker-3"),
        "delayed release from an old generation must be inert"
    );
    adapters.release(&third).unwrap();
    assert!(adapters.owner("job-wait", 0).unwrap().is_none());
}

#[test]
fn postgres_worker_claim_and_renew_survive_or_reject_delayed_ownership_writes() {
    let Some(url) = common::postgres_test_url() else {
        return;
    };
    reset_database(&url);
    let store = PostgresStore::open(&url).unwrap();
    let adapters = PostgresSharedAdapters::from_store(&store);
    let mut monitor = postgres::Client::connect(&url, postgres::NoTls).unwrap();

    // Delayed initial claim INSERT: expiry must be calculated when the write
    // executes, after the lock wait.
    let lock = common::postgres_interleaving::DatabaseRowLock::hold(
        &url,
        "LOCK TABLE cluster_worker_leases IN SHARE MODE",
    );
    let claim_adapters = adapters.clone();
    let claim =
        std::thread::spawn(move || claim_adapters.claim("job-delayed-claim", "worker-a", 0, 300));
    common::postgres_interleaving::wait_for_blocked_sessions(
        &url,
        1,
        "INSERT INTO cluster_worker_leases",
        Duration::from_secs(2),
    );
    std::thread::sleep(Duration::from_millis(400));
    lock.release();
    let claimed = claim
        .join()
        .unwrap()
        .expect("claim result")
        .expect("claim succeeds after lock release");
    let db_now: i64 = monitor
        .query_one(
            "SELECT (extract(epoch FROM clock_timestamp()) * 1000)::bigint",
            &[],
        )
        .unwrap()
        .get(0);
    assert!(
        claimed.expires_at_ms as i64 > db_now,
        "delayed claim returned expired ownership: {} <= {db_now}",
        claimed.expires_at_ms
    );
    assert_eq!(
        adapters.owner("job-delayed-claim", 0).unwrap().as_deref(),
        Some("worker-a")
    );
    adapters.release(&claimed).unwrap();

    // Delayed takeover UPDATE of a released row.
    let lock = common::postgres_interleaving::DatabaseRowLock::hold(
        &url,
        "LOCK TABLE cluster_worker_leases IN SHARE MODE",
    );
    let claim_adapters = adapters.clone();
    let claim =
        std::thread::spawn(move || claim_adapters.claim("job-delayed-claim", "worker-b", 0, 300));
    common::postgres_interleaving::wait_for_blocked_sessions(
        &url,
        1,
        "UPDATE cluster_worker_leases",
        Duration::from_secs(2),
    );
    std::thread::sleep(Duration::from_millis(400));
    lock.release();
    let reclaimed = claim
        .join()
        .unwrap()
        .expect("takeover result")
        .expect("takeover succeeds after lock release");
    let db_now: i64 = monitor
        .query_one(
            "SELECT (extract(epoch FROM clock_timestamp()) * 1000)::bigint",
            &[],
        )
        .unwrap()
        .get(0);
    assert!(
        reclaimed.expires_at_ms as i64 > db_now,
        "delayed takeover returned expired ownership: {} <= {db_now}",
        reclaimed.expires_at_ms
    );
    assert_eq!(
        adapters.owner("job-delayed-claim", 0).unwrap().as_deref(),
        Some("worker-b")
    );
    adapters.release(&reclaimed).unwrap();

    // Renewal validation must still hold when the UPDATE blocks after the
    // row-lock validation: ownership expiring during that wait cannot revive.
    let short = adapters
        .claim("job-delayed-renew", "worker-a", 0, 300)
        .unwrap()
        .expect("short ownership");
    let lock = common::postgres_interleaving::DatabaseRowLock::hold(
        &url,
        "LOCK TABLE cluster_worker_leases IN SHARE MODE",
    );
    let renew_adapters = adapters.clone();
    let renew_lease = short.clone();
    let renewal = std::thread::spawn(move || renew_adapters.renew(&renew_lease, 0, 5_000));
    common::postgres_interleaving::wait_for_blocked_sessions(
        &url,
        1,
        "UPDATE cluster_worker_leases",
        Duration::from_secs(2),
    );
    std::thread::sleep(Duration::from_millis(400));
    lock.release();
    let renewed = renewal.join().unwrap().unwrap();
    assert!(
        renewed.is_none(),
        "renewal blocked past expiry must not revive ownership: {renewed:?}"
    );
    assert!(
        adapters.owner("job-delayed-renew", 0).unwrap().is_none(),
        "expired delayed-renewal ownership must remain inactive"
    );
    // Another node can claim the expired job with a newer generation.
    let takeover = adapters
        .claim("job-delayed-renew", "worker-b", 0, 5_000)
        .unwrap()
        .expect("expired job takeover");
    assert!(takeover.generation > short.generation);
    assert!(adapters.renew(&short, 0, 5_000).unwrap().is_none());
    adapters.release(&takeover).unwrap();

    monitor.batch_execute(TRUNCATE).unwrap();
}

#[test]
fn postgres_prolonged_outage_recovers_maintenance_and_worker_ownership_when_configured() {
    use ion_of_notes::cluster::WorkerCoordinator;

    let Some(url) = common::postgres_test_url() else {
        return;
    };
    reset_database(&url);
    let mut monitor = postgres::Client::connect(&url, postgres::NoTls).unwrap();

    // Crash-state fixture: an expired workspace lease with a durable deferred
    // cleanup entry, a stale worker generation, an expired publication
    // identity and a protected pending publication.
    monitor
        .batch_execute(
            "INSERT INTO cluster_workspace_leases
                (workspace_id, owner, token, expires_at_ms, revision)
             VALUES ('ws-prolonged-outage', 'dead-node', 'dead-token', 1, 0);
             INSERT INTO cluster_deferred_ownership_cleanups
                (workspace_id, node_id, token, recorded_at_ms)
             VALUES ('ws-prolonged-outage', 'dead-node', 'dead-token', 1);
             INSERT INTO cluster_worker_leases
                (job_id, owner, generation, renewal_revision, expires_at_ms)
             VALUES ('job-prolonged-outage', 'dead-worker', 7, 4, 1);
             INSERT INTO cluster_event_publications
                (workspace_id, publication_id, seq, recorded_at_ms)
             VALUES ('ws-prolonged-outage', 'expired-publication', 1, 1);
             INSERT INTO cluster_publications
                (workspace_id, publication_id, event_json)
             VALUES ('ws-prolonged-outage', 'pending-publication', '{}');
             INSERT INTO cluster_event_publications
                (workspace_id, publication_id, seq, recorded_at_ms)
             VALUES ('ws-prolonged-outage', 'pending-publication', 2, 1);",
        )
        .unwrap();

    // Keep the outage longer than the configured lease TTL, then simulated
    // restart opens fresh adapters and runs one bounded maintenance slice.
    std::thread::sleep(Duration::from_millis(350));
    let restarted_store = PostgresStore::open(&url).unwrap();
    let restarted = PostgresSharedAdapters::from_store(&restarted_store)
        .with_lease_ttl(Duration::from_millis(250))
        .with_publication_retention(Duration::from_millis(100));
    let report = restarted.run_cluster_maintenance(None).unwrap();
    assert_eq!(report.deferred_cleanups_resolved, 1);
    assert!(report.publications_deleted >= 1);
    assert!(!report.has_more);

    let (owner, token, expires): (String, String, i64) = monitor
        .query_one(
            "SELECT owner, token, expires_at_ms FROM cluster_workspace_leases
             WHERE workspace_id = 'ws-prolonged-outage'",
            &[],
        )
        .map(|row| (row.get(0), row.get(1), row.get(2)))
        .unwrap();
    assert!(owner.is_empty() && token.is_empty() && expires == 0);
    let deferred: i64 = monitor
        .query_one(
            "SELECT COUNT(*) FROM cluster_deferred_ownership_cleanups
             WHERE workspace_id = 'ws-prolonged-outage'",
            &[],
        )
        .unwrap()
        .get(0);
    assert_eq!(deferred, 0);
    let (expired_ids, pending_ids): (i64, i64) = monitor
        .query_one(
            "SELECT
                COUNT(*) FILTER (WHERE publication_id = 'expired-publication')::bigint,
                COUNT(*) FILTER (WHERE publication_id = 'pending-publication')::bigint
             FROM cluster_event_publications WHERE workspace_id = 'ws-prolonged-outage'",
            &[],
        )
        .map(|row| (row.get(0), row.get(1)))
        .unwrap();
    assert_eq!((expired_ids, pending_ids), (0, 1));

    let stale_worker = ion_of_notes::cluster::JobLease {
        job_id: "job-prolonged-outage".into(),
        owner: "dead-worker".into(),
        generation: 7,
        renewal_revision: 4,
        expires_at_ms: 1,
    };
    assert!(
        restarted
            .owner("job-prolonged-outage", 0)
            .unwrap()
            .is_none()
    );
    let takeover = restarted
        .claim("job-prolonged-outage", "node-b", 0, 5_000)
        .unwrap()
        .expect("expired worker lease takeover");
    assert_eq!(takeover.generation, 8);
    assert_eq!(takeover.renewal_revision, 0);
    assert!(restarted.renew(&stale_worker, 0, 5_000).unwrap().is_none());
    restarted.release(&stale_worker).unwrap();
    assert_eq!(
        restarted
            .owner("job-prolonged-outage", 0)
            .unwrap()
            .as_deref(),
        Some("node-b")
    );
    restarted.release(&takeover).unwrap();

    let lease = restarted
        .acquire("ws-prolonged-outage", "node-b", Duration::from_secs(1))
        .unwrap();
    assert_eq!(lease.node_id(), "node-b");
    drop(lease);
    monitor.batch_execute(TRUNCATE).unwrap();
}
