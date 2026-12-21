//! PostgreSQL shared coordination adapters and multi-node server integration
//! (spec 472). The tests are opt-in: set `ION_OF_NOTES_POSTGRES_TEST_URL` to a
//! disposable database and run with `--test-threads=1`.

#![cfg(feature = "postgres")]

use ion_of_notes::auth::{Account, AuthStore, LoginInput, hash_password};
use ion_of_notes::cluster::{
    ClusterEvent, ClusterEventBus, ClusterPublication, ClusterWiring, ContentStore, EventEnvelope,
    PostgresSharedAdapters, RevisionCoordinator, WorkerCoordinator,
};
use ion_of_notes::collab::CollabState;
use ion_of_notes::model::{Page, PageDraft, Workspace, now_iso};
use ion_of_notes::server::{
    ApiRequest, ApiResponse, Envelope, Method, RequestTransport, WorkspaceServer,
};
use ion_of_notes::store::{ClusterDocumentStore, PostgresStore, SnapshotStore};
use std::io;
use std::sync::Arc;
use std::time::Duration;

const TRUNCATE: &str = "TRUNCATE workspace_meta, workspace_pages, workspace_blocks, collab, \
collab_versions, accounts, sessions, email_tokens, email_verified, cluster_publications, \
cluster_mutations, cluster_crdt_documents, cluster_workspace_leases, cluster_worker_leases, \
cluster_event_sequences, cluster_events, cluster_content_objects";

fn reset_database(url: &str) {
    let store = PostgresStore::open(url).expect("open migrations");
    drop(store);
    let mut client = postgres::Client::connect(url, postgres::NoTls).expect("postgres connect");
    client.batch_execute(TRUNCATE).expect("truncate");
}

fn access_event(node: &str, reason: &str) -> ClusterEvent {
    ClusterEvent::AccessChanged {
        node_id: node.into(),
        reason: reason.into(),
    }
}

fn login(server: &mut WorkspaceServer, email: &str, password: &str) -> String {
    let body = serde_json::to_string(&LoginInput {
        email: email.to_string(),
        password: password.to_string(),
    })
    .unwrap();
    let response = server.handle(
        &ApiRequest::new(Method::Post, "/api/v2/auth/login", Some(body))
            .with_header("ion-of-notes-version", "2026-11-08"),
    );
    assert_eq!(response.status, 200, "{}", response.body);
    let envelope: Envelope<ion_of_notes::auth::SessionResponse> =
        serde_json::from_str(&response.body).unwrap();
    envelope.data.expect("session").token
}

fn v1(token: &str, method: Method, path: &str, body: Option<String>) -> ApiRequest {
    ApiRequest::new(method, path, body).with_header("authorization", format!("Bearer {token}"))
}

fn v2(token: &str, method: Method, path: &str, body: Option<String>) -> ApiRequest {
    ApiRequest::new(method, path, body)
        .with_header("authorization", format!("Bearer {token}"))
        .with_header("ion-of-notes-version", "2026-11-08")
}

fn response_data<T: serde::de::DeserializeOwned>(response: &ApiResponse) -> T {
    let envelope: Envelope<T> = serde_json::from_str(&response.body).unwrap();
    envelope.data.expect("data")
}

fn apply_client_update(doc: &yrs::Doc, update: &[u8]) {
    use yrs::updates::decoder::Decode;
    use yrs::{Transact, Update};

    let mut txn = doc.transact_mut();
    txn.apply_update(Update::decode_v1(update).expect("decodable update"))
        .expect("apply update");
}

fn assert_same_state_vector(left: &[u8], right: &[u8], context: &str) {
    use yrs::StateVector;
    use yrs::updates::decoder::Decode;

    let entries = |bytes: &[u8]| {
        let vector = StateVector::decode_v1(bytes).expect("decodable state vector");
        let mut entries: Vec<_> = vector
            .iter()
            .map(|(client, clock)| (client.get(), *clock))
            .collect();
        entries.sort_unstable();
        entries
    };
    assert_eq!(entries(left), entries(right), "{context}");
}

#[test]
fn postgres_shared_adapters_coordinate_leases_workers_events_and_content() {
    let Ok(url) = std::env::var("ION_OF_NOTES_POSTGRES_TEST_URL") else {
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

    // Worker ownership is generation-fenced and expires for takeover.
    let first = revisions_a
        .claim("job", "node-a", 1_000, 500)
        .unwrap()
        .expect("first claim");
    assert_eq!(first.generation, 1);
    assert_eq!(
        revisions_b.owner("job", 1_100).unwrap().as_deref(),
        Some("node-a")
    );
    assert!(
        revisions_b
            .claim("job", "node-b", 1_100, 500)
            .unwrap()
            .is_none()
    );
    let renewed = revisions_a.renew(&first, 1_200, 500).unwrap().unwrap();
    assert_eq!(renewed.expires_at_ms, 1_700);
    assert!(
        revisions_b
            .claim("job", "node-b", 1_600, 500)
            .unwrap()
            .is_none()
    );
    let stolen = revisions_b
        .claim("job", "node-b", 1_800, 500)
        .unwrap()
        .expect("expired takeover");
    assert!(stolen.generation > first.generation);
    assert!(revisions_a.renew(&first, 1_850, 500).unwrap().is_none());
    revisions_a.release(&first).unwrap();
    assert_eq!(
        revisions_b.owner("job", 1_850).unwrap().as_deref(),
        Some("node-b")
    );
    revisions_b.release(&stolen).unwrap();
    assert!(revisions_b.owner("job", 1_850).unwrap().is_none());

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
    let received = (0..40)
        .find_map(|_| match subscription.try_recv() {
            Ok(EventEnvelope { seq: 3, .. }) => Some(3),
            _ => {
                std::thread::sleep(Duration::from_millis(50));
                None
            }
        })
        .expect("cross-node event subscription");
    assert_eq!(received, 3);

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

    let mut client = postgres::Client::connect(&url, postgres::NoTls).unwrap();
    client.batch_execute(TRUNCATE).unwrap();
}

fn build_named_node(
    postgres: &PostgresStore,
    workspace: &Workspace,
    collab: &CollabState,
    node_id: &str,
) -> WorkspaceServer {
    let shared = Arc::new(postgres.shared_adapters());
    let mut server = WorkspaceServer::with_stores_and_auth(
        workspace.clone(),
        collab.clone(),
        postgres.clone(),
        postgres.clone(),
        postgres.clone(),
    );
    server.use_cluster_document_store(postgres.clone());
    server.configure_rate_limits(1_000_000, 1_000_000, Duration::from_secs(60));
    server.attach_cluster(ClusterWiring::new(
        node_id,
        shared.clone(),
        shared.clone(),
        shared.clone(),
        shared,
    ));
    server
}

#[test]
fn postgres_multi_node_servers_share_rest_crdt_media_and_restart_state() {
    use yrs::updates::encoder::Encode as _;
    use yrs::{Doc, GetString, ReadTxn, Text, Transact};

    let Ok(url) = std::env::var("ION_OF_NOTES_POSTGRES_TEST_URL") else {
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
fn postgres_schema_v7_migrates_v6_content_rows_and_keeps_old_writers_compatible() {
    let Ok(url) = std::env::var("ION_OF_NOTES_POSTGRES_TEST_URL") else {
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
             ALTER TABLE cluster_content_objects DROP COLUMN IF EXISTS size_bytes;
             DELETE FROM schema_migrations WHERE version = 7",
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
    assert_eq!(version, 7);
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
