//! PostgreSQL retention integration scenarios (spec 550).

use crate::common;
use crate::support::{TRUNCATE, access_event, reset_database};
use ion_of_notes::cluster::{ClusterEventBus, ClusterPublication, PostgresSharedAdapters};
use ion_of_notes::store::PostgresStore;
use std::time::{Duration, Instant};

#[test]
fn postgres_publish_prunes_only_bounded_expired_identity_batch_and_preserves_pending() {
    let Some(url) = common::postgres_test_url() else {
        return;
    };
    reset_database(&url);
    let store = PostgresStore::open(&url).unwrap();
    let adapters = PostgresSharedAdapters::from_store(&store)
        .with_publication_retention(Duration::from_millis(10));
    let workspace_id = "ws-bounded-publish";
    let mut client = postgres::Client::connect(&url, postgres::NoTls).unwrap();
    client
        .execute(
            "INSERT INTO cluster_event_publications
                (workspace_id, publication_id, seq, recorded_at_ms)
             SELECT $1, 'expired-' || lpad(series::text, 5, '0'), series, 1
             FROM generate_series(1, 3500) AS series",
            &[&workspace_id],
        )
        .unwrap();
    client
        .execute(
            "INSERT INTO cluster_event_publications
                (workspace_id, publication_id, seq, recorded_at_ms)
             VALUES ($1, 'pending-bounded', 4000, 1)",
            &[&workspace_id],
        )
        .unwrap();
    client
        .execute(
            "INSERT INTO cluster_publications (workspace_id, publication_id, event_json)
             VALUES ($1, $2, $3)",
            &[
                &workspace_id,
                &"pending-bounded",
                &serde_json::to_string(&access_event("node-a", "pending")).unwrap(),
            ],
        )
        .unwrap();
    std::thread::sleep(Duration::from_millis(25));
    assert_eq!(
        adapters
            .publish(workspace_id, access_event("node-a", "ordinary publish"))
            .unwrap(),
        1
    );
    let remaining_first: i64 = client
        .query_one(
            "SELECT COUNT(*) FROM cluster_event_publications
             WHERE workspace_id = $1 AND publication_id LIKE 'expired-%'",
            &[&workspace_id],
        )
        .unwrap()
        .get(0);
    let deleted_first = 3_500 - remaining_first;
    assert!(
        deleted_first > 0,
        "ordinary publication should prune some expired identities"
    );
    assert!(
        deleted_first <= 128,
        "ordinary publication deleted an unbounded backlog in one statement: {deleted_first}"
    );
    let pending: i64 = client
        .query_one(
            "SELECT COUNT(*) FROM cluster_event_publications
             WHERE workspace_id = $1 AND publication_id = 'pending-bounded'",
            &[&workspace_id],
        )
        .unwrap()
        .get(0);
    assert_eq!(pending, 1, "pending publication identity must be protected");

    assert_eq!(
        adapters
            .publish(workspace_id, access_event("node-a", "second publish"))
            .unwrap(),
        2
    );
    let remaining_second: i64 = client
        .query_one(
            "SELECT COUNT(*) FROM cluster_event_publications
             WHERE workspace_id = $1 AND publication_id LIKE 'expired-%'",
            &[&workspace_id],
        )
        .unwrap()
        .get(0);
    let deleted_second = remaining_first - remaining_second;
    assert!(deleted_second > 0);
    assert!(
        deleted_second <= 128,
        "second publish must also stay bounded: {deleted_second}"
    );
    let pending: i64 = client
        .query_one(
            "SELECT COUNT(*) FROM cluster_event_publications
             WHERE workspace_id = $1 AND publication_id = 'pending-bounded'",
            &[&workspace_id],
        )
        .unwrap()
        .get(0);
    assert_eq!(pending, 1);
    client.batch_execute(TRUNCATE).unwrap();
}

#[test]
fn postgres_publication_identity_retention_is_bounded_and_protects_pending() {
    let Some(url) = common::postgres_test_url() else {
        return;
    };
    reset_database(&url);
    let store = PostgresStore::open(&url).unwrap();
    let adapters = PostgresSharedAdapters::from_store(&store)
        .with_event_capacity(1)
        .with_publication_retention(Duration::from_millis(30));
    let record = |id: &str| ClusterPublication {
        id: id.into(),
        event: access_event("node-a", id),
    };
    assert_eq!(
        adapters
            .publish_record("ws-retain", &record("pending"))
            .unwrap(),
        1
    );
    let mut client = postgres::Client::connect(&url, postgres::NoTls).unwrap();
    client
        .execute(
            "INSERT INTO cluster_publications (workspace_id, publication_id, event_json)
             VALUES ($1, $2, $3)",
            &[
                &"ws-retain",
                &"pending",
                &serde_json::to_string(&record("pending").event).unwrap(),
            ],
        )
        .unwrap();
    assert_eq!(
        adapters
            .publish_record("ws-retain", &record("expired"))
            .unwrap(),
        2
    );
    std::thread::sleep(Duration::from_millis(60));
    assert_eq!(
        adapters
            .publish_record("ws-retain", &record("fresh"))
            .unwrap(),
        3
    );
    let identities: Vec<String> = client
        .query(
            "SELECT publication_id FROM cluster_event_publications
             WHERE workspace_id = $1 ORDER BY seq",
            &[&"ws-retain"],
        )
        .unwrap()
        .into_iter()
        .map(|row| row.get(0))
        .collect();
    assert_eq!(
        identities,
        vec!["pending".to_string(), "fresh".to_string()],
        "expired identity pruned; pending publication identity retained"
    );
    client
        .execute(
            "DELETE FROM cluster_publications WHERE workspace_id = $1 AND publication_id = $2",
            &[&"ws-retain", &"pending"],
        )
        .unwrap();
    std::thread::sleep(Duration::from_millis(60));
    assert_eq!(
        adapters
            .publish_record("ws-retain", &record("fresh2"))
            .unwrap(),
        4
    );
    let identities: Vec<String> = client
        .query(
            "SELECT publication_id FROM cluster_event_publications
             WHERE workspace_id = $1 ORDER BY seq",
            &[&"ws-retain"],
        )
        .unwrap()
        .into_iter()
        .map(|row| row.get(0))
        .collect();
    assert_eq!(
        identities,
        vec!["fresh2".to_string()],
        "acknowledged identities expire after the retention horizon"
    );
    assert_eq!(
        adapters
            .publish_record("ws-retain", &record("manual-old"))
            .unwrap(),
        5
    );
    std::thread::sleep(Duration::from_millis(60));
    let swept = adapters.prune_expired_publications("ws-retain").unwrap();
    assert!(
        swept >= 1,
        "startup/maintenance sweep must prune dormant expired identities"
    );
    let remaining: i64 = client
        .query_one(
            "SELECT COUNT(*) FROM cluster_event_publications WHERE workspace_id = $1",
            &[&"ws-retain"],
        )
        .unwrap()
        .get(0);
    assert_eq!(remaining, 0);
    client.batch_execute(TRUNCATE).unwrap();
}

#[test]
fn postgres_maintenance_prune_commits_independent_batches_and_honors_budget() {
    let Some(url) = common::postgres_test_url() else {
        return;
    };
    reset_database(&url);
    let store = PostgresStore::open(&url).unwrap();
    let adapters = PostgresSharedAdapters::from_store(&store)
        .with_publication_retention(Duration::from_millis(10));
    let mut client = postgres::Client::connect(&url, postgres::NoTls).unwrap();
    let workspace_id = "ws-prune-batches";
    client
        .execute(
            "INSERT INTO cluster_event_publications
                (workspace_id, publication_id, seq, recorded_at_ms)
             SELECT $1, 'first-' || lpad(series::text, 4, '0'), series, 1
             FROM generate_series(1, 1000) AS series",
            &[&workspace_id],
        )
        .unwrap();
    client
        .execute(
            "INSERT INTO cluster_event_publications
                (workspace_id, publication_id, seq, recorded_at_ms)
             SELECT $1, 'second-' || lpad(series::text, 4, '0'), 1000 + series, 2
             FROM generate_series(1, 500) AS series",
            &[&workspace_id],
        )
        .unwrap();
    client
        .execute(
            "INSERT INTO cluster_event_publications
                (workspace_id, publication_id, seq, recorded_at_ms)
             VALUES ($1, 'pending-batch', 2000, 3)",
            &[&workspace_id],
        )
        .unwrap();
    client
        .execute(
            "INSERT INTO cluster_publications (workspace_id, publication_id, event_json)
             VALUES ($1, $2, $3)",
            &[
                &workspace_id,
                &"pending-batch",
                &serde_json::to_string(&access_event("node-a", "pending")).unwrap(),
            ],
        )
        .unwrap();

    // Lock one row in the second batch. The first batch must commit and become
    // visible while the second batch waits on this row lock.
    let lock = common::postgres_interleaving::DatabaseRowLock::hold(
        &url,
        "SELECT 1 FROM cluster_event_publications
         WHERE workspace_id = 'ws-prune-batches'
           AND publication_id = 'second-0001' FOR UPDATE",
    );
    let prune_adapters = adapters.clone();
    let workspace = workspace_id.to_string();
    let handle = std::thread::spawn(move || prune_adapters.prune_expired_publications(&workspace));
    common::postgres_interleaving::wait_for_blocked_sessions(
        &url,
        1,
        "DELETE FROM cluster_event_publications",
        Duration::from_secs(3),
    );
    let first_remaining: i64 = client
        .query_one(
            "SELECT COUNT(*) FROM cluster_event_publications
             WHERE workspace_id = $1 AND publication_id LIKE 'first-%'",
            &[&workspace_id],
        )
        .unwrap()
        .get(0);
    assert_eq!(
        first_remaining, 0,
        "first batch must commit independently before the blocked second batch"
    );
    let second_remaining: i64 = client
        .query_one(
            "SELECT COUNT(*) FROM cluster_event_publications
             WHERE workspace_id = $1 AND publication_id LIKE 'second-%'",
            &[&workspace_id],
        )
        .unwrap()
        .get(0);
    assert_eq!(second_remaining, 500);
    let pending: i64 = client
        .query_one(
            "SELECT COUNT(*) FROM cluster_event_publications
             WHERE workspace_id = $1 AND publication_id = 'pending-batch'",
            &[&workspace_id],
        )
        .unwrap()
        .get(0);
    assert_eq!(pending, 1);
    lock.release();
    let swept = handle.join().unwrap().expect("prune completes");
    assert_eq!(swept, 1_500);
    let expired: i64 = client
        .query_one(
            "SELECT COUNT(*) FROM cluster_event_publications
             WHERE workspace_id = $1 AND publication_id <> 'pending-batch'",
            &[&workspace_id],
        )
        .unwrap()
        .get(0);
    assert_eq!(expired, 0);
    let pending: i64 = client
        .query_one(
            "SELECT COUNT(*) FROM cluster_event_publications
             WHERE workspace_id = $1 AND publication_id = 'pending-batch'",
            &[&workspace_id],
        )
        .unwrap()
        .get(0);
    assert_eq!(pending, 1);

    // Admin budget bounds one workspace sweep and resumes on the next call.
    let budget_workspace = "ws-prune-budget";
    client
        .execute(
            "INSERT INTO cluster_event_publications
                (workspace_id, publication_id, seq, recorded_at_ms)
             SELECT $1, 'budget-' || lpad(series::text, 4, '0'), series, 1
             FROM generate_series(1, 300) AS series",
            &[&budget_workspace],
        )
        .unwrap();
    client
        .execute(
            "INSERT INTO cluster_event_publications
                (workspace_id, publication_id, seq, recorded_at_ms)
             VALUES ($1, 'budget-pending', 400, 1)",
            &[&budget_workspace],
        )
        .unwrap();
    client
        .execute(
            "INSERT INTO cluster_publications (workspace_id, publication_id, event_json)
             VALUES ($1, $2, $3)",
            &[
                &budget_workspace,
                &"budget-pending",
                &serde_json::to_string(&access_event("node-a", "budget pending")).unwrap(),
            ],
        )
        .unwrap();
    std::thread::sleep(Duration::from_millis(25));
    assert_eq!(
        adapters
            .prune_expired_publications_with_budget(budget_workspace, 120)
            .unwrap(),
        120
    );
    assert_eq!(
        adapters
            .prune_expired_publications_with_budget(budget_workspace, 100)
            .unwrap(),
        100
    );
    assert_eq!(
        adapters
            .prune_expired_publications_with_budget(budget_workspace, 0)
            .unwrap(),
        0
    );
    let remaining: i64 = client
        .query_one(
            "SELECT COUNT(*) FROM cluster_event_publications
             WHERE workspace_id = $1 AND publication_id LIKE 'budget-%'
               AND publication_id <> 'budget-pending'",
            &[&budget_workspace],
        )
        .unwrap()
        .get(0);
    assert_eq!(remaining, 80);
    assert_eq!(
        adapters
            .prune_expired_publications_with_budget(budget_workspace, 1_000)
            .unwrap(),
        80
    );
    let pending: i64 = client
        .query_one(
            "SELECT COUNT(*) FROM cluster_event_publications
             WHERE workspace_id = $1 AND publication_id = 'budget-pending'",
            &[&budget_workspace],
        )
        .unwrap()
        .get(0);
    assert_eq!(pending, 1);
    assert_eq!(
        adapters
            .prune_expired_publications_with_budget(budget_workspace, 100)
            .unwrap(),
        0
    );

    // The all-workspaces maintenance sweep shares one admin budget across
    // workspaces and continues on a later invocation.
    for workspace in ["ws-all-a", "ws-all-b"] {
        client
            .execute(
                "INSERT INTO cluster_event_publications
                    (workspace_id, publication_id, seq, recorded_at_ms)
                 SELECT $1, 'all-' || series, series, 1
                 FROM generate_series(1, 5) AS series",
                &[&workspace],
            )
            .unwrap();
    }
    let first_all = adapters
        .prune_expired_publications_all_with_budget(7)
        .unwrap();
    assert_eq!(first_all, 7);
    let second_all = adapters
        .prune_expired_publications_all_with_budget(100)
        .unwrap();
    assert_eq!(second_all, 3);
    assert_eq!(adapters.prune_expired_publications_all().unwrap(), 0);
    client.batch_execute(TRUNCATE).unwrap();
}

#[test]
fn postgres_maintenance_fairness_restartable_progress_and_startup_contention() {
    use ion_of_notes::cluster::PublicationMaintenanceBudget;

    let Some(url) = common::postgres_test_url() else {
        return;
    };
    reset_database(&url);
    let store = PostgresStore::open(&url).unwrap();
    let adapters = PostgresSharedAdapters::from_store(&store)
        .with_publication_retention(Duration::from_secs(10));
    let mut client = postgres::Client::connect(&url, postgres::NoTls).unwrap();

    // Thousands of workspaces without eligible expired identities are never
    // loaded or scanned.
    client
        .execute(
            "INSERT INTO cluster_event_publications
                (workspace_id, publication_id, seq, recorded_at_ms)
             SELECT 'fresh-' || lpad(series::text, 5, '0'), 'id', 1,
                    (extract(epoch FROM clock_timestamp()) * 1000)::bigint
             FROM generate_series(1, 2000) AS series",
            &[],
        )
        .unwrap();
    let empty = adapters
        .prune_expired_publications_all_budgeted(
            PublicationMaintenanceBudget::new(100).with_max_workspaces(10),
        )
        .unwrap();
    assert_eq!(empty.scanned_workspaces, 0);
    assert_eq!(empty.deleted_rows, 0);
    assert!(!empty.has_more);

    // A large protected pending population is excluded by discovery.
    client
        .execute(
            "INSERT INTO cluster_event_publications
                (workspace_id, publication_id, seq, recorded_at_ms)
             SELECT 'protected-' || lpad(series::text, 5, '0'), 'pending', 1, 1
             FROM generate_series(1, 1000) AS series",
            &[],
        )
        .unwrap();
    client
        .execute(
            "INSERT INTO cluster_publications (workspace_id, publication_id, event_json)
             SELECT 'protected-' || lpad(series::text, 5, '0'), 'pending', '{}'
             FROM generate_series(1, 1000) AS series",
            &[],
        )
        .unwrap();
    let protected = adapters
        .prune_expired_publications_all_budgeted(
            PublicationMaintenanceBudget::new(100).with_max_workspaces(10),
        )
        .unwrap();
    assert_eq!(protected.scanned_workspaces, 0);
    assert_eq!(protected.deleted_rows, 0);
    let protected_rows: i64 = client
        .query_one(
            "SELECT COUNT(*) FROM cluster_event_publications
             WHERE workspace_id LIKE 'protected-%'",
            &[],
        )
        .unwrap()
        .get(0);
    assert_eq!(protected_rows, 1_000);

    // A heavily backlogged workspace plus small workspaces makes eventual
    // progress across resumable invocations.
    client
        .execute(
            "INSERT INTO cluster_event_publications
                (workspace_id, publication_id, seq, recorded_at_ms)
             SELECT $1, 'expired-' || series, series, 1
             FROM generate_series(1, 7) AS series",
            &[&"ws-backlog"],
        )
        .unwrap();
    for workspace in ["ws-s1", "ws-s2"] {
        client
            .execute(
                "INSERT INTO cluster_event_publications
                    (workspace_id, publication_id, seq, recorded_at_ms)
                 SELECT $1, 'expired-' || series, series, 1
                 FROM generate_series(1, 2) AS series",
                &[&workspace],
            )
            .unwrap();
    }
    let budget = || PublicationMaintenanceBudget::new(3).with_max_workspaces(10);
    let first = adapters
        .prune_expired_publications_all_budgeted_from(None, budget())
        .unwrap();
    assert_eq!(first.deleted_rows, 3);
    assert_eq!(first.scanned_workspaces, 1);
    assert!(first.has_more);
    assert_eq!(first.next_cursor, None);
    let second = adapters
        .prune_expired_publications_all_budgeted_from(first.next_cursor.as_deref(), budget())
        .unwrap();
    assert_eq!(second.deleted_rows, 3);
    assert!(second.has_more);
    let third = adapters
        .prune_expired_publications_all_budgeted_from(second.next_cursor.as_deref(), budget())
        .unwrap();
    assert_eq!(third.deleted_rows, 3);
    assert_eq!(third.scanned_workspaces, 2);
    assert!(third.has_more);
    assert_eq!(third.next_cursor.as_deref(), Some("ws-backlog"));
    let fourth = adapters
        .prune_expired_publications_all_budgeted_from(third.next_cursor.as_deref(), budget())
        .unwrap();
    assert_eq!(fourth.deleted_rows, 2);
    assert!(!fourth.has_more);
    assert_eq!(fourth.next_cursor, None);
    let expired_remaining: i64 = client
        .query_one(
            "SELECT COUNT(*) FROM cluster_event_publications
             WHERE workspace_id LIKE 'ws-%' AND publication_id LIKE 'expired-%'",
            &[],
        )
        .unwrap()
        .get(0);
    assert_eq!(expired_remaining, 0);

    // Startup-style maintenance under table contention is bounded by its
    // deadline and resumes once contention clears.
    client
        .execute(
            "INSERT INTO cluster_event_publications
                (workspace_id, publication_id, seq, recorded_at_ms)
             SELECT $1, 'expired-' || series, series, 1
             FROM generate_series(1, 2) AS series",
            &[&"ws-contention"],
        )
        .unwrap();
    let lock = common::postgres_interleaving::DatabaseRowLock::hold(
        &url,
        "LOCK TABLE cluster_event_publications IN ACCESS EXCLUSIVE MODE",
    );
    let started = Instant::now();
    let contended = adapters
        .prune_expired_publications_all_budgeted(
            PublicationMaintenanceBudget::new(100)
                .with_max_workspaces(10)
                .with_time_budget(Duration::from_millis(150)),
        )
        .unwrap();
    let elapsed = started.elapsed();
    assert!(
        elapsed < Duration::from_millis(900),
        "bounded maintenance exceeded deadline under contention: {elapsed:?}"
    );
    assert_eq!(contended.deleted_rows, 0);
    assert!(contended.has_more);
    lock.release();
    let resumed = adapters
        .prune_expired_publications_all_budgeted(
            PublicationMaintenanceBudget::new(100).with_max_workspaces(10),
        )
        .unwrap();
    assert_eq!(resumed.deleted_rows, 2);
    client.batch_execute(TRUNCATE).unwrap();
}

#[test]
fn postgres_publication_maintenance_honors_independent_workspace_batch_and_time_budgets() {
    use ion_of_notes::cluster::PublicationMaintenanceBudget;

    let Some(url) = common::postgres_test_url() else {
        return;
    };
    reset_database(&url);
    let store = PostgresStore::open(&url).unwrap();
    let adapters = PostgresSharedAdapters::from_store(&store)
        .with_publication_retention(Duration::from_secs(10));
    let mut client = postgres::Client::connect(&url, postgres::NoTls).unwrap();
    for workspace in ["ws-a", "ws-b", "ws-c"] {
        client
            .execute(
                "INSERT INTO cluster_event_publications
                    (workspace_id, publication_id, seq, recorded_at_ms)
                 SELECT $1, 'expired-' || series, series, 1
                 FROM generate_series(1, 4) AS series",
                &[&workspace],
            )
            .unwrap();
    }

    // Workspace discovery/scanning is independently bounded.
    let workspace_limited = adapters
        .prune_expired_publications_all_budgeted(
            PublicationMaintenanceBudget::new(100).with_max_workspaces(1),
        )
        .unwrap();
    assert_eq!(workspace_limited.scanned_workspaces, 1);
    assert_eq!(workspace_limited.deleted_rows, 4);
    assert!(workspace_limited.has_more);
    assert_eq!(workspace_limited.next_cursor.as_deref(), Some("ws-a"));
    let remaining = |client: &mut postgres::Client, workspace: &str| -> i64 {
        client
            .query_one(
                "SELECT COUNT(*) FROM cluster_event_publications WHERE workspace_id = $1",
                &[&workspace],
            )
            .unwrap()
            .get(0)
    };
    assert_eq!(remaining(&mut client, "ws-a"), 0);
    assert_eq!(remaining(&mut client, "ws-b"), 4);
    assert_eq!(remaining(&mut client, "ws-c"), 4);

    // A single committed batch is allowed across all workspaces.
    let batch_limited = adapters
        .prune_expired_publications_all_budgeted(
            PublicationMaintenanceBudget::new(100)
                .with_max_workspaces(10)
                .with_max_batches(1),
        )
        .unwrap();
    assert_eq!(batch_limited.deleted_rows, 4);
    assert_eq!(batch_limited.scanned_workspaces, 1);
    assert!(batch_limited.has_more);
    assert_eq!(remaining(&mut client, "ws-b"), 0);
    assert_eq!(remaining(&mut client, "ws-c"), 4);

    let finished = adapters
        .prune_expired_publications_all_budgeted(
            PublicationMaintenanceBudget::new(100)
                .with_max_workspaces(10)
                .with_max_batches(10),
        )
        .unwrap();
    assert_eq!(finished.deleted_rows, 4);
    assert!(!finished.has_more);
    assert_eq!(remaining(&mut client, "ws-c"), 0);

    // Per-workspace budgets honor row, zero-batch and deadline limits.
    client
        .execute(
            "INSERT INTO cluster_event_publications
                (workspace_id, publication_id, seq, recorded_at_ms)
             SELECT $1, 'expired-' || series, series, 1
             FROM generate_series(1, 4) AS series",
            &[&"ws-d"],
        )
        .unwrap();
    let row_limited = adapters
        .prune_expired_publications_with_limits("ws-d", PublicationMaintenanceBudget::new(2))
        .unwrap();
    assert_eq!(row_limited, 2);
    assert_eq!(remaining(&mut client, "ws-d"), 2);
    assert_eq!(
        adapters
            .prune_expired_publications_with_limits(
                "ws-d",
                PublicationMaintenanceBudget::new(100).with_max_batches(0)
            )
            .unwrap(),
        0
    );
    assert_eq!(
        adapters
            .prune_expired_publications_with_limits(
                "ws-d",
                PublicationMaintenanceBudget::new(100).with_time_budget(Duration::ZERO)
            )
            .unwrap(),
        0
    );
    assert_eq!(
        adapters
            .prune_expired_publications_with_limits(
                "ws-d",
                PublicationMaintenanceBudget::new(100).with_max_workspaces(0)
            )
            .unwrap(),
        0
    );
    assert_eq!(remaining(&mut client, "ws-d"), 2);
    assert_eq!(
        adapters
            .prune_expired_publications_with_limits("ws-d", PublicationMaintenanceBudget::new(100))
            .unwrap(),
        2
    );
    client.batch_execute(TRUNCATE).unwrap();
}

#[test]
fn postgres_publication_maintenance_discovers_eligible_workspaces_in_resumable_pages() {
    let Some(url) = common::postgres_test_url() else {
        return;
    };
    reset_database(&url);
    let store = PostgresStore::open(&url).unwrap();
    let adapters = PostgresSharedAdapters::from_store(&store)
        .with_publication_retention(Duration::from_secs(10));
    let mut client = postgres::Client::connect(&url, postgres::NoTls).unwrap();
    for (workspace, count) in [("ws-c", 2), ("ws-a", 1), ("ws-b", 1)] {
        client
            .execute(
                "INSERT INTO cluster_event_publications
                    (workspace_id, publication_id, seq, recorded_at_ms)
                 SELECT $1, 'expired-' || series, series, 1
                 FROM generate_series(1, $2) AS series",
                &[&workspace, &(count as i32)],
            )
            .unwrap();
    }
    // A fresh identity is not eligible; a pending expired identity is
    // protected and its workspace is not selected for cleanup.
    client
        .execute(
            "INSERT INTO cluster_event_publications
                (workspace_id, publication_id, seq, recorded_at_ms)
             VALUES ($1, 'fresh', 1,
                (extract(epoch FROM clock_timestamp()) * 1000)::bigint)",
            &[&"ws-fresh"],
        )
        .unwrap();
    client
        .execute(
            "INSERT INTO cluster_event_publications
                (workspace_id, publication_id, seq, recorded_at_ms)
             VALUES ($1, 'pending', 1, 1)",
            &[&"ws-pending"],
        )
        .unwrap();
    client
        .execute(
            "INSERT INTO cluster_publications (workspace_id, publication_id, event_json)
             VALUES ($1, $2, $3)",
            &[
                &"ws-pending",
                &"pending",
                &serde_json::to_string(&access_event("node-a", "pending")).unwrap(),
            ],
        )
        .unwrap();
    std::thread::sleep(Duration::from_millis(25));

    let first = adapters
        .prune_expired_publications_page(None, 1, 100)
        .unwrap();
    assert_eq!(first.scanned_workspaces, 1);
    assert_eq!(first.deleted_rows, 1);
    assert_eq!(first.next_cursor.as_deref(), Some("ws-a"));
    assert!(first.has_more);
    let second = adapters
        .prune_expired_publications_page(first.next_cursor.as_deref(), 1, 100)
        .unwrap();
    assert_eq!(second.scanned_workspaces, 1);
    assert_eq!(second.deleted_rows, 1);
    assert_eq!(second.next_cursor.as_deref(), Some("ws-b"));
    assert!(second.has_more);
    let third = adapters
        .prune_expired_publications_page(second.next_cursor.as_deref(), 1, 100)
        .unwrap();
    assert_eq!(third.scanned_workspaces, 1);
    assert_eq!(third.deleted_rows, 2);
    assert_eq!(third.next_cursor, None);
    assert!(!third.has_more);
    let none = adapters
        .prune_expired_publications_page(None, 10, 100)
        .unwrap();
    assert_eq!(none.scanned_workspaces, 0);
    assert_eq!(none.deleted_rows, 0);
    assert!(!none.has_more);
    for workspace in ["ws-a", "ws-b", "ws-c"] {
        let remaining: i64 = client
            .query_one(
                "SELECT COUNT(*) FROM cluster_event_publications WHERE workspace_id = $1",
                &[&workspace],
            )
            .unwrap()
            .get(0);
        assert_eq!(remaining, 0, "{workspace} should be fully pruned");
    }
    for workspace in ["ws-fresh", "ws-pending"] {
        let remaining: i64 = client
            .query_one(
                "SELECT COUNT(*) FROM cluster_event_publications WHERE workspace_id = $1",
                &[&workspace],
            )
            .unwrap()
            .get(0);
        assert_eq!(remaining, 1, "{workspace} must not be eligible");
    }

    // A workspace backlog larger than the row budget stays resumable without
    // advancing the cursor past unfinished work.
    client
        .execute(
            "INSERT INTO cluster_event_publications
                (workspace_id, publication_id, seq, recorded_at_ms)
             SELECT $1, 'backlog-' || series, series, 1
             FROM generate_series(1, 3) AS series",
            &[&"ws-backlog"],
        )
        .unwrap();
    std::thread::sleep(Duration::from_millis(25));
    let partial = adapters
        .prune_expired_publications_page(None, 10, 2)
        .unwrap();
    assert_eq!(partial.deleted_rows, 2);
    assert_eq!(partial.scanned_workspaces, 1);
    assert!(partial.has_more);
    assert_eq!(partial.next_cursor, None);
    let rest: i64 = client
        .query_one(
            "SELECT COUNT(*) FROM cluster_event_publications WHERE workspace_id = 'ws-backlog'",
            &[],
        )
        .unwrap()
        .get(0);
    assert_eq!(rest, 1);
    let resumed = adapters
        .prune_expired_publications_page(partial.next_cursor.as_deref(), 10, 2)
        .unwrap();
    assert_eq!(resumed.deleted_rows, 1);
    assert!(!resumed.has_more);
    client.batch_execute(TRUNCATE).unwrap();
}

#[test]
fn postgres_publication_retention_index_and_batched_prune_preserve_pending() {
    let Some(url) = common::postgres_test_url() else {
        return;
    };
    reset_database(&url);
    let store = PostgresStore::open(&url).unwrap();
    let adapters = PostgresSharedAdapters::from_store(&store)
        .with_publication_retention(Duration::from_millis(10));
    let mut client = postgres::Client::connect(&url, postgres::NoTls).unwrap();
    let workspace_id = "ws-retention-index";
    client
        .execute(
            "INSERT INTO cluster_event_publications
                (workspace_id, publication_id, seq, recorded_at_ms)
             SELECT $1, 'expired-' || series, series, 1
             FROM generate_series(1, 1500) AS series",
            &[&workspace_id],
        )
        .unwrap();
    client
        .execute(
            "INSERT INTO cluster_event_publications
                (workspace_id, publication_id, seq, recorded_at_ms)
             VALUES ($1, 'pending', 2000, 1)",
            &[&workspace_id],
        )
        .unwrap();
    client
        .execute(
            "INSERT INTO cluster_publications (workspace_id, publication_id, event_json)
             VALUES ($1, $2, $3)",
            &[
                &workspace_id,
                &"pending",
                &serde_json::to_string(&access_event("node-a", "pending")).unwrap(),
            ],
        )
        .unwrap();
    let index_count: i64 = client
        .query_one(
            "SELECT COUNT(*) FROM pg_indexes
             WHERE indexname = 'cluster_event_publications_retention'",
            &[],
        )
        .unwrap()
        .get(0);
    assert_eq!(
        index_count, 1,
        "schema must provide the retention-oriented identity index"
    );
    // The cleanup lookup can use the retention index rather than scanning the
    // workspace's full identity history.
    client
        .batch_execute("ANALYZE cluster_event_publications; SET enable_seqscan = off")
        .unwrap();
    let plan: String = client
        .query(
            "EXPLAIN (FORMAT TEXT)
             SELECT publication_id FROM cluster_event_publications p
             WHERE p.workspace_id = $1
               AND p.recorded_at_ms < $2
               AND NOT EXISTS (
                   SELECT 1 FROM cluster_publications c
                   WHERE c.workspace_id = p.workspace_id
                     AND c.publication_id = p.publication_id
               )",
            &[&workspace_id, &2i64],
        )
        .unwrap()
        .into_iter()
        .map(|row| row.get::<_, String>(0))
        .collect::<Vec<_>>()
        .join("\n");
    client.batch_execute("SET enable_seqscan = on").unwrap();
    assert!(
        plan.contains("cluster_event_publications_retention"),
        "retention cleanup plan should use the composite index:\n{plan}"
    );
    let swept = adapters.prune_expired_publications(workspace_id).unwrap();
    assert_eq!(swept, 1_500);
    let remaining: Vec<String> = client
        .query(
            "SELECT publication_id FROM cluster_event_publications
             WHERE workspace_id = $1 ORDER BY publication_id",
            &[&workspace_id],
        )
        .unwrap()
        .into_iter()
        .map(|row| row.get(0))
        .collect();
    assert_eq!(remaining, vec!["pending".to_string()]);
    client.batch_execute(TRUNCATE).unwrap();
}
