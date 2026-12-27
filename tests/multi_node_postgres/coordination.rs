//! PostgreSQL coordination integration scenarios (spec 550).

use crate::common;
use crate::support::{
    TRUNCATE, access_event, apply_client_update, assert_same_state_vector, build_named_node, login,
    reset_database, response_data, v1, v2,
};
use ion_of_notes::auth::{Account, AuthStore, hash_password};
use ion_of_notes::cluster::{
    ClusterEventBus, ClusterPublication, ClusterSubscriptionEvent, ClusterWriteScope, ContentStore,
    EventEnvelope, PostgresSharedAdapters, RevisionCoordinator, WorkerCoordinator,
};
use ion_of_notes::collab::CollabState;
use ion_of_notes::model::{Page, PageDraft, Workspace, now_iso};
use ion_of_notes::server::{Method, RequestTransport};
use ion_of_notes::store::{ClusterDocumentStore, PostgresStore, SnapshotStore};
use std::io;
use std::time::{Duration, Instant};

#[test]
fn postgres_shared_adapters_coordinate_leases_workers_events_and_content() {
    let Some(url) = common::postgres_test_url() else {
        return;
    };
    reset_database(&url);
    let store_a = PostgresStore::open(&url).unwrap();
    let store_b = PostgresStore::open(&url).unwrap();

    let revisions_a =
        PostgresSharedAdapters::from_store(&store_a).with_lease_ttl(Duration::from_secs(30));
    let revisions_b =
        PostgresSharedAdapters::from_store(&store_b).with_lease_ttl(Duration::from_secs(30));
    let lease = revisions_a
        .acquire("ws-revisions", "node-a", Duration::from_millis(100))
        .unwrap();
    assert_eq!(lease.revision(), 0);
    assert_eq!(
        revisions_b
            .acquire("ws-revisions", "node-b", Duration::from_millis(50))
            .unwrap_err()
            .kind(),
        io::ErrorKind::TimedOut
    );
    assert_eq!(revisions_a.commit("ws-revisions", "node-a", 2).unwrap(), 2);
    assert_eq!(
        revisions_a
            .commit("ws-revisions", "node-a", 1)
            .unwrap_err()
            .kind(),
        io::ErrorKind::InvalidData
    );
    drop(lease);
    let second = revisions_b
        .acquire("ws-revisions", "node-b", Duration::from_millis(500))
        .unwrap();
    assert_eq!(second.revision(), 2);
    assert_eq!(
        revisions_a
            .commit("ws-revisions", "node-a", 3)
            .unwrap_err()
            .kind(),
        io::ErrorKind::PermissionDenied
    );
    assert_eq!(revisions_b.commit("ws-revisions", "node-b", 3).unwrap(), 3);
    drop(second);
    assert_eq!(revisions_a.revision("ws-revisions").unwrap(), 3);

    // Expired leases can be taken over and the old owner can no longer commit.
    let short =
        PostgresSharedAdapters::from_store(&store_a).with_lease_ttl(Duration::from_millis(40));
    let expiring = short
        .acquire("ws-expiry", "node-a", Duration::from_millis(100))
        .unwrap();
    std::thread::sleep(Duration::from_millis(90));
    let takeover = revisions_b
        .acquire("ws-expiry", "node-b", Duration::from_millis(500))
        .unwrap();
    assert_eq!(
        short.commit("ws-expiry", "node-a", 1).unwrap_err().kind(),
        io::ErrorKind::PermissionDenied
    );
    assert_eq!(revisions_b.commit("ws-expiry", "node-b", 1).unwrap(), 1);
    drop(expiring);
    drop(takeover);

    // Worker ownership uses database time, never reuses generations after
    // release, and fences delayed renew/release from older generations.
    let first = revisions_a
        .claim("job", "node-a", 0, 5_000)
        .unwrap()
        .expect("first claim");
    assert_eq!(first.generation, 1);
    assert!(
        first.expires_at_ms > 1_000_000_000_000,
        "worker expiry must use authoritative database time"
    );
    assert_eq!(
        revisions_b.owner("job", 0).unwrap().as_deref(),
        Some("node-a")
    );
    assert!(
        revisions_b
            .claim("job", "node-b", 0, 5_000)
            .unwrap()
            .is_none()
    );
    let renewed = revisions_a.renew(&first, 0, 5_000).unwrap().unwrap();
    assert_eq!(renewed.generation, first.generation);
    assert_eq!(renewed.renewal_revision, 1);
    assert!(renewed.expires_at_ms >= first.expires_at_ms);
    // The superseded operation is inert against the renewed lease.
    revisions_a.release(&first).unwrap();
    assert_eq!(
        revisions_b.owner("job", 0).unwrap().as_deref(),
        Some("node-a")
    );
    revisions_a.release(&renewed).unwrap();
    assert!(revisions_b.owner("job", 0).unwrap().is_none());
    let second = revisions_a
        .claim("job", "node-a", 0, 5_000)
        .unwrap()
        .expect("reclaim after release");
    assert!(
        second.generation > first.generation,
        "released generation must not be reused"
    );
    // Delayed release/renew from the previous ownership period cannot touch
    // the newer lease.
    revisions_a.release(&renewed).unwrap();
    assert_eq!(
        revisions_b.owner("job", 0).unwrap().as_deref(),
        Some("node-a")
    );
    assert!(revisions_a.renew(&first, 0, 5_000).unwrap().is_none());

    let mut worker_client = postgres::Client::connect(&url, postgres::NoTls).unwrap();
    worker_client
        .execute(
            "UPDATE cluster_worker_leases SET expires_at_ms = 0 WHERE job_id = $1",
            &[&"job"],
        )
        .unwrap();
    let stolen = revisions_b
        .claim("job", "node-b", 0, 5_000)
        .unwrap()
        .expect("expired takeover");
    assert!(stolen.generation > second.generation);
    assert!(revisions_a.renew(&second, 0, 5_000).unwrap().is_none());
    revisions_a.release(&second).unwrap();
    assert_eq!(
        revisions_b.owner("job", 0).unwrap().as_deref(),
        Some("node-b")
    );
    revisions_b.release(&stolen).unwrap();
    assert!(revisions_b.owner("job", 0).unwrap().is_none());

    // Shared content bodies support upload, bounded range reads and deletion.
    revisions_a
        .put("ws-content", "clip", b"0123456789")
        .unwrap();
    assert_eq!(
        revisions_b.get("ws-content", "clip").unwrap().as_deref(),
        Some(&b"0123456789"[..])
    );
    assert_eq!(revisions_a.len("ws-content", "clip").unwrap(), Some(10));
    assert_eq!(
        revisions_b
            .read_range("ws-content", "clip", 3, 4)
            .unwrap()
            .as_deref(),
        Some(&b"3456"[..])
    );
    assert_eq!(
        revisions_b.read_range("ws-content", "clip", 30, 4).unwrap(),
        Some(Vec::new())
    );
    assert_eq!(
        revisions_a
            .put("ws-content", "../escape", b"x")
            .unwrap_err()
            .kind(),
        io::ErrorKind::InvalidInput
    );
    revisions_b.put("ws-content", "clip", b"ab").unwrap();
    assert_eq!(
        revisions_b.list("ws-content").unwrap(),
        vec!["clip".to_string()]
    );
    revisions_a.delete("ws-content", "clip").unwrap();
    assert!(revisions_b.get("ws-content", "clip").unwrap().is_none());

    // Shared ordered events retain resume, publication idempotence and resets.
    let events_a = PostgresSharedAdapters::from_store(&store_a).with_event_capacity(3);
    let events_b = PostgresSharedAdapters::from_store(&store_b).with_event_capacity(3);
    assert_eq!(
        events_a
            .publish("ws-events", access_event("node-a", "one"))
            .unwrap(),
        1
    );
    let record = ClusterPublication {
        id: "publication-1".into(),
        event: access_event("node-a", "two"),
    };
    assert_eq!(events_a.publish_record("ws-events", &record).unwrap(), 2);
    assert_eq!(events_b.publish_record("ws-events", &record).unwrap(), 2);
    let page = events_b.resume("ws-events", 0, 10).unwrap();
    assert!(!page.reset_required);
    assert_eq!(page.latest_seq, 2);
    assert_eq!(page.earliest_seq, 1);
    assert_eq!(page.events.len(), 2);
    assert_eq!(
        page.events[1].publication_id.as_deref(),
        Some("publication-1")
    );

    let mut subscription = events_b.subscribe("ws-events").unwrap();
    assert_eq!(
        events_a
            .publish("ws-events", access_event("node-a", "three"))
            .unwrap(),
        3
    );
    let mut received = Vec::new();
    for _ in 0..40 {
        match subscription.try_recv() {
            Ok(ClusterSubscriptionEvent::Event(EventEnvelope { seq: 3, .. })) => {
                received.push(3);
                break;
            }
            Ok(_) => {}
            Err(_) => std::thread::sleep(Duration::from_millis(50)),
        }
    }
    assert_eq!(received, vec![3]);

    assert_eq!(
        events_a
            .publish("ws-events", access_event("node-a", "four"))
            .unwrap(),
        4
    );
    let reset = events_b.resume("ws-events", 0, 10).unwrap();
    assert!(reset.reset_required);
    assert!(reset.events.is_empty());
    assert_eq!(reset.earliest_seq, 2);
    assert_eq!(reset.latest_seq, 4);
    let suffix = events_b.resume("ws-events", 1, 10).unwrap();
    assert!(!suffix.reset_required);
    assert_eq!(
        suffix
            .events
            .iter()
            .map(|event| event.seq)
            .collect::<Vec<_>>(),
        vec![2, 3, 4]
    );
    assert_eq!(
        events_a
            .publish("ws-events", access_event("node-a", "five"))
            .unwrap(),
        5
    );
    // The retained event row for publication-1 is now evicted, but durable
    // publication identity still deduplicates the retry without consuming a
    // new sequence.
    assert_eq!(events_a.publish_record("ws-events", &record).unwrap(), 2);
    assert_eq!(events_b.publish_record("ws-events", &record).unwrap(), 2);
    assert_eq!(events_b.latest_seq("ws-events").unwrap(), 5);

    // A subscriber whose known cursor fell outside the retained window gets
    // an explicit reset; using subscribe_from removes any dependence on the
    // consumer thread losing a race with the producer (spec 492).
    let mut reset_subscription = events_b.subscribe_from("ws-events", 1).unwrap();
    let mut saw_reset = None;
    for _ in 0..200 {
        match reset_subscription.try_recv() {
            Ok(ClusterSubscriptionEvent::ResetRequired { latest_seq }) => {
                saw_reset = Some(latest_seq);
                break;
            }
            Ok(ClusterSubscriptionEvent::Event(envelope)) => {
                panic!("gapped cursor received a stale event: {envelope:?}");
            }
            Err(_) => {
                std::thread::sleep(Duration::from_millis(10));
            }
        }
    }
    assert_eq!(
        saw_reset,
        Some(5),
        "retained-history gaps must be explicit on subscriptions"
    );

    let mut client = postgres::Client::connect(&url, postgres::NoTls).unwrap();
    client.batch_execute(TRUNCATE).unwrap();
}

#[test]
fn postgres_multi_node_servers_share_rest_crdt_media_and_restart_state() {
    use yrs::updates::encoder::Encode as _;
    use yrs::{Doc, GetString, ReadTxn, Text, Transact};

    let Some(url) = common::postgres_test_url() else {
        return;
    };
    reset_database(&url);
    let workspace = Workspace::seed("postgres multi-node");
    let collab = CollabState::new();
    let owner = collab.members[0].clone();
    let store_setup = PostgresStore::open(&url).unwrap();
    store_setup.persist_snapshots(&workspace, &collab).unwrap();
    store_setup
        .upsert_account(&Account {
            id: format!("account-{}", owner.id),
            member_id: owner.id.clone(),
            email: owner.email.clone(),
            password_hash: hash_password("cluster-secret").unwrap(),
            created_at: now_iso(),
        })
        .unwrap();

    let store_a = PostgresStore::open(&url).unwrap();
    let store_b = PostgresStore::open(&url).unwrap();
    let mut node_a = build_named_node(&store_a, &workspace, &collab, "node-a");
    let mut node_b = build_named_node(&store_b, &workspace, &collab, "node-b");
    let token = login(&mut node_a, &owner.email, "cluster-secret");
    assert_eq!(
        node_b
            .handle(&v1(&token, Method::Get, "/api/pages", None))
            .status,
        200,
        "session created on node A must be accepted on node B"
    );

    let created = node_a.handle(&v1(
        &token,
        Method::Post,
        "/api/pages",
        Some(
            serde_json::to_string(&PageDraft {
                title: "From node A".into(),
                icon: "A".into(),
                parent: None,
            })
            .unwrap(),
        ),
    ));
    assert_eq!(created.status, 201, "{}", created.body);
    let page: Page = response_data(&created);
    let read_b = node_b.handle(&v1(
        &token,
        Method::Get,
        &format!("/api/pages/{}", page.id),
        None,
    ));
    assert_eq!(read_b.status, 200, "{}", read_b.body);
    let mut edited: Page = response_data(&read_b);
    assert_eq!(edited.title, "From node A");
    edited.title = "Edited on node B".into();
    let update_b = node_b.handle(&v1(
        &token,
        Method::Patch,
        &format!("/api/pages/{}", edited.id),
        Some(serde_json::to_string(&edited).unwrap()),
    ));
    assert_eq!(update_b.status, 200, "{}", update_b.body);
    let read_a = node_a.handle(&v1(
        &token,
        Method::Get,
        &format!("/api/pages/{}", edited.id),
        None,
    ));
    let page_a: Page = response_data(&read_a);
    assert_eq!(page_a.title, "Edited on node B");

    // Shared media stored in PostgreSQL is readable from the other node.
    let video = b"\x00\x00\x00\x18ftypisom\x00\x00\x02\x00isomiso2";
    let mut upload = v2(
        &token,
        Method::Post,
        "/api/v2/media/video?page_id=p-home",
        None,
    );
    upload.body_bytes = Some(video.to_vec());
    let uploaded = node_a.handle(&upload);
    assert_eq!(uploaded.status, 201, "{}", uploaded.body);
    let descriptor: serde_json::Value = response_data(&uploaded);
    let upload_id = descriptor["id"].as_str().unwrap().to_string();
    assert_eq!(
        node_b
            .handle(&v2(&token, Method::Get, "/api/v2/workspace", None))
            .status,
        200
    );
    assert_eq!(node_b.read_video_blob(&upload_id).unwrap(), video);

    // A REST replacement on A without A's local CRDT document must converge
    // with B's seeded document, a returning client and a later peer edit.
    let page_id = "p-home".to_string();
    let page = node_a.workspace.page(&page_id).unwrap().clone();
    let block_id = page.blocks[0].id.clone();
    let (seed_b, _) = node_b
        .cluster_crdt_sync(&page_id, None)
        .expect("seed B document");
    let baseline = Doc::new();
    apply_client_update(&baseline, &seed_b);
    let baseline_vector = {
        let txn = baseline.transact();
        txn.state_vector().encode_v1()
    };

    let workspace_id = node_a.workspace.settings.id.clone();
    let mut replaced = page.clone();
    replaced.title = "REST changed without origin".into();
    replaced.blocks[0].text = "Rest body".into();
    let patch = node_a.handle(&v2(
        &token,
        Method::Patch,
        &format!("/api/v2/pages/{page_id}"),
        Some(serde_json::to_string(&replaced).unwrap()),
    ));
    assert_eq!(patch.status, 200, "{}", patch.body);

    let (after_rest, _) = node_a
        .cluster_crdt_sync(&page_id, None)
        .expect("A lazy seed after replacement");
    let writer = Doc::new();
    apply_client_update(&writer, &after_rest);
    let length = writer
        .get_or_insert_text(format!("block:{block_id}"))
        .get_string(&writer.transact())
        .len();
    let update = {
        let block = writer.get_or_insert_text(format!("block:{block_id}"));
        let mut txn = writer.transact_mut();
        block.insert(&mut txn, length as u32, " plus ws");
        txn.encode_diff_v1(&yrs::StateVector::default())
    };
    node_a
        .cluster_apply_crdt_update(&page_id, &update, &owner.id)
        .expect("apply CRDT edit on A");
    node_b
        .cluster_pull_events()
        .expect("B catches up REST replacement and CRDT edit");
    let expected = "Rest body plus ws";
    assert_eq!(
        node_a.workspace.page(&page_id).unwrap().blocks[0].text,
        expected
    );
    assert_eq!(
        node_b.workspace.page(&page_id).unwrap().blocks[0].text,
        expected
    );
    let (_, vector_a) = node_a.cluster_crdt_sync(&page_id, None).unwrap();
    let (peer_sync, vector_b) = node_b.cluster_crdt_sync(&page_id, None).unwrap();
    assert_same_state_vector(&vector_a, &vector_b, "PostgreSQL node CRDT documents");

    let (catch_up, _) = node_b
        .cluster_crdt_sync(&page_id, Some(&baseline_vector))
        .unwrap();
    apply_client_update(&baseline, &catch_up);
    assert_eq!(
        baseline
            .get_or_insert_text(format!("block:{block_id}"))
            .get_string(&baseline.transact()),
        expected
    );
    let replica = Doc::new();
    apply_client_update(&replica, &peer_sync);
    let peer_update = {
        let block = replica.get_or_insert_text(format!("block:{block_id}"));
        let mut txn = replica.transact_mut();
        block.insert(&mut txn, 0, "B ");
        txn.encode_diff_v1(&yrs::StateVector::default())
    };
    node_b
        .cluster_apply_crdt_update(&page_id, &peer_update, &owner.id)
        .expect("apply peer edit on B");
    node_a
        .cluster_pull_events()
        .expect("A catches up peer edit");
    assert_eq!(
        node_a.workspace.page(&page_id).unwrap().blocks[0].text,
        "B Rest body plus ws"
    );
    assert_eq!(
        node_b.workspace.page(&page_id).unwrap().blocks[0].text,
        "B Rest body plus ws"
    );

    // A newly started node restores both durable workspace state and the
    // persisted authoritative collaborative document from PostgreSQL.
    let store_c = PostgresStore::open(&url).unwrap();
    let stored = store_c
        .load_cluster_crdt_document(&workspace_id, &page_id)
        .unwrap()
        .expect("authoritative document persisted");
    let mut node_c = build_named_node(&store_c, &workspace, &collab, "node-c");
    let (sync_c, vector_c) = node_c
        .cluster_crdt_sync(&page_id, None)
        .expect("new node initializes from shared storage");
    let (_, vector_b_final) = node_b.cluster_crdt_sync(&page_id, None).unwrap();
    assert_same_state_vector(&vector_c, &vector_b_final, "new node document");
    let client_c = Doc::new();
    apply_client_update(&client_c, &sync_c);
    assert_eq!(
        client_c
            .get_or_insert_text(format!("block:{block_id}"))
            .get_string(&client_c.transact()),
        "B Rest body plus ws"
    );
    assert!(!stored.is_empty());

    let reloaded = PostgresStore::open(&url)
        .unwrap()
        .load_workspace()
        .unwrap()
        .expect("durable workspace");
    assert_eq!(
        reloaded.page(&page_id).unwrap().blocks[0].text,
        "B Rest body plus ws"
    );

    let mut client = postgres::Client::connect(&url, postgres::NoTls).unwrap();
    client.batch_execute(TRUNCATE).unwrap();
}

#[test]
fn postgres_lease_acquisition_enforces_timeout_and_database_time() {
    let Some(url) = common::postgres_test_url() else {
        return;
    };
    reset_database(&url);
    let store = PostgresStore::open(&url).unwrap();
    let adapters = PostgresSharedAdapters::from_store(&store);
    let mut monitor = postgres::Client::connect(&url, postgres::NoTls).unwrap();
    let mut locker = monitor.transaction().unwrap();
    locker
        .query_one(
            "SELECT pg_advisory_xact_lock(0, hashtext($1))",
            &[&"ws-timeout"],
        )
        .unwrap();
    let started = Instant::now();
    let error = adapters
        .acquire("ws-timeout", "node-a", Duration::from_millis(60))
        .unwrap_err();
    let elapsed = started.elapsed();
    assert_eq!(error.kind(), io::ErrorKind::TimedOut);
    assert!(
        elapsed >= Duration::from_millis(50),
        "lease acquisition must honor minimum timeout: {elapsed:?}"
    );
    assert!(
        elapsed < Duration::from_millis(300),
        "lease acquisition must not wait for a blocking advisory lock: {elapsed:?}"
    );
    locker.rollback().unwrap();

    let lease = adapters
        .acquire("ws-timeout", "node-a", Duration::from_millis(500))
        .unwrap();
    assert!(!lease.token().is_empty());
    let db_now: i64 = monitor
        .query_one(
            "SELECT (extract(epoch FROM clock_timestamp()) * 1000)::bigint",
            &[],
        )
        .unwrap()
        .get(0);
    let expires: i64 = monitor
        .query_one(
            "SELECT expires_at_ms FROM cluster_workspace_leases WHERE workspace_id = 'ws-timeout'",
            &[],
        )
        .unwrap()
        .get(0);
    assert!(
        expires >= db_now && expires <= db_now + 62_000,
        "lease expiry must use database time: expires {expires}, database now {db_now}"
    );
    drop(lease);

    // Reacquisition by the same node identity always gets a distinct fence.
    let first = adapters
        .acquire("ws-same-node", "node-a", Duration::from_millis(100))
        .unwrap();
    let first_token = first.token().to_string();
    drop(first);
    let second = adapters
        .acquire("ws-same-node", "node-a", Duration::from_millis(100))
        .unwrap();
    assert_ne!(first_token, second.token());
    drop(second);
}

#[test]
fn postgres_lease_expiry_is_evaluated_after_row_lock_wait() {
    let Some(url) = common::postgres_test_url() else {
        return;
    };
    reset_database(&url);
    let store = PostgresStore::open(&url).unwrap();
    let adapters =
        PostgresSharedAdapters::from_store(&store).with_lease_ttl(Duration::from_millis(300));
    // Create the lease row that will be held by an external transaction.
    let initial = adapters
        .acquire("ws-row-wait", "node-a", Duration::from_millis(100))
        .unwrap();
    drop(initial);

    let lock = common::postgres_interleaving::DatabaseRowLock::hold(
        &url,
        "SELECT 1 FROM cluster_workspace_leases
         WHERE workspace_id = 'ws-row-wait' FOR UPDATE",
    );
    let acquire_adapters = adapters.clone();
    let thread = std::thread::spawn(move || {
        acquire_adapters.acquire("ws-row-wait", "node-a", Duration::from_secs(2))
    });
    // Hold the row longer than the lease TTL.
    std::thread::sleep(Duration::from_millis(550));
    lock.release();
    let lease = thread
        .join()
        .unwrap()
        .expect("acquire succeeds within caller timeout");
    let mut monitor = postgres::Client::connect(&url, postgres::NoTls).unwrap();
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
             WHERE workspace_id = $1",
            &[&"ws-row-wait"],
        )
        .unwrap()
        .get(0);
    assert!(
        expires > db_now,
        "acquire returned an already-expired lease: expires {expires}, db now {db_now}"
    );
    assert!(
        expires <= db_now + 400,
        "lease expiry must be based on fresh post-lock database time: expires {expires}, db now {db_now}"
    );
    adapters
        .commit_lease(&lease, 0)
        .expect("returned lease must be usable for commit");
    drop(lease);
}

#[test]
fn postgres_workspace_lease_survives_delayed_ownership_writes_and_deadline() {
    use ion_of_notes::cluster::ClusterWriteContext;
    use ion_of_notes::store::ClusterCrdtChanges;

    let Some(url) = common::postgres_test_url() else {
        return;
    };
    reset_database(&url);
    let mut workspace = Workspace::seed("lease delayed writes");
    workspace.version = 3;
    let mut collab = CollabState::new();
    collab.version = 2;
    let setup = PostgresStore::open(&url).unwrap();
    setup.persist_snapshots(&workspace, &collab).unwrap();
    let store = PostgresStore::open(&url).unwrap();
    let adapters =
        PostgresSharedAdapters::from_store(&store).with_lease_ttl(Duration::from_millis(1500));
    let workspace_id = workspace.settings.id.clone();

    // Delayed INSERT: table lock allows the ownership SELECT but blocks the
    // INSERT longer than the lease lifetime while staying inside deadline.
    let lock = common::postgres_interleaving::DatabaseRowLock::hold(
        &url,
        "LOCK TABLE cluster_workspace_leases IN SHARE MODE",
    );
    let acquire_adapters = adapters.clone();
    let acquire_workspace = workspace_id.clone();
    let thread = std::thread::spawn(move || {
        acquire_adapters.acquire(&acquire_workspace, "node-a", Duration::from_secs(3))
    });
    common::postgres_interleaving::wait_for_blocked_sessions(
        &url,
        1,
        "INSERT INTO cluster_workspace_leases",
        Duration::from_secs(2),
    );
    std::thread::sleep(Duration::from_millis(1700));
    lock.release();
    let lease = thread.join().unwrap().expect("delayed insert acquire");
    let mut monitor = postgres::Client::connect(&url, postgres::NoTls).unwrap();
    let db_now: i64 = monitor
        .query_one(
            "SELECT (extract(epoch FROM clock_timestamp()) * 1000)::bigint",
            &[],
        )
        .unwrap()
        .get(0);
    let expires: i64 = monitor
        .query_one(
            "SELECT expires_at_ms FROM cluster_workspace_leases WHERE workspace_id = $1",
            &[&workspace_id],
        )
        .unwrap()
        .get(0);
    assert!(
        expires > db_now,
        "delayed insert returned expired lease: expires {expires}, db now {db_now}"
    );
    // The just-returned lease must authorize an actual fenced mutation.
    let context = ClusterWriteContext {
        workspace_id: workspace_id.clone(),
        node_id: "node-a".into(),
        lease_token: lease.token().to_string(),
        expected_workspace_revision: workspace.version,
        expected_collaboration_revision: collab.version,
    };
    store
        .persist_cluster_documents_fenced_scoped(
            &context,
            &workspace_id,
            Some(&workspace),
            &collab,
            &ClusterPublication {
                id: "lease-delayed-insert".into(),
                event: access_event("node-a", "lease delayed insert"),
            },
            None,
            &ClusterCrdtChanges::default(),
            &ClusterWriteScope::MetadataOnly,
        )
        .expect("successful acquisition must authorize an immediate mutation");
    adapters
        .commit_lease(&lease, workspace.version)
        .expect("delayed-insert lease must be usable for revision commit");
    drop(lease);

    // Delayed UPDATE of an existing released row.
    let seed = adapters
        .acquire("ws-delayed-update", "node-seed", Duration::from_secs(1))
        .unwrap();
    drop(seed);
    let lock = common::postgres_interleaving::DatabaseRowLock::hold(
        &url,
        "LOCK TABLE cluster_workspace_leases IN SHARE MODE",
    );
    let acquire_adapters = adapters.clone();
    let thread = std::thread::spawn(move || {
        acquire_adapters.acquire("ws-delayed-update", "node-b", Duration::from_secs(3))
    });
    common::postgres_interleaving::wait_for_blocked_sessions(
        &url,
        1,
        "UPDATE cluster_workspace_leases",
        Duration::from_secs(2),
    );
    std::thread::sleep(Duration::from_millis(1700));
    lock.release();
    let updated = thread.join().unwrap().expect("delayed update acquire");
    let db_now: i64 = monitor
        .query_one(
            "SELECT (extract(epoch FROM clock_timestamp()) * 1000)::bigint",
            &[],
        )
        .unwrap()
        .get(0);
    let expires: i64 = monitor
        .query_one(
            "SELECT expires_at_ms FROM cluster_workspace_leases WHERE workspace_id = $1",
            &[&"ws-delayed-update"],
        )
        .unwrap()
        .get(0);
    assert!(
        expires > db_now,
        "delayed update returned expired lease: expires {expires}, db now {db_now}"
    );
    adapters
        .commit_lease(&updated, 0)
        .expect("delayed-update lease must be usable for commit");
    drop(updated);

    // Reacquisition by the same node after release gets a distinct token.
    let first = adapters
        .acquire("ws-reacquire", "node-c", Duration::from_secs(1))
        .unwrap();
    let first_token = first.token().to_string();
    drop(first);
    let second = adapters
        .acquire("ws-reacquire", "node-c", Duration::from_secs(1))
        .unwrap();
    assert_ne!(second.token(), first_token);
    adapters.commit_lease(&second, 0).unwrap();
    drop(second);

    // A blocked ownership write whose budget expires must time out, leave no
    // ownership behind, and return within the caller budget.
    let lock = common::postgres_interleaving::DatabaseRowLock::hold(
        &url,
        "LOCK TABLE cluster_workspace_leases IN SHARE MODE",
    );
    let started = Instant::now();
    let error = adapters
        .acquire("ws-delayed-timeout", "node-d", Duration::from_millis(150))
        .unwrap_err();
    let elapsed = started.elapsed();
    assert_eq!(error.kind(), io::ErrorKind::TimedOut);
    assert!(
        elapsed < Duration::from_millis(700),
        "blocked ownership write exceeded deadline: {elapsed:?}"
    );
    lock.release();
    let owner_rows: i64 = monitor
        .query_one(
            "SELECT COUNT(*) FROM cluster_workspace_leases WHERE workspace_id = $1",
            &[&"ws-delayed-timeout"],
        )
        .unwrap()
        .get(0);
    assert_eq!(owner_rows, 0, "timed-out insert must not leave ownership");

    monitor.batch_execute(TRUNCATE).unwrap();
}

#[test]
fn postgres_subscription_initialization_propagates_sequence_lookup_failure() {
    let Some(url) = common::postgres_test_url() else {
        return;
    };
    reset_database(&url);
    let store = PostgresStore::open(&url).unwrap();
    let adapters = PostgresSharedAdapters::from_store(&store);
    let mut client = postgres::Client::connect(&url, postgres::NoTls).unwrap();
    client
        .batch_execute(
            "ALTER TABLE cluster_event_sequences
             RENAME TO cluster_event_sequences_unavailable",
        )
        .unwrap();
    let result = adapters.subscribe("ws-subscribe-init");
    client
        .batch_execute(
            "ALTER TABLE cluster_event_sequences_unavailable
             RENAME TO cluster_event_sequences",
        )
        .unwrap();
    let error = result.expect_err("subscribe must propagate latest_seq lookup failure");
    assert_eq!(error.kind(), io::ErrorKind::Other);
    // The same adapter subscribes normally once the sequence table is back.
    let receiver = adapters.subscribe("ws-subscribe-init").unwrap();
    drop(receiver);
}

#[test]
fn postgres_subscription_reset_requires_gap_and_delivers_current_cursor_events() {
    let Some(url) = common::postgres_test_url() else {
        return;
    };
    reset_database(&url);
    let store = PostgresStore::open(&url).unwrap();
    let producer = PostgresSharedAdapters::from_store(&store).with_event_capacity(3);
    let consumer = PostgresSharedAdapters::from_store(&store)
        .with_event_capacity(3)
        .with_subscribe_poll(Duration::from_millis(10));
    for reason in ["one", "two", "three", "four", "five"] {
        producer
            .publish("ws-reset", access_event("node-a", reason))
            .unwrap();
    }
    // The consumer's known cursor (1) is outside the retained range (3..=5).
    let mut gapped = consumer.subscribe_from("ws-reset", 1).unwrap();
    let mut reset = None;
    for _ in 0..300 {
        match gapped.try_recv() {
            Ok(ClusterSubscriptionEvent::ResetRequired { latest_seq }) => {
                reset = Some(latest_seq);
                break;
            }
            Ok(ClusterSubscriptionEvent::Event(envelope)) => {
                panic!("gapped subscription delivered an event instead of a reset: {envelope:?}");
            }
            Err(_) => std::thread::sleep(Duration::from_millis(10)),
        }
    }
    assert_eq!(reset, Some(5));
    // After reset the subscriber resumes from the reported latest sequence.
    producer
        .publish("ws-reset", access_event("node-a", "six"))
        .unwrap();
    let mut received = Vec::new();
    for _ in 0..300 {
        match gapped.try_recv() {
            Ok(ClusterSubscriptionEvent::Event(envelope)) => {
                received.push(envelope.seq);
                break;
            }
            Ok(ClusterSubscriptionEvent::ResetRequired { .. }) => {
                panic!("subscription reset repeated without another gap");
            }
            Err(_) => std::thread::sleep(Duration::from_millis(10)),
        }
    }
    assert_eq!(received, vec![6]);

    // A current subscriber receives new events and never a spurious reset.
    let mut current = consumer.subscribe_from("ws-reset", 6).unwrap();
    producer
        .publish("ws-reset", access_event("node-a", "seven"))
        .unwrap();
    let mut delivered = Vec::new();
    for _ in 0..300 {
        match current.try_recv() {
            Ok(ClusterSubscriptionEvent::Event(envelope)) => {
                delivered.push(envelope.seq);
                break;
            }
            Ok(ClusterSubscriptionEvent::ResetRequired { .. }) => {
                panic!("caught-up subscriber must not receive a reset");
            }
            Err(_) => std::thread::sleep(Duration::from_millis(10)),
        }
    }
    assert_eq!(delivered, vec![7]);
    // The retained events remain (4..=7) so cursor 6 is still inside range.
    let page = producer.resume("ws-reset", 6, 10).unwrap();
    assert!(!page.reset_required);
    assert_eq!(
        page.events
            .iter()
            .map(|event| event.seq)
            .collect::<Vec<_>>(),
        vec![7]
    );
    let mut client = postgres::Client::connect(&url, postgres::NoTls).unwrap();
    client.batch_execute(TRUNCATE).unwrap();
}

#[test]
fn postgres_cursor_ahead_of_latest_sequence_requires_reset() {
    let Some(url) = common::postgres_test_url() else {
        return;
    };
    reset_database(&url);
    let store = PostgresStore::open(&url).unwrap();
    let producer = PostgresSharedAdapters::from_store(&store);
    let consumer =
        PostgresSharedAdapters::from_store(&store).with_subscribe_poll(Duration::from_millis(10));
    producer
        .publish("ws-ahead", access_event("node-a", "only"))
        .unwrap();

    let ahead = producer.resume("ws-ahead", 10, 10).unwrap();
    assert!(
        ahead.reset_required,
        "cursor 10 ahead of latest {} must require reset; events {:?}",
        ahead.latest_seq, ahead.events
    );
    assert!(ahead.events.is_empty());
    assert_eq!(ahead.latest_seq, 1);
    let current = producer.resume("ws-ahead", 1, 10).unwrap();
    assert!(!current.reset_required);
    assert!(current.events.is_empty());
    let before = producer.resume("ws-ahead", 0, 10).unwrap();
    assert!(!before.reset_required);
    assert_eq!(before.events.len(), 1);

    // A subscription initialized from an ahead cursor must emit a reset and
    // then resume from the authoritative latest sequence.
    let mut subscription = consumer.subscribe_from("ws-ahead", 10).unwrap();
    let mut reset = None;
    for _ in 0..300 {
        match subscription.try_recv() {
            Ok(ClusterSubscriptionEvent::ResetRequired { latest_seq }) => {
                reset = Some(latest_seq);
                break;
            }
            Ok(ClusterSubscriptionEvent::Event(envelope)) => {
                panic!("ahead cursor delivered an event instead of reset: {envelope:?}");
            }
            Err(_) => std::thread::sleep(Duration::from_millis(10)),
        }
    }
    assert_eq!(reset, Some(1));
    producer
        .publish("ws-ahead", access_event("node-a", "after reset"))
        .unwrap();
    let mut delivered = Vec::new();
    for _ in 0..300 {
        match subscription.try_recv() {
            Ok(ClusterSubscriptionEvent::Event(envelope)) => {
                delivered.push(envelope.seq);
                break;
            }
            Ok(ClusterSubscriptionEvent::ResetRequired { .. }) => {
                panic!("ahead cursor reset repeated without another gap");
            }
            Err(_) => std::thread::sleep(Duration::from_millis(10)),
        }
    }
    assert_eq!(delivered, vec![2]);
    let mut client = postgres::Client::connect(&url, postgres::NoTls).unwrap();
    client.batch_execute(TRUNCATE).unwrap();
}

#[test]
fn postgres_contention_deadline_preserves_existing_ownership_rows() {
    let Some(url) = common::postgres_test_url() else {
        return;
    };
    reset_database(&url);
    let store = PostgresStore::open(&url).unwrap();
    let adapters =
        PostgresSharedAdapters::from_store(&store).with_lease_ttl(Duration::from_millis(300));
    // Existing released row must stay released when a blocked UPDATE misses
    // its deadline and rolls back.
    let released = adapters
        .acquire("ws-released-timeout", "node-seed", Duration::from_secs(1))
        .unwrap();
    drop(released);
    // Existing active row must remain untouched by a timed-out contender.
    let long_lived =
        PostgresSharedAdapters::from_store(&store).with_lease_ttl(Duration::from_secs(10));
    let active = long_lived
        .acquire("ws-active-timeout", "node-owner", Duration::from_secs(1))
        .unwrap();
    let active_token = active.token().to_string();

    let lock = common::postgres_interleaving::DatabaseRowLock::hold(
        &url,
        "LOCK TABLE cluster_workspace_leases IN SHARE MODE",
    );
    let started = Instant::now();
    let released_error = adapters
        .acquire(
            "ws-released-timeout",
            "node-new",
            Duration::from_millis(120),
        )
        .unwrap_err();
    assert_eq!(released_error.kind(), io::ErrorKind::TimedOut);
    assert!(started.elapsed() < Duration::from_millis(800));
    let active_error = adapters
        .acquire("ws-active-timeout", "node-new", Duration::from_millis(120))
        .unwrap_err();
    assert_eq!(active_error.kind(), io::ErrorKind::TimedOut);
    lock.release();

    let mut client = postgres::Client::connect(&url, postgres::NoTls).unwrap();
    let (released_owner, released_expires): (String, i64) = client
        .query_one(
            "SELECT owner, expires_at_ms FROM cluster_workspace_leases
             WHERE workspace_id = 'ws-released-timeout'",
            &[],
        )
        .map(|row| (row.get(0), row.get(1)))
        .unwrap();
    assert!(released_owner.is_empty());
    assert_eq!(released_expires, 0);
    let (active_owner, active_row_token): (String, String) = client
        .query_one(
            "SELECT owner, token FROM cluster_workspace_leases
             WHERE workspace_id = 'ws-active-timeout'",
            &[],
        )
        .map(|row| (row.get(0), row.get(1)))
        .unwrap();
    assert_eq!(active_owner, "node-owner");
    assert_eq!(active_row_token, active_token);
    long_lived.commit_lease(&active, 0).unwrap();
    drop(active);
    client.batch_execute(TRUNCATE).unwrap();
}

#[test]
fn postgres_lease_acquisition_bounds_row_lock_waits_to_deadline() {
    let Some(url) = common::postgres_test_url() else {
        return;
    };
    reset_database(&url);
    let store = PostgresStore::open(&url).unwrap();
    let adapters =
        PostgresSharedAdapters::from_store(&store).with_lease_ttl(Duration::from_secs(30));
    let seed = adapters
        .acquire("ws-deadline-row", "node-seed", Duration::from_millis(100))
        .unwrap();
    drop(seed);

    let lock = common::postgres_interleaving::DatabaseRowLock::hold(
        &url,
        "SELECT 1 FROM cluster_workspace_leases
         WHERE workspace_id = 'ws-deadline-row' FOR UPDATE",
    );
    let started = Instant::now();
    let error = adapters
        .acquire("ws-deadline-row", "node-a", Duration::from_millis(100))
        .unwrap_err();
    let elapsed = started.elapsed();
    assert_eq!(error.kind(), io::ErrorKind::TimedOut);
    assert!(
        elapsed >= Duration::from_millis(70),
        "acquisition returned before its timeout budget: {elapsed:?}"
    );
    assert!(
        elapsed < Duration::from_millis(300),
        "row-lock contention exceeded the acquisition deadline: {elapsed:?}"
    );
    lock.release();

    let mut blocker = postgres::Client::connect(&url, postgres::NoTls).unwrap();
    let owner: String = blocker
        .query_one(
            "SELECT owner FROM cluster_workspace_leases WHERE workspace_id = $1",
            &[&"ws-deadline-row"],
        )
        .unwrap()
        .get(0);
    assert!(
        owner.is_empty(),
        "timed-out acquisition must not leave ownership behind: {owner:?}"
    );
    let lease = adapters
        .acquire("ws-deadline-row", "node-a", Duration::from_millis(500))
        .unwrap();
    adapters
        .commit_lease(&lease, 0)
        .expect("acquisition after contention must return a usable lease");
    drop(lease);
}
