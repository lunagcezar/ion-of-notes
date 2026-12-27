//! PostgreSQL migrations integration scenarios (spec 550).

use crate::common;
use crate::support::{TRUNCATE, access_event, build_named_node, login, reset_database, v1};
use ion_of_notes::auth::{Account, AuthStore, hash_password};
use ion_of_notes::cluster::{
    ClusterEventBus, ClusterPublication, ContentStore, PostgresSharedAdapters,
};
use ion_of_notes::collab::CollabState;
use ion_of_notes::model::{Workspace, now_iso};
use ion_of_notes::server::{Method, RequestTransport};
use ion_of_notes::store::{ClusterDocumentStore, PostgresStore, SnapshotStore};
use std::time::Duration;

#[test]
fn postgres_schema_v7_migrates_v6_content_rows_and_keeps_old_writers_compatible() {
    let Some(url) = common::postgres_test_url() else {
        return;
    };
    reset_database(&url);
    let mut client = postgres::Client::connect(&url, postgres::NoTls).unwrap();

    // Put the database into the schema v6 shape and insert a legacy row using
    // only the columns a v6 node knows.
    client
        .batch_execute(
            "DROP TRIGGER IF EXISTS cluster_content_size_bytes ON cluster_content_objects;
             DROP FUNCTION IF EXISTS cluster_content_size_bytes();
             DROP TRIGGER IF EXISTS cluster_event_publication_identity ON cluster_events;
             DROP FUNCTION IF EXISTS cluster_event_publication_identity();
             ALTER TABLE cluster_content_objects DROP COLUMN IF EXISTS size_bytes;
             ALTER TABLE cluster_worker_leases DROP COLUMN IF EXISTS renewal_revision;
             DROP TABLE IF EXISTS cluster_event_publications;
             DROP INDEX IF EXISTS cluster_deferred_ownership_cleanups_recorded;
             DROP TABLE IF EXISTS cluster_deferred_ownership_cleanups;
             DELETE FROM schema_migrations WHERE version IN (7, 8, 9, 10, 11, 12, 13, 14, 15, 16)",
        )
        .unwrap();
    client
        .execute(
            "INSERT INTO cluster_content_objects (workspace_id, upload_id, bytes)
             VALUES ($1, $2, $3)",
            &[&"ws-v7", &"legacy", &b"legacy".to_vec()],
        )
        .unwrap();

    let store = PostgresStore::open(&url).unwrap();
    let adapters = PostgresSharedAdapters::from_store(&store);
    let version: i32 = client
        .query_one("SELECT MAX(version) FROM schema_migrations", &[])
        .unwrap()
        .get(0);
    assert_eq!(version, 16);
    let deferred_table: i64 = client
        .query_one(
            "SELECT COUNT(*) FROM information_schema.tables
             WHERE table_name = 'cluster_deferred_ownership_cleanups'",
            &[],
        )
        .unwrap()
        .get(0);
    assert_eq!(deferred_table, 1);
    let renewal_column: i64 = client
        .query_one(
            "SELECT COUNT(*) FROM information_schema.columns
             WHERE table_name = 'cluster_worker_leases'
               AND column_name = 'renewal_revision'",
            &[],
        )
        .unwrap()
        .get(0);
    assert_eq!(renewal_column, 1);
    let identities: i64 = client
        .query_one(
            "SELECT COUNT(*) FROM information_schema.tables
             WHERE table_name = 'cluster_event_publications'",
            &[],
        )
        .unwrap()
        .get(0);
    assert_eq!(identities, 1);
    let column: i64 = client
        .query_one(
            "SELECT COUNT(*) FROM information_schema.columns
             WHERE table_name = 'cluster_content_objects' AND column_name = 'size_bytes'",
            &[],
        )
        .unwrap()
        .get(0);
    assert_eq!(column, 1);
    let trigger: i64 = client
        .query_one(
            "SELECT COUNT(*) FROM pg_trigger
             WHERE tgname = 'cluster_content_size_bytes' AND NOT tgisinternal",
            &[],
        )
        .unwrap()
        .get(0);
    assert_eq!(trigger, 1);

    let legacy_size: Option<i64> = client
        .query_one(
            "SELECT size_bytes FROM cluster_content_objects
             WHERE workspace_id = 'ws-v7' AND upload_id = 'legacy'",
            &[],
        )
        .unwrap()
        .get(0);
    assert_eq!(legacy_size, None, "migration must not rewrite old rows");
    assert_eq!(adapters.len("ws-v7", "legacy").unwrap(), Some(6));
    assert_eq!(
        adapters
            .read_range("ws-v7", "legacy", 1, 3)
            .unwrap()
            .as_deref(),
        Some(&b"ega"[..])
    );

    // A still-running v6 node updates and inserts using only v6 columns; the
    // trigger keeps the v7 derived length metadata correct.
    client
        .execute(
            "UPDATE cluster_content_objects SET bytes = $1
             WHERE workspace_id = $2 AND upload_id = $3",
            &[&b"updated-v6".to_vec(), &"ws-v7", &"legacy"],
        )
        .unwrap();
    let updated_size: Option<i64> = client
        .query_one(
            "SELECT size_bytes FROM cluster_content_objects
             WHERE workspace_id = 'ws-v7' AND upload_id = 'legacy'",
            &[],
        )
        .unwrap()
        .get(0);
    assert_eq!(updated_size, Some(10));
    assert_eq!(adapters.len("ws-v7", "legacy").unwrap(), Some(10));
    assert_eq!(
        adapters.get("ws-v7", "legacy").unwrap().as_deref(),
        Some(&b"updated-v6"[..])
    );

    client
        .execute(
            "INSERT INTO cluster_content_objects (workspace_id, upload_id, bytes)
             VALUES ($1, $2, $3)",
            &[&"ws-v7", &"v6-insert", &b"abcdef".to_vec()],
        )
        .unwrap();
    let inserted_size: Option<i64> = client
        .query_one(
            "SELECT size_bytes FROM cluster_content_objects
             WHERE workspace_id = 'ws-v7' AND upload_id = 'v6-insert'",
            &[],
        )
        .unwrap()
        .get(0);
    assert_eq!(inserted_size, Some(6));
    assert_eq!(adapters.len("ws-v7", "v6-insert").unwrap(), Some(6));

    // A v7 insert/update remains readable by the v6 length query.
    adapters.put("ws-v7", "v6-insert", b"new-writer").unwrap();
    let old_query_len: i64 = client
        .query_one(
            "SELECT octet_length(bytes)::bigint FROM cluster_content_objects
             WHERE workspace_id = 'ws-v7' AND upload_id = 'v6-insert'",
            &[],
        )
        .unwrap()
        .get(0);
    assert_eq!(old_query_len, 10);
    let new_size: Option<i64> = client
        .query_one(
            "SELECT size_bytes FROM cluster_content_objects
             WHERE workspace_id = 'ws-v7' AND upload_id = 'v6-insert'",
            &[],
        )
        .unwrap()
        .get(0);
    assert_eq!(new_size, Some(10));
    assert_eq!(adapters.len("ws-v7", "v6-insert").unwrap(), Some(10));

    client.batch_execute(TRUNCATE).unwrap();
}

#[test]
fn postgres_legacy_publication_identity_migrates_and_recovers_through_server() {
    let Some(url) = common::postgres_test_url() else {
        return;
    };
    reset_database(&url);
    let workspace = Workspace::seed("legacy publications");
    let collab = CollabState::new();
    let owner = collab.members[0].clone();
    let workspace_id = workspace.settings.id.clone();
    let setup = PostgresStore::open(&url).unwrap();
    setup.persist_snapshots(&workspace, &collab).unwrap();
    setup
        .upsert_account(&Account {
            id: format!("account-{}", owner.id),
            member_id: owner.id.clone(),
            email: owner.email.clone(),
            password_hash: hash_password("cluster-secret").unwrap(),
            created_at: now_iso(),
        })
        .unwrap();
    drop(setup);

    let legacy_event = access_event("node-v7", "legacy pending publication");
    let legacy_json = serde_json::to_string(&legacy_event).unwrap();
    let mut client = postgres::Client::connect(&url, postgres::NoTls).unwrap();
    // Recreate the pre-v8 schema shape: the v6/v7 node published the event
    // and left its durable pending-publication row after an acknowledgement
    // failure, but no publication identity table exists yet.
    client
        .batch_execute(
            "DROP TRIGGER IF EXISTS cluster_event_publication_identity ON cluster_events;
             DROP FUNCTION IF EXISTS cluster_event_publication_identity();
             ALTER TABLE cluster_worker_leases DROP COLUMN IF EXISTS renewal_revision;
             DROP INDEX IF EXISTS cluster_deferred_ownership_cleanups_recorded;
             DROP TABLE IF EXISTS cluster_deferred_ownership_cleanups;
             DROP TABLE cluster_event_publications",
        )
        .unwrap();
    client
        .execute(
            "DELETE FROM schema_migrations WHERE version IN (8, 9, 10, 11, 12, 13, 14, 15, 16)",
            &[],
        )
        .unwrap();
    client
        .execute(
            "INSERT INTO cluster_event_sequences (workspace_id, last_seq)
             VALUES ($1, 1)
             ON CONFLICT (workspace_id) DO UPDATE SET last_seq = 1",
            &[&workspace_id],
        )
        .unwrap();
    client
        .execute(
            "INSERT INTO cluster_events (workspace_id, seq, publication_id, event_json)
             VALUES ($1, 1, $2, $3)",
            &[&workspace_id, &"legacy-publication", &legacy_json],
        )
        .unwrap();
    client
        .execute(
            "INSERT INTO cluster_publications (workspace_id, publication_id, event_json)
             VALUES ($1, $2, $3)",
            &[&workspace_id, &"legacy-publication", &legacy_json],
        )
        .unwrap();

    // A current node reopens the database, applies v8 then v9, and must
    // backfill the retained publication identity.
    let store = PostgresStore::open(&url).unwrap();
    let version: i32 = client
        .query_one("SELECT MAX(version) FROM schema_migrations", &[])
        .unwrap()
        .get(0);
    assert_eq!(version, 16);
    let mapped: i64 = client
        .query_one(
            "SELECT seq FROM cluster_event_publications
             WHERE workspace_id = $1 AND publication_id = $2",
            &[&workspace_id, &"legacy-publication"],
        )
        .unwrap()
        .get(0);
    assert_eq!(mapped, 1);

    let mut node = build_named_node(&store, &workspace, &collab, "node-a");
    let token = login(&mut node, &owner.email, "cluster-secret");
    for _ in 0..2 {
        let response = node.handle(&v1(&token, Method::Get, "/api/pages", None));
        assert_eq!(response.status, 200, "{}", response.body);
    }
    let pending = store
        .pending_cluster_publications(&workspace_id, 10)
        .unwrap();
    assert!(
        pending.is_empty(),
        "legacy pending publication was not acknowledged"
    );
    let latest: i64 = client
        .query_one(
            "SELECT last_seq FROM cluster_event_sequences WHERE workspace_id = $1",
            &[&workspace_id],
        )
        .unwrap()
        .get(0);
    assert_eq!(
        latest, 1,
        "recovery must not allocate a new publication sequence"
    );
    let events: i64 = client
        .query_one(
            "SELECT COUNT(*) FROM cluster_events
             WHERE workspace_id = $1 AND publication_id = $2",
            &[&workspace_id, &"legacy-publication"],
        )
        .unwrap()
        .get(0);
    assert_eq!(events, 1, "recovery must not duplicate the retained event");

    // A schema-v7 node can publish after this node installed schema v9: the
    // new node discovers that retained publication record at retry time.
    let late_event = access_event("node-v7", "late legacy publication");
    let late_json = serde_json::to_string(&late_event).unwrap();
    client
        .execute(
            "UPDATE cluster_event_sequences SET last_seq = 2 WHERE workspace_id = $1",
            &[&workspace_id],
        )
        .unwrap();
    client
        .execute(
            "INSERT INTO cluster_events (workspace_id, seq, publication_id, event_json)
             VALUES ($1, 2, $2, $3)",
            &[&workspace_id, &"late-legacy", &late_json],
        )
        .unwrap();
    let adapters = store.shared_adapters();
    let record = ClusterPublication {
        id: "late-legacy".into(),
        event: late_event,
    };
    assert_eq!(
        adapters.publish_record(&workspace_id, &record).unwrap(),
        2,
        "mixed-version publication retry must return its original sequence"
    );
    let latest: i64 = client
        .query_one(
            "SELECT last_seq FROM cluster_event_sequences WHERE workspace_id = $1",
            &[&workspace_id],
        )
        .unwrap()
        .get(0);
    assert_eq!(latest, 2);
    let mapped: i64 = client
        .query_one(
            "SELECT seq FROM cluster_event_publications
             WHERE workspace_id = $1 AND publication_id = $2",
            &[&workspace_id, &"late-legacy"],
        )
        .unwrap()
        .get(0);
    assert_eq!(mapped, 2);

    // The server's pending-publication flush must discover a retained event
    // inserted after migration by a previous-schema publisher, register its
    // identity and acknowledge the pending row through an ordinary request.
    client
        .execute(
            "UPDATE cluster_event_sequences SET last_seq = 3 WHERE workspace_id = $1",
            &[&workspace_id],
        )
        .unwrap();
    let server_event = access_event("node-v7", "late publication through server flush");
    let server_json = serde_json::to_string(&server_event).unwrap();
    client
        .execute(
            "INSERT INTO cluster_events (workspace_id, seq, publication_id, event_json)
             VALUES ($1, 3, $2, $3)",
            &[&workspace_id, &"late-server-publication", &server_json],
        )
        .unwrap();
    client
        .execute(
            "INSERT INTO cluster_publications (workspace_id, publication_id, event_json)
             VALUES ($1, $2, $3)",
            &[&workspace_id, &"late-server-publication", &server_json],
        )
        .unwrap();
    let late_response = node.handle(&v1(&token, Method::Get, "/api/pages", None));
    assert_eq!(late_response.status, 200, "{}", late_response.body);
    let late_pending = store
        .pending_cluster_publications(&workspace_id, 10)
        .unwrap();
    assert!(
        late_pending
            .iter()
            .all(|record| record.id != "late-server-publication"),
        "server flush did not acknowledge late publication"
    );
    let late_identity: i64 = client
        .query_one(
            "SELECT seq FROM cluster_event_publications
             WHERE workspace_id = $1 AND publication_id = $2",
            &[&workspace_id, &"late-server-publication"],
        )
        .unwrap()
        .get(0);
    assert_eq!(late_identity, 3);

    // Explicit recovery policy for a pending publication whose retained
    // event was already evicted before migration: republish once and
    // acknowledge it instead of blocking all future requests forever.
    let evicted_event = access_event("node-v7", "evicted pending publication");
    let evicted_json = serde_json::to_string(&evicted_event).unwrap();
    client
        .execute(
            "INSERT INTO cluster_publications (workspace_id, publication_id, event_json)
             VALUES ($1, $2, $3)",
            &[&workspace_id, &"evicted-legacy", &evicted_json],
        )
        .unwrap();
    let response = node.handle(&v1(&token, Method::Get, "/api/pages", None));
    assert_eq!(response.status, 200, "{}", response.body);
    let pending = store
        .pending_cluster_publications(&workspace_id, 10)
        .unwrap();
    assert!(pending.is_empty());
    let latest: i64 = client
        .query_one(
            "SELECT last_seq FROM cluster_event_sequences WHERE workspace_id = $1",
            &[&workspace_id],
        )
        .unwrap()
        .get(0);
    assert_eq!(latest, 4);
    let mapped: i64 = client
        .query_one(
            "SELECT seq FROM cluster_event_publications
             WHERE workspace_id = $1 AND publication_id = $2",
            &[&workspace_id, &"evicted-legacy"],
        )
        .unwrap()
        .get(0);
    assert_eq!(mapped, 4);

    client.batch_execute(TRUNCATE).unwrap();
}

#[test]
fn postgres_late_legacy_publication_identity_survives_event_eviction() {
    let Some(url) = common::postgres_test_url() else {
        return;
    };
    reset_database(&url);
    let store = PostgresStore::open(&url).unwrap();
    let adapters = PostgresSharedAdapters::from_store(&store).with_event_capacity(1);
    let mut client = postgres::Client::connect(&url, postgres::NoTls).unwrap();
    let workspace_id = "ws-late-legacy-evicted";
    let legacy_event = access_event("node-old", "late legacy pending publication");
    let legacy_json = serde_json::to_string(&legacy_event).unwrap();

    // A previous-version node publishes directly into the event log with the
    // old statement shape and leaves its pending row unacknowledged.
    client
        .execute(
            "INSERT INTO cluster_event_sequences (workspace_id, last_seq)
             VALUES ($1, 1)",
            &[&workspace_id],
        )
        .unwrap();
    client
        .execute(
            "INSERT INTO cluster_events (workspace_id, seq, publication_id, event_json)
             VALUES ($1, 1, $2, $3)",
            &[&workspace_id, &"late-legacy", &legacy_json],
        )
        .unwrap();
    client
        .execute(
            "INSERT INTO cluster_publications (workspace_id, publication_id, event_json)
             VALUES ($1, $2, $3)",
            &[&workspace_id, &"late-legacy", &legacy_json],
        )
        .unwrap();
    let registered: i64 = client
        .query_one(
            "SELECT COUNT(*) FROM cluster_event_publications
             WHERE workspace_id = $1 AND publication_id = $2 AND seq = 1",
            &[&workspace_id, &"late-legacy"],
        )
        .unwrap()
        .get(0);
    assert_eq!(
        registered, 1,
        "database trigger must register publication identity for legacy event inserts"
    );

    // A newer publication evicts the retained legacy event (capacity 1).
    assert_eq!(
        adapters
            .publish(workspace_id, access_event("node-new", "newer publication"))
            .unwrap(),
        2
    );
    let legacy_events: i64 = client
        .query_one(
            "SELECT COUNT(*) FROM cluster_events
             WHERE workspace_id = $1 AND publication_id = $2",
            &[&workspace_id, &"late-legacy"],
        )
        .unwrap()
        .get(0);
    assert_eq!(legacy_events, 0, "legacy event should be evicted");
    let pending_identity: i64 = client
        .query_one(
            "SELECT COUNT(*) FROM cluster_event_publications
             WHERE workspace_id = $1 AND publication_id = $2",
            &[&workspace_id, &"late-legacy"],
        )
        .unwrap()
        .get(0);
    assert_eq!(
        pending_identity, 1,
        "pending publication identity must survive event eviction"
    );
    let retried = adapters
        .publish_record(
            workspace_id,
            &ClusterPublication {
                id: "late-legacy".into(),
                event: legacy_event,
            },
        )
        .unwrap();
    assert_eq!(
        retried, 1,
        "late legacy pending publication must retain its original sequence"
    );
    let newest: i64 = client
        .query_one(
            "SELECT last_seq FROM cluster_event_sequences WHERE workspace_id = $1",
            &[&workspace_id],
        )
        .unwrap()
        .get(0);
    assert_eq!(newest, 2, "retry must not allocate a new sequence");

    client.batch_execute(TRUNCATE).unwrap();
}

#[test]
fn postgres_old_writer_publication_identity_receives_retention_timestamp_and_repair() {
    let Some(url) = common::postgres_test_url() else {
        return;
    };
    reset_database(&url);
    let store = PostgresStore::open(&url).unwrap();
    let adapters = PostgresSharedAdapters::from_store(&store)
        .with_event_capacity(1)
        .with_publication_retention(Duration::from_millis(300));
    let mut client = postgres::Client::connect(&url, postgres::NoTls).unwrap();
    let workspace_id = "ws-old-identity";
    let old_event = access_event("node-v8", "old writer publication");
    let old_json = serde_json::to_string(&old_event).unwrap();
    // Simulate a still-running schema-v8 writer: insert the identity with only
    // the columns that writer knew, and publish its retained event row.
    client
        .execute(
            "INSERT INTO cluster_event_sequences (workspace_id, last_seq)
             VALUES ($1, 1)",
            &[&workspace_id],
        )
        .unwrap();
    client
        .execute(
            "INSERT INTO cluster_event_publications (workspace_id, publication_id, seq)
             VALUES ($1, $2, 1)",
            &[&workspace_id, &"old-writer"],
        )
        .unwrap();
    client
        .execute(
            "INSERT INTO cluster_events (workspace_id, seq, publication_id, event_json)
             VALUES ($1, 1, $2, $3)",
            &[&workspace_id, &"old-writer", &old_json],
        )
        .unwrap();
    let recorded: i64 = client
        .query_one(
            "SELECT recorded_at_ms FROM cluster_event_publications
             WHERE workspace_id = $1 AND publication_id = $2",
            &[&workspace_id, &"old-writer"],
        )
        .unwrap()
        .get(0);
    assert!(
        recorded > 0,
        "database default must give a positive retention timestamp, got {recorded}"
    );

    // A newer publication evicts the old event (capacity 1) and runs cleanup.
    // The old identity is well within the retention horizon and must survive.
    let newer = ClusterPublication {
        id: "newer".into(),
        event: access_event("node-new", "newer publication"),
    };
    assert_eq!(adapters.publish_record(workspace_id, &newer).unwrap(), 2);
    let old_event_still_retained: i64 = client
        .query_one(
            "SELECT COUNT(*) FROM cluster_events
             WHERE workspace_id = $1 AND publication_id = $2",
            &[&workspace_id, &"old-writer"],
        )
        .unwrap()
        .get(0);
    assert_eq!(old_event_still_retained, 0);
    let retried = adapters
        .publish_record(
            workspace_id,
            &ClusterPublication {
                id: "old-writer".into(),
                event: old_event,
            },
        )
        .unwrap();
    assert_eq!(
        retried, 1,
        "retry within the retention horizon must return the original sequence"
    );

    // Repair explicitly zeroed timestamps on upgrade. Re-run migration 12.
    client
        .execute(
            "UPDATE cluster_event_publications SET recorded_at_ms = 0
             WHERE workspace_id = $1 AND publication_id = $2",
            &[&workspace_id, &"old-writer"],
        )
        .unwrap();
    client
        .execute("DELETE FROM schema_migrations WHERE version >= 12", &[])
        .unwrap();
    drop(store);
    let repaired_store = PostgresStore::open(&url).unwrap();
    let repaired: i64 = client
        .query_one(
            "SELECT recorded_at_ms FROM cluster_event_publications
             WHERE workspace_id = $1 AND publication_id = $2",
            &[&workspace_id, &"old-writer"],
        )
        .unwrap()
        .get(0);
    assert!(
        repaired > 0,
        "migration must repair zero publication timestamps, got {repaired}"
    );
    // The repaired identity remains protected while pending.
    client
        .execute(
            "INSERT INTO cluster_publications (workspace_id, publication_id, event_json)
             VALUES ($1, $2, $3)",
            &[
                &workspace_id,
                &"old-writer",
                &serde_json::to_string(&access_event("node-v8", "pending")).unwrap(),
            ],
        )
        .unwrap();
    let post_repair = PostgresSharedAdapters::from_store(&repaired_store)
        .with_publication_retention(Duration::from_millis(1));
    std::thread::sleep(Duration::from_millis(10));
    let _ = post_repair.publish("ws-other", access_event("node-new", "other"));
    let pending_identity: i64 = client
        .query_one(
            "SELECT COUNT(*) FROM cluster_event_publications
             WHERE workspace_id = $1 AND publication_id = $2",
            &[&workspace_id, &"old-writer"],
        )
        .unwrap()
        .get(0);
    assert_eq!(pending_identity, 1, "pending identity must not be pruned");

    client.batch_execute(TRUNCATE).unwrap();
}

#[test]
fn postgres_mixed_version_interrupted_publication_rehearsal() {
    let Some(url) = common::postgres_test_url() else {
        return;
    };
    reset_database(&url);
    let store = PostgresStore::open(&url).unwrap();
    let node_a = PostgresSharedAdapters::from_store(&store)
        .with_event_capacity(1)
        .with_publication_retention(Duration::from_secs(3600));
    let workspace_id = "ws-process-mixed";
    let legacy_event = access_event("node-old", "interrupted legacy publication");
    let legacy_json = serde_json::to_string(&legacy_event).unwrap();

    // Process boundary A: an old-schema writer commits the event and durable
    // pending publication in one transaction, then is interrupted before ack.
    let mut old_writer = postgres::Client::connect(&url, postgres::NoTls).unwrap();
    let mut tx = old_writer.transaction().unwrap();
    tx.execute(
        "INSERT INTO cluster_event_sequences (workspace_id, last_seq)
         VALUES ($1, 1)",
        &[&workspace_id],
    )
    .unwrap();
    tx.execute(
        "INSERT INTO cluster_events (workspace_id, seq, publication_id, event_json)
         VALUES ($1, 1, $2, $3)",
        &[&workspace_id, &"mixed-pending", &legacy_json],
    )
    .unwrap();
    tx.execute(
        "INSERT INTO cluster_publications (workspace_id, publication_id, event_json)
         VALUES ($1, $2, $3)",
        &[&workspace_id, &"mixed-pending", &legacy_json],
    )
    .unwrap();
    tx.commit().unwrap();
    drop(old_writer);

    // Process boundary B: a current node publishes newer traffic which evicts
    // the retained legacy event; the identity created by the database trigger
    // must preserve the pending publication's original sequence.
    assert_eq!(
        node_a
            .publish(
                workspace_id,
                access_event("node-new", "evicting publication")
            )
            .unwrap(),
        2
    );
    let legacy_events: i64 = postgres::Client::connect(&url, postgres::NoTls)
        .unwrap()
        .query_one(
            "SELECT COUNT(*) FROM cluster_events
             WHERE workspace_id = $1 AND publication_id = $2",
            &[&workspace_id, &"mixed-pending"],
        )
        .unwrap()
        .get(0);
    assert_eq!(legacy_events, 0);
    let retried = node_a
        .publish_record(
            workspace_id,
            &ClusterPublication {
                id: "mixed-pending".into(),
                event: legacy_event,
            },
        )
        .unwrap();
    assert_eq!(
        retried, 1,
        "interrupted mixed-version publication must retain its original sequence"
    );
    let pending = store
        .pending_cluster_publications(workspace_id, 10)
        .unwrap();
    assert_eq!(pending.len(), 1);
    assert_eq!(pending[0].id, "mixed-pending");
    store
        .acknowledge_cluster_publication(workspace_id, "mixed-pending")
        .unwrap();
    // A fresh adapter instance (node restart) still resolves the identity.
    let restarted = PostgresSharedAdapters::from_store(&store);
    let record = ClusterPublication {
        id: "mixed-pending".into(),
        event: access_event("node-old", "interrupted legacy publication"),
    };
    assert_eq!(restarted.publish_record(workspace_id, &record).unwrap(), 1);
    let mut client = postgres::Client::connect(&url, postgres::NoTls).unwrap();
    client.batch_execute(TRUNCATE).unwrap();
}
