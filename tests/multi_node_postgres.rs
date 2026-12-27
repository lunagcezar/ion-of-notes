//! PostgreSQL shared coordination adapters and multi-node server integration
//! (spec 472). The tests are opt-in: set `ION_OF_NOTES_POSTGRES_TEST_URL` to a
//! disposable database and run with `--test-threads=1`.

#![cfg(feature = "postgres")]

mod common;

use ion_of_notes::auth::{Account, AuthStore, LoginInput, hash_password};
use ion_of_notes::cluster::{
    ClusterEvent, ClusterEventBus, ClusterMutationIdentity, ClusterMutationOutcome,
    ClusterPublication, ClusterSubscriptionEvent, ClusterWiring, ClusterWriteContext,
    ClusterWriteScope, ContentStore, EventEnvelope, PostgresSharedAdapters, RevisionCoordinator,
    WorkerCoordinator,
};
use ion_of_notes::collab::CollabState;
use ion_of_notes::model::{
    Annotations, Block, BlockColors, BlockKind, BlockReaction, ImageAsset, ImageAssetKind,
    ImageBlock, ImageCrop, Mention, Page, PageDraft, RichText, Workspace, now_iso,
};
use ion_of_notes::server::{
    ApiRequest, ApiResponse, Envelope, Method, RequestTransport, WorkspaceServer,
};
use ion_of_notes::store::{ClusterCrdtChanges, ClusterDocumentStore, PostgresStore, SnapshotStore};
use std::collections::HashMap;
use std::io;
use std::sync::{Arc, Barrier, Mutex};
use std::time::{Duration, Instant};

const TRUNCATE: &str = "TRUNCATE workspace_meta, workspace_pages, workspace_blocks, collab, \
collab_versions, accounts, sessions, email_tokens, email_verified, cluster_publications, \
cluster_mutations, cluster_crdt_documents, cluster_workspace_leases, cluster_worker_leases, \
cluster_event_sequences, cluster_events, cluster_event_publications, cluster_content_objects";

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
    assert!(renewed.expires_at_ms >= first.expires_at_ms);
    revisions_a.release(&first).unwrap();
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
    revisions_a.release(&first).unwrap();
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

fn build_named_node(
    postgres: &PostgresStore,
    workspace: &Workspace,
    collab: &CollabState,
    node_id: &str,
) -> WorkspaceServer {
    build_named_node_with_ttl(postgres, workspace, collab, node_id, None)
}

fn build_named_node_with_ttl(
    postgres: &PostgresStore,
    workspace: &Workspace,
    collab: &CollabState,
    node_id: &str,
    lease_ttl: Option<Duration>,
) -> WorkspaceServer {
    let mut adapters = postgres.shared_adapters();
    if let Some(ttl) = lease_ttl {
        adapters = adapters.with_lease_ttl(ttl);
    }
    let shared = Arc::new(adapters);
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
             DELETE FROM schema_migrations WHERE version IN (7, 8, 9, 10, 11, 12, 13, 14, 15)",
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
    assert_eq!(version, 15);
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
fn postgres_expired_writer_cannot_persist_documents_crdt_or_collab() {
    let Some(url) = common::postgres_test_url() else {
        return;
    };
    reset_database(&url);
    let workspace = Workspace::seed("fencing");
    let workspace_id = workspace.settings.id.clone();
    let mut collab = CollabState::new();
    collab.version = 4;
    let setup = PostgresStore::open(&url).unwrap();
    setup.persist_snapshots(&workspace, &collab).unwrap();
    let store_a = PostgresStore::open(&url).unwrap();
    let store_b = PostgresStore::open(&url).unwrap();
    let revisions_a =
        PostgresSharedAdapters::from_store(&store_a).with_lease_ttl(Duration::from_millis(80));
    let revisions_b =
        PostgresSharedAdapters::from_store(&store_b).with_lease_ttl(Duration::from_millis(5_000));
    let lease_a = revisions_a
        .acquire(&workspace_id, "node-a", Duration::from_millis(200))
        .unwrap();
    let stale_context = ClusterWriteContext {
        workspace_id: workspace_id.clone(),
        node_id: "node-a".into(),
        lease_token: lease_a.token().to_string(),
        expected_workspace_revision: workspace.version,
        expected_collaboration_revision: collab.version,
    };
    std::thread::sleep(Duration::from_millis(130));
    let lease_b = revisions_b
        .acquire(&workspace_id, "node-b", Duration::from_millis(500))
        .unwrap();
    let context_b = ClusterWriteContext {
        workspace_id: workspace_id.clone(),
        node_id: "node-b".into(),
        lease_token: lease_b.token().to_string(),
        expected_workspace_revision: workspace.version,
        expected_collaboration_revision: collab.version,
    };
    let mut newer_workspace = workspace.clone();
    newer_workspace.bump_version();
    newer_workspace.page_mut("p-home").unwrap().title = "newer".into();
    let mut newer_collab = collab.clone();
    newer_collab.version = collab.version + 1;
    let record_b = ClusterPublication {
        id: "pub-b".into(),
        event: access_event("node-b", "newer"),
    };
    store_b
        .persist_cluster_documents_fenced(
            &context_b,
            &workspace_id,
            Some(&newer_workspace),
            &newer_collab,
            &record_b,
            None,
            &ClusterCrdtChanges::default(),
        )
        .unwrap();
    let context_b_after = ClusterWriteContext {
        expected_workspace_revision: newer_workspace.version,
        expected_collaboration_revision: newer_collab.version,
        ..context_b.clone()
    };
    store_b
        .persist_cluster_crdt_document_fenced(
            &context_b_after,
            &workspace_id,
            "p-home",
            b"newer-document",
        )
        .unwrap();

    let mut stale_workspace = workspace.clone();
    stale_workspace.page_mut("p-home").unwrap().title = "stale".into();
    let stale_record = ClusterPublication {
        id: "pub-stale".into(),
        event: access_event("node-a", "stale"),
    };
    let stale_outcome = ClusterMutationOutcome {
        identity: ClusterMutationIdentity {
            id: "stale-mutation".into(),
            member_id: "m-owner".into(),
            fingerprint: "stale".into(),
        },
        workspace_revision: stale_workspace.version,
        collaboration_revision: collab.version,
    };
    let error = store_a
        .persist_cluster_documents_fenced(
            &stale_context,
            &workspace_id,
            Some(&stale_workspace),
            &collab,
            &stale_record,
            Some(&stale_outcome),
            &ClusterCrdtChanges {
                documents: vec![("p-home".into(), b"stale-document".to_vec())],
                removed: Vec::new(),
            },
        )
        .unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::PermissionDenied);

    // Even with the latest expected revisions, the expired token is fenced.
    let token_context = ClusterWriteContext {
        expected_workspace_revision: newer_workspace.version,
        expected_collaboration_revision: newer_collab.version,
        ..stale_context.clone()
    };
    let error = store_a
        .persist_cluster_documents_fenced(
            &token_context,
            &workspace_id,
            None,
            &collab,
            &stale_record,
            None,
            &ClusterCrdtChanges {
                documents: Vec::new(),
                removed: Vec::new(),
            },
        )
        .unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::PermissionDenied);
    let error = store_a
        .persist_cluster_crdt_document_fenced(
            &token_context,
            &workspace_id,
            "p-home",
            b"stale-document",
        )
        .unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::PermissionDenied);

    let loaded = store_b.load_workspace().unwrap().unwrap();
    assert_eq!(loaded.version, newer_workspace.version);
    assert_eq!(loaded.page("p-home").unwrap().title, "newer");
    let loaded_collab = store_b.load_collab().unwrap().unwrap();
    assert_eq!(loaded_collab.version, newer_collab.version);
    assert_eq!(
        store_b
            .load_cluster_crdt_document(&workspace_id, "p-home")
            .unwrap()
            .as_deref(),
        Some(&b"newer-document"[..])
    );
    let publications = store_b
        .pending_cluster_publications(&workspace_id, 10)
        .unwrap();
    assert_eq!(publications.len(), 1);
    assert_eq!(publications[0].id, "pub-b");
    assert!(
        store_b
            .cluster_mutation_outcome(&workspace_id, "m-owner", "stale-mutation")
            .unwrap()
            .is_none()
    );
    drop(lease_a);
    drop(lease_b);
}

#[test]
fn postgres_concurrent_mutations_reject_expired_writer_and_keep_acknowledged_pages() {
    let Some(url) = common::postgres_test_url() else {
        return;
    };
    reset_database(&url);
    let workspace = Workspace::seed("overlap");
    let collab = CollabState::new();
    let owner = collab.members[0].clone();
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
    let store_a = PostgresStore::open(&url).unwrap();
    let store_b = PostgresStore::open(&url).unwrap();
    let mut node_a = build_named_node_with_ttl(
        &store_a,
        &workspace,
        &collab,
        "node-a",
        Some(Duration::from_millis(300)),
    );
    let node_b = build_named_node_with_ttl(
        &store_b,
        &workspace,
        &collab,
        "node-b",
        Some(Duration::from_secs(5)),
    );
    let token = login(&mut node_a, &owner.email, "cluster-secret");
    let node_a = Arc::new(Mutex::new(node_a));
    let node_b = Arc::new(Mutex::new(node_b));

    let mut blocker = postgres::Client::connect(&url, postgres::NoTls).unwrap();
    let mut lock = blocker.transaction().unwrap();
    lock.query_one(
        "SELECT json FROM workspace_meta WHERE id = 1 FOR UPDATE",
        &[],
    )
    .unwrap();

    let node_a_thread = Arc::clone(&node_a);
    let token_a = token.clone();
    let a = std::thread::spawn(move || {
        node_a_thread.lock().unwrap().handle(&v1(
            &token_a,
            Method::Post,
            "/api/pages",
            Some(
                serde_json::to_string(&PageDraft {
                    title: "Page A".into(),
                    icon: "A".into(),
                    parent: None,
                })
                .unwrap(),
            ),
        ))
    });
    std::thread::sleep(Duration::from_millis(420));

    let node_b_thread = Arc::clone(&node_b);
    let token_b = token.clone();
    let b = std::thread::spawn(move || {
        node_b_thread.lock().unwrap().handle(&v1(
            &token_b,
            Method::Post,
            "/api/pages",
            Some(
                serde_json::to_string(&PageDraft {
                    title: "Page B".into(),
                    icon: "B".into(),
                    parent: None,
                })
                .unwrap(),
            ),
        ))
    });
    std::thread::sleep(Duration::from_millis(150));
    lock.rollback().unwrap();
    let response_a = a.join().unwrap();
    let response_b = b.join().unwrap();
    assert_eq!(response_b.status, 201, "{}", response_b.body);
    assert_ne!(response_a.status, 201, "{}", response_a.body);

    let reloaded = PostgresStore::open(&url)
        .unwrap()
        .load_workspace()
        .unwrap()
        .unwrap();
    assert!(reloaded.pages.iter().any(|page| page.title == "Page B"));
    assert!(!reloaded.pages.iter().any(|page| page.title == "Page A"));
    let acknowledged_pages = [("Page A", response_a.status), ("Page B", response_b.status)]
        .into_iter()
        .filter(|(_, status)| *status == 201)
        .count();
    let durable_pages = reloaded
        .pages
        .iter()
        .filter(|page| page.title == "Page A" || page.title == "Page B")
        .count();
    assert_eq!(durable_pages, acknowledged_pages);
    drop(store_a);
    drop(store_b);
}

#[test]
fn postgres_snapshots_use_one_committed_transaction_snapshot() {
    let Some(url) = common::postgres_test_url() else {
        return;
    };
    reset_database(&url);
    let mut workspace = Workspace::seed("snapshots");
    workspace.version = 10;
    workspace.page_mut("p-home").unwrap().title = "old".into();
    let page_id = workspace.pages[0].id.clone();
    let mut collab = CollabState::new();
    collab.record_version(&workspace.pages[0], "m-owner");
    collab.version = 10;
    let setup = PostgresStore::open(&url).unwrap();
    setup.persist_snapshots(&workspace, &collab).unwrap();
    let reader_store = Arc::new(PostgresStore::open(&url).unwrap());
    let monitor = Arc::new(Mutex::new(
        postgres::Client::connect(&url, postgres::NoTls).unwrap(),
    ));
    let mut writer = postgres::Client::connect(&url, postgres::NoTls).unwrap();
    let mut transaction = writer.transaction().unwrap();
    transaction
        .execute(
            "UPDATE workspace_meta SET json = json::jsonb || '{\"version\":11}'::jsonb WHERE id = 1",
            &[],
        )
        .unwrap();
    transaction
        .execute(
            "UPDATE collab SET json = json::jsonb || '{\"version\":11}'::jsonb WHERE id = 1",
            &[],
        )
        .unwrap();
    transaction
        .batch_execute("LOCK TABLE workspace_pages IN ACCESS EXCLUSIVE MODE")
        .unwrap();
    transaction
        .execute(
            "UPDATE workspace_pages
             SET json = json::jsonb || jsonb_build_object('title', $1::text)
             WHERE id = $2",
            &[&"new", &page_id],
        )
        .unwrap();
    transaction
        .batch_execute("LOCK TABLE collab_versions IN ACCESS EXCLUSIVE MODE")
        .unwrap();
    transaction
        .execute(
            "INSERT INTO collab_versions (page_id, version, title, actor, updated_at, snapshot)
             SELECT page_id, 999, title, actor, updated_at, snapshot
             FROM collab_versions LIMIT 1",
            &[],
        )
        .unwrap();

    let reader_workspace = Arc::clone(&reader_store);
    let workspace_thread = std::thread::spawn(move || reader_workspace.load_workspace());
    let reader_collab = Arc::clone(&reader_store);
    let collab_thread = std::thread::spawn(move || reader_collab.load_collab());
    let reader_snapshot = Arc::clone(&reader_store);
    let snapshot_thread = std::thread::spawn(move || reader_snapshot.load_cluster_snapshot());

    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        let waiting: i64 = monitor
            .lock()
            .unwrap()
            .query_one(
                "SELECT COUNT(*) FROM pg_stat_activity
                 WHERE datname = current_database() AND wait_event_type = 'Lock'
                   AND (query LIKE '%workspace_pages%' OR query LIKE '%collab_versions%')",
                &[],
            )
            .unwrap()
            .get(0);
        if waiting >= 3 {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "snapshot readers did not block on the writer locks ({waiting})"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    transaction.commit().unwrap();
    let old_workspace = workspace_thread.join().unwrap().unwrap().unwrap();
    assert_eq!(old_workspace.version, 10);
    assert_eq!(old_workspace.page("p-home").unwrap().title, "old");
    let old_collab = collab_thread.join().unwrap().unwrap().unwrap();
    assert_eq!(old_collab.version, 10);
    assert!(
        old_collab
            .versions
            .iter()
            .all(|version| version.version != 999),
        "collaboration history must match the metadata snapshot"
    );
    let old_snapshot = snapshot_thread.join().unwrap().unwrap().unwrap();
    assert_eq!(old_snapshot.workspace.version, 10);
    assert_eq!(old_snapshot.workspace.page("p-home").unwrap().title, "old");
    assert_eq!(old_snapshot.collaboration.version, 10);
    assert!(
        old_snapshot
            .collaboration
            .versions
            .iter()
            .all(|version| version.version != 999)
    );

    let newest = reader_store.load_workspace().unwrap().unwrap();
    assert_eq!(newest.version, 11);
    assert_eq!(newest.page("p-home").unwrap().title, "new");
    let newest_collab = reader_store.load_collab().unwrap().unwrap();
    assert_eq!(newest_collab.version, 11);
    assert!(
        newest_collab
            .versions
            .iter()
            .any(|version| version.version == 999)
    );
}

#[test]
fn postgres_projection_pairs_snapshot_and_revisions_in_one_transaction() {
    let Some(url) = common::postgres_test_url() else {
        return;
    };
    reset_database(&url);
    let mut workspace = Workspace::seed("projection snapshot");
    workspace.version = 5;
    workspace.page_mut("p-home").unwrap().title = "Before".into();
    let mut collab = CollabState::new();
    collab.version = 2;
    let setup = PostgresStore::open(&url).unwrap();
    setup.persist_snapshots(&workspace, &collab).unwrap();
    let store = PostgresStore::open(&url).unwrap();

    let projection = store
        .load_cluster_projection()
        .unwrap()
        .expect("coherent projection snapshot");
    assert_eq!(projection.snapshot.workspace.version, 5);
    assert_eq!(projection.snapshot.collaboration.version, 2);
    assert_eq!(
        projection.snapshot.workspace.page("p-home").unwrap().title,
        "Before"
    );
    assert_eq!(projection.revisions.workspace, 5);
    assert_eq!(projection.revisions.collaboration, 2);
    assert_eq!(
        store.load_cluster_revisions().unwrap().as_ref(),
        Some(&projection.revisions),
        "projection revisions must be read from the same committed snapshot"
    );

    let adapters = PostgresSharedAdapters::from_store(&store);
    let workspace_id = workspace.settings.id.clone();
    let lease = adapters
        .acquire(&workspace_id, "node-a", Duration::from_secs(1))
        .unwrap();
    let context = ClusterWriteContext {
        workspace_id: workspace_id.clone(),
        node_id: "node-a".into(),
        lease_token: lease.token().to_string(),
        expected_workspace_revision: 5,
        expected_collaboration_revision: 2,
    };
    let mut next_workspace = workspace.clone();
    next_workspace.version = 6;
    next_workspace.page_mut("p-home").unwrap().title = "After".into();
    let mut next_collab = collab.clone();
    next_collab.version = 3;
    next_collab.invite(ion_of_notes::collab::MemberDraft {
        name: "Projection Peer".into(),
        email: "projection@workspace.local".into(),
        role: ion_of_notes::collab::Role::Guest,
    });
    let committed = store
        .persist_cluster_documents_fenced_scoped_revisions(
            &context,
            &workspace_id,
            Some(&next_workspace),
            &next_collab,
            &ClusterPublication {
                id: "projection-write".into(),
                event: access_event("node-a", "projection write"),
            },
            None,
            &ClusterCrdtChanges::default(),
            &ClusterWriteScope::Full,
        )
        .unwrap()
        .expect("fenced write reports committed revisions");
    assert_eq!(committed.workspace, 6);
    assert_eq!(committed.collaboration, 3);
    assert_eq!(
        store.load_cluster_revisions().unwrap().as_ref(),
        Some(&committed)
    );
    let reloaded = store.load_cluster_projection().unwrap().unwrap();
    assert_eq!(reloaded.revisions, committed);
    assert_eq!(reloaded.snapshot.workspace.version, 6);
    assert_eq!(
        reloaded.snapshot.workspace.page("p-home").unwrap().title,
        "After"
    );
    assert_eq!(reloaded.snapshot.collaboration.version, 3);
    assert!(
        reloaded
            .snapshot
            .collaboration
            .members
            .iter()
            .any(|member| member.email == "projection@workspace.local")
    );
    adapters.commit_lease(&lease, 6).unwrap();
    drop(lease);
    let mut client = postgres::Client::connect(&url, postgres::NoTls).unwrap();
    client.batch_execute(TRUNCATE).unwrap();
}

#[test]
fn postgres_same_logical_collaboration_revision_cannot_overwrite_authoritative_state() {
    use ion_of_notes::collab::{MemberDraft, Role};

    let Some(url) = common::postgres_test_url() else {
        return;
    };
    reset_database(&url);
    let mut workspace = Workspace::seed("collab generation");
    workspace.version = 1;
    let mut collab = CollabState::new();
    collab.version = 4;
    let setup = PostgresStore::open(&url).unwrap();
    setup.persist_snapshots(&workspace, &collab).unwrap();
    let store = PostgresStore::open(&url).unwrap();
    let adapters = PostgresSharedAdapters::from_store(&store);
    let workspace_id = workspace.settings.id.clone();
    let lease = adapters
        .acquire(&workspace_id, "node-a", Duration::from_secs(1))
        .unwrap();
    let context = ClusterWriteContext {
        workspace_id: workspace_id.clone(),
        node_id: "node-a".into(),
        lease_token: lease.token().to_string(),
        expected_workspace_revision: 1,
        expected_collaboration_revision: 4,
    };
    let mut same_version = collab.clone();
    same_version.invite(MemberDraft {
        name: "Same Version".into(),
        email: "same-version@workspace.local".into(),
        role: Role::Guest,
    });
    assert_eq!(same_version.version, 4);
    let outcome = ClusterMutationOutcome {
        identity: ClusterMutationIdentity {
            id: "collab-stale".into(),
            member_id: "m-owner".into(),
            fingerprint: "stale".into(),
        },
        workspace_revision: 1,
        collaboration_revision: 4,
    };
    let rejected = store
        .persist_cluster_documents_fenced(
            &context,
            &workspace_id,
            None,
            &same_version,
            &ClusterPublication {
                id: "stale-collab".into(),
                event: access_event("node-a", "stale collaboration"),
            },
            Some(&outcome),
            &ClusterCrdtChanges::default(),
        )
        .unwrap_err();
    assert_eq!(
        rejected.kind(),
        io::ErrorKind::PermissionDenied,
        "same-logical-version collaboration change must be rejected: {rejected}"
    );
    let unchanged = store.load_collab().unwrap().unwrap();
    assert_eq!(unchanged.version, 4);
    assert!(
        unchanged
            .members
            .iter()
            .all(|member| member.email != "same-version@workspace.local")
    );
    assert!(
        store
            .pending_cluster_publications(&workspace_id, 10)
            .unwrap()
            .is_empty()
    );
    assert!(
        store
            .cluster_mutation_outcome(&workspace_id, "m-owner", "collab-stale")
            .unwrap()
            .is_none()
    );

    // Advancing the authoritative generation accepts the mutation.
    let mut advanced = same_version.clone();
    advanced.version = 5;
    store
        .persist_cluster_documents_fenced(
            &context,
            &workspace_id,
            None,
            &advanced,
            &ClusterPublication {
                id: "accepted-collab".into(),
                event: access_event("node-a", "accepted collaboration"),
            },
            None,
            &ClusterCrdtChanges::default(),
        )
        .expect("advanced collaboration revision is accepted");
    let stored = store.load_collab().unwrap().unwrap();
    assert_eq!(stored.version, 5);
    assert!(
        stored
            .members
            .iter()
            .any(|member| member.email == "same-version@workspace.local")
    );
    store
        .acknowledge_cluster_publication(&workspace_id, "accepted-collab")
        .unwrap();

    // A workspace-only write with identical collaboration metadata and the
    // same collaboration revision remains valid (including retries).
    let context_after = ClusterWriteContext {
        expected_workspace_revision: 1,
        expected_collaboration_revision: 5,
        ..context.clone()
    };
    let mut next_workspace = workspace.clone();
    next_workspace.version = 2;
    next_workspace.page_mut("p-home").unwrap().title = "Workspace only".into();
    store
        .persist_cluster_documents_fenced(
            &context_after,
            &workspace_id,
            Some(&next_workspace),
            &advanced,
            &ClusterPublication {
                id: "workspace-only".into(),
                event: access_event("node-a", "workspace only"),
            },
            None,
            &ClusterCrdtChanges::default(),
        )
        .expect("unchanged collaboration metadata may accompany a workspace write");
    store
        .acknowledge_cluster_publication(&workspace_id, "workspace-only")
        .unwrap();

    // A different collaboration body reusing revision 5 is still rejected.
    let mut conflicting = advanced.clone();
    conflicting.invite(MemberDraft {
        name: "Conflicting".into(),
        email: "conflict@workspace.local".into(),
        role: Role::Guest,
    });
    let context_conflict = ClusterWriteContext {
        expected_workspace_revision: 2,
        expected_collaboration_revision: 5,
        ..context
    };
    let rejected = store
        .persist_cluster_documents_fenced(
            &context_conflict,
            &workspace_id,
            None,
            &conflicting,
            &ClusterPublication {
                id: "conflicting-collab".into(),
                event: access_event("node-a", "conflicting collaboration"),
            },
            None,
            &ClusterCrdtChanges::default(),
        )
        .unwrap_err();
    assert_eq!(rejected.kind(), io::ErrorKind::PermissionDenied);
    let final_collab = store.load_collab().unwrap().unwrap();
    assert_eq!(final_collab, stored);
    assert_eq!(
        store
            .load_workspace()
            .unwrap()
            .unwrap()
            .page("p-home")
            .unwrap()
            .title,
        "Workspace only"
    );
    drop(lease);
    let mut client = postgres::Client::connect(&url, postgres::NoTls).unwrap();
    client.batch_execute(TRUNCATE).unwrap();
}

#[test]
fn postgres_cross_node_matrix_preserves_state_across_unrelated_writes_and_restart() {
    use ion_of_notes::collab::{Access, MemberDraft, Role, Share};
    use ion_of_notes::model::{CommentInput, ParentDto, RichText};
    use yrs::updates::decoder::Decode;
    use yrs::{Doc, GetString, ReadTxn, StateVector, Text, Transact, Update};

    let Some(url) = common::postgres_test_url() else {
        return;
    };
    reset_database(&url);
    let workspace = Workspace::seed("cross-node matrix");
    let collab = CollabState::new();
    let owner = collab.members[0].clone();
    let initial_page = workspace.page("p-home").unwrap().clone();
    let block_id = initial_page.blocks[0].id.clone();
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
    let store_a = PostgresStore::open(&url).unwrap();
    let store_b = PostgresStore::open(&url).unwrap();
    let mut node_a = build_named_node(&store_a, &workspace, &collab, "node-a");
    let mut node_b = build_named_node(&store_b, &workspace, &collab, "node-b");
    let token = login(&mut node_a, &owner.email, "cluster-secret");
    for node in [&mut node_a, &mut node_b] {
        assert_eq!(
            node.handle(&v1(&token, Method::Get, "/api/pages", None))
                .status,
            200
        );
    }
    let unrelated_page = |title: &str| {
        let mut page = initial_page.clone();
        page.title = title.into();
        page
    };

    // Membership on B, unrelated write on stale A.
    let invited = node_b.handle(&v2(
        &token,
        Method::Post,
        "/api/v2/members",
        Some(
            serde_json::to_string(&MemberDraft {
                name: "Cross Node Peer".into(),
                email: "cross-node@workspace.local".into(),
                role: Role::Guest,
            })
            .unwrap(),
        ),
    ));
    assert_eq!(invited.status, 201, "{}", invited.body);
    let page = unrelated_page("After membership");
    assert_eq!(
        node_a
            .handle(&v1(
                &token,
                Method::Patch,
                "/api/pages/p-home",
                Some(serde_json::to_string(&page).unwrap()),
            ))
            .status,
        200
    );
    assert!(
        store_a
            .load_collab()
            .unwrap()
            .unwrap()
            .members
            .iter()
            .any(|member| member.email == "cross-node@workspace.local"),
        "cross-node membership lost after unrelated write"
    );

    // Sharing on A, unrelated write on B.
    let share = Share {
        page_id: "p-home".into(),
        subject: "m-guest-1".into(),
        access: Access::Edit,
    };
    let shared = node_a.handle(&v2(
        &token,
        Method::Put,
        "/api/v2/shares",
        Some(serde_json::to_string(&share).unwrap()),
    ));
    assert_eq!(shared.status, 200, "{}", shared.body);
    let page = unrelated_page("After share");
    assert_eq!(
        node_b
            .handle(&v1(
                &token,
                Method::Patch,
                "/api/pages/p-home",
                Some(serde_json::to_string(&page).unwrap()),
            ))
            .status,
        200
    );
    assert!(
        store_b
            .load_collab()
            .unwrap()
            .unwrap()
            .shares
            .iter()
            .any(|saved| saved == &share)
    );

    // Account profile on B, unrelated write on A.
    let profile = node_b.handle(&v2(
        &token,
        Method::Patch,
        "/api/v2/auth/account",
        Some(serde_json::json!({ "name": "Cross Node Owner" }).to_string()),
    ));
    assert_eq!(profile.status, 200, "{}", profile.body);
    let page = unrelated_page("After account");
    assert_eq!(
        node_a
            .handle(&v1(
                &token,
                Method::Patch,
                "/api/pages/p-home",
                Some(serde_json::to_string(&page).unwrap()),
            ))
            .status,
        200
    );
    assert!(
        store_a
            .load_collab()
            .unwrap()
            .unwrap()
            .members
            .iter()
            .any(|member| member.id == owner.id && member.name == "Cross Node Owner")
    );

    // Comment on B, unrelated write on A.
    let comment = CommentInput {
        parent: ParentDto::Page {
            page_id: "p-home".into(),
        },
        discussion_id: None,
        property_id: None,
        anchor: None,
        rich_text: vec![RichText::text("Cross-node comment")],
        attachments: Vec::new(),
        display_name: None,
    };
    let created = node_b.handle(&v2(
        &token,
        Method::Post,
        "/api/v2/comments",
        Some(serde_json::to_string(&comment).unwrap()),
    ));
    assert_eq!(created.status, 201, "{}", created.body);
    let page = unrelated_page("After comment");
    assert_eq!(
        node_a
            .handle(&v1(
                &token,
                Method::Patch,
                "/api/pages/p-home",
                Some(serde_json::to_string(&page).unwrap()),
            ))
            .status,
        200
    );
    assert!(
        store_a
            .load_workspace()
            .unwrap()
            .unwrap()
            .comments
            .iter()
            .any(|item| item
                .rich_text
                .iter()
                .any(|text| text.plain_text() == "Cross-node comment"))
    );

    // Workspace replacement on B, unrelated write on A.
    let mut replaced = store_a.load_workspace().unwrap().unwrap();
    replaced.name = "Cross-node workspace".into();
    let response = node_b.handle(&v2(
        &token,
        Method::Put,
        "/api/v2/workspace",
        Some(serde_json::to_string(&replaced).unwrap()),
    ));
    assert_eq!(response.status, 200, "{}", response.body);
    let page = unrelated_page("After workspace");
    assert_eq!(
        node_a
            .handle(&v1(
                &token,
                Method::Patch,
                "/api/pages/p-home",
                Some(serde_json::to_string(&page).unwrap()),
            ))
            .status,
        200
    );
    let stored_workspace = store_a.load_workspace().unwrap().unwrap();
    assert_eq!(stored_workspace.name, "Cross-node workspace");
    assert_eq!(
        stored_workspace.page("p-home").unwrap().title,
        "After workspace"
    );

    // CRDT edit on B, unrelated write on A, convergence on both nodes.
    let (initial, _) = node_a.cluster_crdt_sync("p-home", None).unwrap();
    let client = Doc::new();
    let text_ref = client.get_or_insert_text(format!("block:{block_id}"));
    client
        .transact_mut()
        .apply_update(Update::decode_v1(&initial).unwrap())
        .unwrap();
    let length = text_ref.get_string(&client.transact()).len() as u32;
    let crdt_update = {
        let mut txn = client.transact_mut();
        text_ref.insert(&mut txn, length, " cross-node CRDT");
        txn.encode_diff_v1(&StateVector::default())
    };
    node_b
        .cluster_apply_crdt_update("p-home", &crdt_update, &owner.id)
        .expect("node B crdt update");
    let unrelated_draft = PageDraft {
        title: "Unrelated CRDT page".into(),
        icon: String::new(),
        parent: None,
    };
    let unrelated = node_a.handle(&v1(
        &token,
        Method::Post,
        "/api/pages",
        Some(serde_json::to_string(&unrelated_draft).unwrap()),
    ));
    assert_eq!(unrelated.status, 201, "{}", unrelated.body);
    let (node_b_state, _) = node_b.cluster_crdt_sync("p-home", None).unwrap();
    let doc_b = Doc::new();
    doc_b
        .transact_mut()
        .apply_update(Update::decode_v1(&node_b_state).unwrap())
        .unwrap();
    assert!(
        doc_b
            .get_or_insert_text(format!("block:{block_id}"))
            .get_string(&doc_b.transact())
            .contains("cross-node CRDT")
    );

    // Restart a fresh node and verify every cross-node mutation survives.
    let store_c = PostgresStore::open(&url).unwrap();
    let mut node_c = build_named_node(&store_c, &workspace, &collab, "node-c");
    assert_eq!(
        node_c
            .handle(&v1(&token, Method::Get, "/api/pages", None))
            .status,
        200
    );
    let final_collab = store_c.load_collab().unwrap().unwrap();
    assert!(
        final_collab
            .members
            .iter()
            .any(|member| member.email == "cross-node@workspace.local")
    );
    assert!(final_collab.shares.iter().any(|saved| saved == &share));
    assert!(
        final_collab
            .members
            .iter()
            .any(|member| member.id == owner.id && member.name == "Cross Node Owner")
    );
    let final_workspace = store_c.load_workspace().unwrap().unwrap();
    assert_eq!(final_workspace.name, "Cross-node workspace");
    assert_eq!(
        final_workspace.page("p-home").unwrap().title,
        "After workspace"
    );
    assert!(final_workspace.comments.iter().any(|item| {
        item.rich_text
            .iter()
            .any(|text| text.plain_text() == "Cross-node comment")
    }));
    let (restarted_crdt, _) = node_c.cluster_crdt_sync("p-home", None).unwrap();
    let doc_c = Doc::new();
    doc_c
        .transact_mut()
        .apply_update(Update::decode_v1(&restarted_crdt).unwrap())
        .unwrap();
    assert!(
        doc_c
            .get_or_insert_text(format!("block:{block_id}"))
            .get_string(&doc_c.transact())
            .contains("cross-node CRDT")
    );

    let mut client = postgres::Client::connect(&url, postgres::NoTls).unwrap();
    client.batch_execute(TRUNCATE).unwrap();
}

#[test]
fn postgres_incremental_persistence_only_updates_changed_rows() {
    let Some(url) = common::postgres_test_url() else {
        return;
    };
    reset_database(&url);
    let mut workspace = Workspace::seed("incremental");
    let collab = CollabState::new();
    let setup = PostgresStore::open(&url).unwrap();
    setup.persist_snapshots(&workspace, &collab).unwrap();
    let mut reader = postgres::Client::connect(&url, postgres::NoTls).unwrap();
    let page_times: HashMap<String, String> = reader
        .query("SELECT id, updated_at FROM workspace_pages", &[])
        .unwrap()
        .into_iter()
        .map(|row| (row.get(0), row.get(1)))
        .collect();
    let block_times: HashMap<String, String> = reader
        .query("SELECT id, updated_at FROM workspace_blocks", &[])
        .unwrap()
        .into_iter()
        .map(|row| (row.get(0), row.get(1)))
        .collect();
    assert!(page_times.len() > 1);
    assert!(!block_times.is_empty());
    let untouched_page = workspace
        .pages
        .iter()
        .find(|page| page.id != "p-home")
        .unwrap()
        .id
        .clone();
    std::thread::sleep(Duration::from_millis(2));
    workspace.page_mut("p-home").unwrap().title = "changed title".into();
    setup.persist_snapshots(&workspace, &collab).unwrap();
    let page_after: HashMap<String, String> = reader
        .query("SELECT id, updated_at FROM workspace_pages", &[])
        .unwrap()
        .into_iter()
        .map(|row| (row.get(0), row.get(1)))
        .collect();
    assert_ne!(page_after["p-home"], page_times["p-home"]);
    assert_eq!(page_after[&untouched_page], page_times[&untouched_page]);
    for (id, updated_at) in &block_times {
        let after: String = reader
            .query_one(
                "SELECT updated_at FROM workspace_blocks WHERE id = $1",
                &[id],
            )
            .unwrap()
            .get(0);
        assert_eq!(&after, updated_at, "title edit rewrote block {id}");
    }

    // A block edit updates only that block row and leaves page rows intact.
    std::thread::sleep(Duration::from_millis(2));
    let edited_block = workspace
        .page_mut("p-home")
        .unwrap()
        .blocks
        .first_mut()
        .unwrap()
        .id
        .clone();
    workspace
        .page_mut("p-home")
        .unwrap()
        .blocks
        .iter_mut()
        .find(|block| block.id == edited_block)
        .unwrap()
        .text = "changed block".into();
    setup.persist_snapshots(&workspace, &collab).unwrap();
    let page_final: HashMap<String, String> = reader
        .query("SELECT id, updated_at FROM workspace_pages", &[])
        .unwrap()
        .into_iter()
        .map(|row| (row.get(0), row.get(1)))
        .collect();
    assert_eq!(page_final["p-home"], page_after["p-home"]);
    let edited_after: String = reader
        .query_one(
            "SELECT updated_at FROM workspace_blocks WHERE id = $1",
            &[&edited_block],
        )
        .unwrap()
        .get(0);
    assert_ne!(edited_after, block_times[&edited_block]);
    for (id, updated_at) in &block_times {
        if id == &edited_block {
            continue;
        }
        let after: String = reader
            .query_one(
                "SELECT updated_at FROM workspace_blocks WHERE id = $1",
                &[id],
            )
            .unwrap()
            .get(0);
        assert_eq!(&after, updated_at, "block edit rewrote block {id}");
    }
}

#[test]
fn postgres_bulk_snapshot_copy_roundtrips_special_content_and_removals() {
    let Some(url) = common::postgres_test_url() else {
        return;
    };
    reset_database(&url);
    let mut workspace = Workspace::seed("bulk-copy");
    let mut special = Page::new("p-special", "Special", "");
    special.blocks = vec![Block::new(
        "b-special",
        BlockKind::Paragraph,
        "line1\nline2\ttab \\slash \"quote\"",
    )];
    workspace.add_page(special).expect("special page");
    let collab = CollabState::new();
    let store = PostgresStore::open(&url).unwrap();
    store.persist_snapshots(&workspace, &collab).unwrap();
    let loaded = store.load_workspace().unwrap().unwrap();
    assert_eq!(
        loaded.page("p-special").unwrap().blocks[0].text,
        "line1\nline2\ttab \\slash \"quote\""
    );

    let mut reader = postgres::Client::connect(&url, postgres::NoTls).unwrap();
    let mut expected_block = workspace.page("p-special").unwrap().blocks[0].clone();
    expected_block.children.clear();
    let stored_block_json: String = reader
        .query_one(
            "SELECT json FROM workspace_blocks WHERE id = 'b-special'",
            &[],
        )
        .unwrap()
        .get(0);
    assert_eq!(
        stored_block_json,
        serde_json::to_string(&expected_block).unwrap(),
        "stored block JSON must stay byte-compatible with model serialization"
    );
    let untouched_page_time: String = reader
        .query_one(
            "SELECT updated_at FROM workspace_pages WHERE id = 'p-start'",
            &[],
        )
        .unwrap()
        .get(0);
    let untouched_block_id = loaded.page("p-start").unwrap().blocks[0].id.clone();
    let untouched_block_time: String = reader
        .query_one(
            "SELECT updated_at FROM workspace_blocks WHERE id = $1",
            &[&untouched_block_id],
        )
        .unwrap()
        .get(0);
    let removed_id = workspace
        .pages
        .iter()
        .find(|page| page.id != "p-home" && page.id != "p-start")
        .unwrap()
        .id
        .clone();
    std::thread::sleep(Duration::from_millis(2));

    let mut candidate = workspace.clone();
    candidate.bump_version();
    candidate.page_mut("p-special").unwrap().blocks[0].text = "changed\n\t\\text".into();
    candidate.remove_page(&removed_id).unwrap();
    let mut large = Page::new("p-large", "Large", "");
    large.blocks = (0..1_205)
        .map(|index| {
            Block::new(
                format!("large-{index}"),
                BlockKind::Paragraph,
                format!("block {index}"),
            )
        })
        .collect();
    candidate.add_page(large).unwrap();
    store.persist_snapshots(&candidate, &collab).unwrap();

    let loaded = store.load_workspace().unwrap().unwrap();
    assert_eq!(
        loaded.page("p-special").unwrap().blocks[0].text,
        "changed\n\t\\text"
    );
    assert!(loaded.page(&removed_id).is_none());
    assert_eq!(loaded.page("p-large").unwrap().blocks.len(), 1_205);
    let untouched_page_time_after: String = reader
        .query_one(
            "SELECT updated_at FROM workspace_pages WHERE id = 'p-start'",
            &[],
        )
        .unwrap()
        .get(0);
    assert_eq!(
        untouched_page_time_after, untouched_page_time,
        "bulk snapshot diff must not rewrite unchanged pages"
    );
    let untouched_block_time_after: String = reader
        .query_one(
            "SELECT updated_at FROM workspace_blocks WHERE id = $1",
            &[&untouched_block_id],
        )
        .unwrap()
        .get(0);
    assert_eq!(
        untouched_block_time_after, untouched_block_time,
        "bulk snapshot diff must not rewrite unchanged blocks"
    );
    let removed_blocks: i64 = reader
        .query_one(
            "SELECT COUNT(*) FROM workspace_blocks WHERE page_id = $1",
            &[&removed_id],
        )
        .unwrap()
        .get(0);
    assert_eq!(removed_blocks, 0);

    let mut page_edit = candidate.clone();
    page_edit.bump_version();
    page_edit.page_mut("p-large").unwrap().blocks[0].text = "batched page edit".into();
    store.persist_page(&page_edit, &collab, "p-large").unwrap();
    let reloaded = store.load_workspace().unwrap().unwrap();
    assert_eq!(
        reloaded.page("p-large").unwrap().blocks[0].text,
        "batched page edit"
    );
    assert_eq!(reloaded.page("p-large").unwrap().blocks.len(), 1_205);
}

#[test]
fn postgres_server_structural_mutations_use_page_diff_scope() {
    let Some(url) = common::postgres_test_url() else {
        return;
    };
    reset_database(&url);
    let workspace = Workspace::seed("server structural diff");
    let collab = CollabState::new();
    let owner = collab.members[0].clone();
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
    let store = PostgresStore::open(&url).unwrap();
    let mut node = build_named_node(&store, &workspace, &collab, "node-a");
    let token = login(&mut node, &owner.email, "cluster-secret");
    let mut monitor = postgres::Client::connect(&url, postgres::NoTls).unwrap();
    let untouched_page: String = monitor
        .query_one(
            "SELECT updated_at FROM workspace_pages WHERE id = 'p-start'",
            &[],
        )
        .unwrap()
        .get(0);
    let untouched_blocks: HashMap<String, String> = monitor
        .query(
            "SELECT id, updated_at FROM workspace_blocks WHERE page_id = 'p-start'",
            &[],
        )
        .unwrap()
        .into_iter()
        .map(|row| (row.get(0), row.get(1)))
        .collect();
    assert!(!untouched_blocks.is_empty());

    std::thread::sleep(Duration::from_millis(2));
    let created = node.handle(&v1(
        &token,
        Method::Post,
        "/api/pages",
        Some(
            serde_json::to_string(&PageDraft {
                title: "Diff child".into(),
                icon: "D".into(),
                parent: Some("p-home".into()),
            })
            .unwrap(),
        ),
    ));
    assert_eq!(created.status, 201, "{}", created.body);
    let page: Page = response_data(&created);
    let after_create: String = monitor
        .query_one(
            "SELECT updated_at FROM workspace_pages WHERE id = 'p-start'",
            &[],
        )
        .unwrap()
        .get(0);
    assert_eq!(
        after_create, untouched_page,
        "creating a child rewrote an unrelated page row"
    );
    for (id, updated_at) in &untouched_blocks {
        let after: String = monitor
            .query_one(
                "SELECT updated_at FROM workspace_blocks WHERE id = $1",
                &[id],
            )
            .unwrap()
            .get(0);
        assert_eq!(&after, updated_at, "create rewrote unrelated block {id}");
    }
    let new_page_rows: i64 = monitor
        .query_one(
            "SELECT COUNT(*) FROM workspace_pages WHERE id = $1",
            &[&page.id],
        )
        .unwrap()
        .get(0);
    assert_eq!(new_page_rows, 1);

    std::thread::sleep(Duration::from_millis(2));
    let deleted = node.handle(&v1(
        &token,
        Method::Delete,
        &format!("/api/pages/{}", page.id),
        None,
    ));
    assert_eq!(deleted.status, 200, "{}", deleted.body);
    let new_page_rows: i64 = monitor
        .query_one(
            "SELECT COUNT(*) FROM workspace_pages WHERE id = $1",
            &[&page.id],
        )
        .unwrap()
        .get(0);
    assert_eq!(new_page_rows, 0);
    let new_block_rows: i64 = monitor
        .query_one(
            "SELECT COUNT(*) FROM workspace_blocks WHERE page_id = $1",
            &[&page.id],
        )
        .unwrap()
        .get(0);
    assert_eq!(new_block_rows, 0);
    let after_delete: String = monitor
        .query_one(
            "SELECT updated_at FROM workspace_pages WHERE id = 'p-start'",
            &[],
        )
        .unwrap()
        .get(0);
    assert_eq!(
        after_delete, untouched_page,
        "deleting a child rewrote an unrelated page row"
    );
    monitor.batch_execute(TRUNCATE).unwrap();
}

#[test]
fn postgres_structural_page_diff_scope_updates_changed_and_removes_deleted_rows() {
    let Some(url) = common::postgres_test_url() else {
        return;
    };
    reset_database(&url);
    let workspace = Workspace::seed("structural scope");
    let collab = CollabState::new();
    let workspace_id = workspace.settings.id.clone();
    let setup = PostgresStore::open(&url).unwrap();
    setup.persist_snapshots(&workspace, &collab).unwrap();
    let store = PostgresStore::open(&url).unwrap();
    let adapters =
        PostgresSharedAdapters::from_store(&store).with_lease_ttl(Duration::from_secs(5));
    let lease = adapters
        .acquire(&workspace_id, "node-a", Duration::from_millis(500))
        .unwrap();
    let context = ClusterWriteContext {
        workspace_id: workspace_id.clone(),
        node_id: "node-a".into(),
        lease_token: lease.token().to_string(),
        expected_workspace_revision: workspace.version,
        expected_collaboration_revision: collab.version,
    };
    let mut reader = postgres::Client::connect(&url, postgres::NoTls).unwrap();
    let page_times: HashMap<String, String> = reader
        .query("SELECT id, updated_at FROM workspace_pages", &[])
        .unwrap()
        .into_iter()
        .map(|row| (row.get(0), row.get(1)))
        .collect();
    let block_times: HashMap<String, String> = reader
        .query("SELECT id, updated_at FROM workspace_blocks", &[])
        .unwrap()
        .into_iter()
        .map(|row| (row.get(0), row.get(1)))
        .collect();
    let block_pages: HashMap<String, String> = reader
        .query("SELECT id, page_id FROM workspace_blocks", &[])
        .unwrap()
        .into_iter()
        .map(|row| (row.get(0), row.get(1)))
        .collect();
    let removed_id = workspace
        .pages
        .iter()
        .rev()
        .find(|page| page.id != "p-home" && page.id != "p-start")
        .unwrap()
        .id
        .clone();
    let untouched_id = "p-start".to_string();
    reader
        .execute(
            "INSERT INTO cluster_crdt_documents (workspace_id, page_id, update_blob, updated_at)
             VALUES ($1, $2, $3, $4)",
            &[&workspace_id, &removed_id, &b"removed-doc".to_vec(), &"now"],
        )
        .unwrap();

    std::thread::sleep(Duration::from_millis(2));
    let mut candidate = workspace.clone();
    candidate.bump_version();
    candidate.page_mut("p-home").unwrap().title = "Changed root".into();
    candidate.remove_page(&removed_id).unwrap();
    let mut added = Page::new("p-added", "Added page", "");
    added.parent = Some("p-home".into());
    candidate.add_page(added).unwrap();
    candidate
        .page_mut("p-home")
        .unwrap()
        .append_subpage("p-added");
    let changes = workspace.changes_since(&candidate);
    assert!(changes.changed_pages.contains(&"p-home".to_string()));
    assert!(changes.changed_pages.contains(&"p-added".to_string()));
    assert!(!changes.changed_pages.contains(&untouched_id));
    assert_eq!(changes.removed_pages, vec![removed_id.clone()]);

    store
        .persist_cluster_documents_fenced_scoped(
            &context,
            &workspace_id,
            Some(&candidate),
            &collab,
            &ClusterPublication {
                id: "structural-pages-pub".into(),
                event: access_event("node-a", "structural pages"),
            },
            None,
            &ClusterCrdtChanges::default(),
            &ClusterWriteScope::Pages {
                changed: changes.changed_pages.clone(),
                removed: changes.removed_pages.clone(),
            },
        )
        .unwrap();

    let loaded = store.load_workspace().unwrap().unwrap();
    assert_eq!(loaded.page("p-home").unwrap().title, "Changed root");
    assert!(loaded.page("p-added").is_some());
    assert!(loaded.page(&removed_id).is_none());
    let page_after: HashMap<String, String> = reader
        .query("SELECT id, updated_at FROM workspace_pages", &[])
        .unwrap()
        .into_iter()
        .map(|row| (row.get(0), row.get(1)))
        .collect();
    assert!(!page_after.contains_key(&removed_id));
    assert!(page_after.contains_key("p-added"));
    assert_eq!(
        page_after[&untouched_id], page_times[&untouched_id],
        "untouched page row must not be rewritten"
    );
    let removed_blocks: i64 = reader
        .query_one(
            "SELECT COUNT(*) FROM workspace_blocks WHERE page_id = $1",
            &[&removed_id],
        )
        .unwrap()
        .get(0);
    assert_eq!(removed_blocks, 0);
    let removed_crdt: i64 = reader
        .query_one(
            "SELECT COUNT(*) FROM cluster_crdt_documents
             WHERE workspace_id = $1 AND page_id = $2",
            &[&workspace_id, &removed_id],
        )
        .unwrap()
        .get(0);
    assert_eq!(removed_crdt, 0);
    for (id, updated_at) in &block_times {
        if block_pages.get(id).is_some_and(|page| page == &removed_id) {
            continue;
        }
        let after = reader
            .query_opt(
                "SELECT updated_at FROM workspace_blocks WHERE id = $1",
                &[id],
            )
            .unwrap()
            .map(|row| row.get::<_, String>(0));
        if let Some(after) = after {
            assert_eq!(
                &after, updated_at,
                "structural diff rewrote untouched block {id}"
            );
        } else {
            assert_ne!(
                block_pages.get(id).map(String::as_str),
                Some(untouched_id.as_str()),
                "untouched page block {id} was deleted"
            );
        }
    }
    drop(lease);
    reader.batch_execute(TRUNCATE).unwrap();
}

#[test]
fn postgres_scoped_cluster_writes_update_only_target_rows() {
    let Some(url) = common::postgres_test_url() else {
        return;
    };
    reset_database(&url);
    let workspace = Workspace::seed("scoped writes");
    let collab = CollabState::new();
    let workspace_id = workspace.settings.id.clone();
    let setup = PostgresStore::open(&url).unwrap();
    setup.persist_snapshots(&workspace, &collab).unwrap();
    let store = PostgresStore::open(&url).unwrap();
    let adapters =
        PostgresSharedAdapters::from_store(&store).with_lease_ttl(Duration::from_secs(5));
    let lease = adapters
        .acquire(&workspace_id, "node-a", Duration::from_millis(500))
        .unwrap();
    let context = ClusterWriteContext {
        workspace_id: workspace_id.clone(),
        node_id: "node-a".into(),
        lease_token: lease.token().to_string(),
        expected_workspace_revision: workspace.version,
        expected_collaboration_revision: collab.version,
    };
    let mut reader = postgres::Client::connect(&url, postgres::NoTls).unwrap();
    let page_times: HashMap<String, String> = reader
        .query("SELECT id, updated_at FROM workspace_pages", &[])
        .unwrap()
        .into_iter()
        .map(|row| (row.get(0), row.get(1)))
        .collect();
    let block_times: HashMap<String, String> = reader
        .query("SELECT id, updated_at FROM workspace_blocks", &[])
        .unwrap()
        .into_iter()
        .map(|row| (row.get(0), row.get(1)))
        .collect();
    assert!(page_times.len() > 1);
    assert!(!block_times.is_empty());
    let untouched_page = workspace
        .pages
        .iter()
        .find(|page| page.id != "p-home")
        .unwrap()
        .id
        .clone();

    std::thread::sleep(Duration::from_millis(2));
    let mut candidate = workspace.clone();
    candidate.bump_version();
    candidate.page_mut("p-home").unwrap().title = "Scoped title".into();
    store
        .persist_cluster_documents_fenced_scoped(
            &context,
            &workspace_id,
            Some(&candidate),
            &collab,
            &ClusterPublication {
                id: "scoped-page-pub".into(),
                event: access_event("node-a", "scoped page"),
            },
            None,
            &ClusterCrdtChanges::default(),
            &ClusterWriteScope::Page("p-home".into()),
        )
        .unwrap();
    let page_after_title: HashMap<String, String> = reader
        .query("SELECT id, updated_at FROM workspace_pages", &[])
        .unwrap()
        .into_iter()
        .map(|row| (row.get(0), row.get(1)))
        .collect();
    assert_ne!(page_after_title["p-home"], page_times["p-home"]);
    assert_eq!(
        page_after_title[&untouched_page],
        page_times[&untouched_page]
    );
    for (id, updated_at) in &block_times {
        let after: String = reader
            .query_one(
                "SELECT updated_at FROM workspace_blocks WHERE id = $1",
                &[id],
            )
            .unwrap()
            .get(0);
        assert_eq!(
            &after, updated_at,
            "title-only page scope rewrote block {id}"
        );
    }
    let loaded = store.load_workspace().unwrap().unwrap();
    assert_eq!(loaded.page("p-home").unwrap().title, "Scoped title");

    std::thread::sleep(Duration::from_millis(2));
    let edited_block = candidate
        .page("p-home")
        .unwrap()
        .blocks
        .first()
        .unwrap()
        .id
        .clone();
    let mut candidate2 = candidate.clone();
    candidate2.bump_version();
    candidate2
        .page_mut("p-home")
        .unwrap()
        .blocks
        .iter_mut()
        .find(|block| block.id == edited_block)
        .unwrap()
        .text = "Scoped block text".into();
    let context = ClusterWriteContext {
        expected_workspace_revision: candidate.version,
        expected_collaboration_revision: collab.version,
        ..context
    };
    store
        .persist_cluster_documents_fenced_scoped(
            &context,
            &workspace_id,
            Some(&candidate2),
            &collab,
            &ClusterPublication {
                id: "scoped-block-pub".into(),
                event: access_event("node-a", "scoped block"),
            },
            None,
            &ClusterCrdtChanges::default(),
            &ClusterWriteScope::Block {
                page_id: "p-home".into(),
                block_id: edited_block.clone(),
            },
        )
        .unwrap();
    let page_after_block: HashMap<String, String> = reader
        .query("SELECT id, updated_at FROM workspace_pages", &[])
        .unwrap()
        .into_iter()
        .map(|row| (row.get(0), row.get(1)))
        .collect();
    assert_eq!(
        page_after_block["p-home"], page_after_title["p-home"],
        "block-only scope must not rewrite unchanged page row"
    );
    assert_eq!(
        page_after_block[&untouched_page],
        page_times[&untouched_page]
    );
    let edited_after: String = reader
        .query_one(
            "SELECT updated_at FROM workspace_blocks WHERE id = $1",
            &[&edited_block],
        )
        .unwrap()
        .get(0);
    assert_ne!(edited_after, block_times[&edited_block]);
    for (id, updated_at) in &block_times {
        if id == &edited_block {
            continue;
        }
        let after: String = reader
            .query_one(
                "SELECT updated_at FROM workspace_blocks WHERE id = $1",
                &[id],
            )
            .unwrap()
            .get(0);
        assert_eq!(
            &after, updated_at,
            "block scope rewrote untouched block {id}"
        );
    }
    let loaded = store.load_workspace().unwrap().unwrap();
    assert_eq!(
        loaded
            .page("p-home")
            .unwrap()
            .blocks
            .iter()
            .find(|block| block.id == edited_block)
            .unwrap()
            .text,
        "Scoped block text"
    );
    drop(lease);
    reader.batch_execute(TRUNCATE).unwrap();
}

#[test]
fn postgres_concurrent_initialization_converges_on_one_snapshot() {
    let Some(url) = common::postgres_test_url() else {
        return;
    };
    reset_database(&url);
    let barrier = Arc::new(Barrier::new(4));
    let mut threads = Vec::new();
    for index in 0..4 {
        let url = url.clone();
        let barrier = Arc::clone(&barrier);
        threads.push(std::thread::spawn(move || {
            let store = PostgresStore::open(&url).unwrap();
            let mut candidate = Workspace::seed(&format!("candidate-{index}"));
            candidate.settings.id = format!("ws-{index}");
            let mut collab = CollabState::new();
            collab.members[0].name = format!("Owner {index}");
            barrier.wait();
            store
                .initialize_or_load_snapshot(|| Ok(candidate), || Ok(collab))
                .unwrap()
        }));
    }
    let results: Vec<(Workspace, CollabState)> = threads
        .into_iter()
        .map(|thread| thread.join().unwrap())
        .collect();
    let winner = &results[0];
    for (workspace, collab) in &results {
        assert_eq!(workspace.settings.id, winner.0.settings.id);
        assert_eq!(workspace.name, winner.0.name);
        assert_eq!(collab.members[0].name, winner.1.members[0].name);
    }
    let stored = PostgresStore::open(&url)
        .unwrap()
        .load_cluster_snapshot()
        .unwrap()
        .unwrap();
    assert_eq!(stored.workspace.settings.id, winner.0.settings.id);
    assert_eq!(
        stored.collaboration.members[0].name,
        winner.1.members[0].name
    );
}

#[test]
fn postgres_initialization_during_active_mutations_returns_one_committed_snapshot() {
    let Some(url) = common::postgres_test_url() else {
        return;
    };
    reset_database(&url);
    let mut workspace = Workspace::seed("init snapshot");
    workspace.version = 10;
    workspace.page_mut("p-home").unwrap().title = "old".into();
    let page_id = "p-home".to_string();
    let mut collab = CollabState::new();
    collab.record_version(workspace.page(&page_id).unwrap(), "m-owner");
    collab.version = 10;
    let setup = PostgresStore::open(&url).unwrap();
    setup.persist_snapshots(&workspace, &collab).unwrap();
    let reader_store = Arc::new(PostgresStore::open(&url).unwrap());
    let monitor = Arc::new(Mutex::new(
        postgres::Client::connect(&url, postgres::NoTls).unwrap(),
    ));
    let mut writer = postgres::Client::connect(&url, postgres::NoTls).unwrap();
    let mut transaction = writer.transaction().unwrap();
    transaction
        .batch_execute("LOCK TABLE workspace_pages IN ACCESS EXCLUSIVE MODE")
        .unwrap();
    transaction
        .execute(
            "UPDATE workspace_meta SET json = json::jsonb || '{\"version\":11}'::jsonb WHERE id = 1",
            &[],
        )
        .unwrap();
    transaction
        .execute(
            "UPDATE workspace_pages
             SET json = json::jsonb || jsonb_build_object('title', $1::text)
             WHERE id = $2",
            &[&"new", &page_id],
        )
        .unwrap();
    transaction
        .batch_execute("LOCK TABLE collab_versions IN ACCESS EXCLUSIVE MODE")
        .unwrap();
    transaction
        .execute(
            "UPDATE collab SET json = json::jsonb || '{\"version\":11}'::jsonb WHERE id = 1",
            &[],
        )
        .unwrap();
    transaction
        .execute(
            "INSERT INTO collab_versions (page_id, version, title, actor, updated_at, snapshot)
             SELECT page_id, 999, title, actor, updated_at, snapshot
             FROM collab_versions LIMIT 1",
            &[],
        )
        .unwrap();

    let reader = Arc::clone(&reader_store);
    let initializer = std::thread::spawn(move || {
        reader.initialize_or_load_snapshot(
            || {
                Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "existing workspace must not be seeded",
                ))
            },
            || {
                Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "existing collab must not be seeded",
                ))
            },
        )
    });

    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        let waiting: i64 = monitor
            .lock()
            .unwrap()
            .query_one(
                "SELECT COUNT(*) FROM pg_stat_activity
                 WHERE datname = current_database() AND wait_event_type = 'Lock'
                   AND query LIKE '%workspace_pages%'",
                &[],
            )
            .unwrap()
            .get(0);
        if waiting >= 1 {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "initializer snapshot read never waited on the active writer"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    transaction.commit().unwrap();
    let (initialized_workspace, initialized_collab) = initializer.join().unwrap().unwrap();
    assert_eq!(initialized_workspace.version, 10);
    assert_eq!(initialized_workspace.page("p-home").unwrap().title, "old");
    assert_eq!(initialized_collab.version, 10);
    assert!(
        initialized_collab
            .versions
            .iter()
            .all(|version| version.version != 999),
        "startup collaboration state must match its workspace snapshot"
    );

    // After the writer commits, a new startup observes the complete new
    // committed state rather than the mixed pair above.
    let (newest_workspace, newest_collab) = reader_store
        .initialize_or_load_snapshot(
            || {
                Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "existing workspace must not be seeded",
                ))
            },
            || {
                Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "existing collab must not be seeded",
                ))
            },
        )
        .unwrap();
    assert_eq!(newest_workspace.version, 11);
    assert_eq!(newest_workspace.page("p-home").unwrap().title, "new");
    assert_eq!(newest_collab.version, 11);
    assert!(
        newest_collab
            .versions
            .iter()
            .any(|version| version.version == 999)
    );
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
             DROP TABLE cluster_event_publications",
        )
        .unwrap();
    client
        .execute(
            "DELETE FROM schema_migrations WHERE version IN (8, 9, 10, 11, 12, 13, 14, 15)",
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
    assert_eq!(version, 15);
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
        PostgresSharedAdapters::from_store(&store).with_lease_ttl(Duration::from_millis(300));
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
    std::thread::sleep(Duration::from_millis(400));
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
    std::thread::sleep(Duration::from_millis(400));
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
fn postgres_same_lease_conflicting_writes_are_serialized() {
    let Some(url) = common::postgres_test_url() else {
        return;
    };
    reset_database(&url);
    let mut workspace = Workspace::seed("same lease");
    workspace.version = 10;
    workspace.page_mut("p-home").unwrap().title = "Base".into();
    let mut collab = CollabState::new();
    collab.version = 4;
    let owner = collab.members[0].clone();
    let setup = PostgresStore::open(&url).unwrap();
    setup.persist_snapshots(&workspace, &collab).unwrap();
    let store_a = PostgresStore::open(&url).unwrap();
    let store_b = PostgresStore::open(&url).unwrap();
    let adapters =
        PostgresSharedAdapters::from_store(&store_a).with_lease_ttl(Duration::from_secs(5));
    let workspace_id = workspace.settings.id.clone();
    let lease = adapters
        .acquire(&workspace_id, "node-a", Duration::from_millis(500))
        .unwrap();
    let context = ClusterWriteContext {
        workspace_id: workspace_id.clone(),
        node_id: "node-a".into(),
        lease_token: lease.token().to_string(),
        expected_workspace_revision: 10,
        expected_collaboration_revision: 4,
    };

    let mut blocker = postgres::Client::connect(&url, postgres::NoTls).unwrap();
    let mut monitor = postgres::Client::connect(&url, postgres::NoTls).unwrap();
    let mut lock = blocker.transaction().unwrap();
    lock.query_one("SELECT 1 FROM workspace_meta WHERE id = 1 FOR UPDATE", &[])
        .unwrap();
    let mut threads = Vec::new();
    for (label, title, publication, mutation) in [
        ("A", "Title A", "pub-a", "mut-a"),
        ("B", "Title B", "pub-b", "mut-b"),
    ] {
        let store = if label == "A" {
            store_a.clone()
        } else {
            store_b.clone()
        };
        let context = context.clone();
        let workspace_id = workspace_id.clone();
        let mut candidate = workspace.clone();
        candidate.version = 11;
        candidate.page_mut("p-home").unwrap().title = title.into();
        let collab = collab.clone();
        let outcome = ClusterMutationOutcome {
            identity: ClusterMutationIdentity {
                id: mutation.into(),
                member_id: owner.id.clone(),
                fingerprint: label.into(),
            },
            workspace_revision: 11,
            collaboration_revision: 4,
        };
        threads.push(std::thread::spawn(move || {
            let record = ClusterPublication {
                id: publication.into(),
                event: access_event("node-a", &format!("publication {label}")),
            };
            let result = store.persist_cluster_documents_fenced(
                &context,
                &workspace_id,
                Some(&candidate),
                &collab,
                &record,
                Some(&outcome),
                &ClusterCrdtChanges::default(),
            );
            (label, result)
        }));
    }
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        let waiting: i64 = monitor
            .query_one(
                "SELECT COUNT(*) FROM pg_stat_activity
                 WHERE datname = current_database() AND wait_event_type = 'Lock'
                   AND query LIKE '%workspace_meta%'",
                &[],
            )
            .unwrap()
            .get(0);
        if waiting >= 2 {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "conflicting writers did not serialize on the authoritative row"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    lock.commit().unwrap();
    let results: Vec<_> = threads
        .into_iter()
        .map(|thread| thread.join().unwrap())
        .collect();
    let accepted: Vec<_> = results
        .iter()
        .filter(|(_, result)| result.is_ok())
        .collect();
    let rejected: Vec<_> = results
        .iter()
        .filter(|(_, result)| result.is_err())
        .collect();
    assert_eq!(accepted.len(), 1, "results: {results:?}");
    assert_eq!(rejected.len(), 1, "results: {results:?}");
    assert_eq!(
        rejected[0].1.as_ref().unwrap_err().kind(),
        io::ErrorKind::PermissionDenied
    );
    let winner = accepted[0].0;
    let loser = rejected[0].0;
    let accepted_title = format!("Title {winner}");
    let final_workspace = store_b.load_workspace().unwrap().unwrap();
    assert_eq!(final_workspace.version, 11);
    assert_eq!(
        final_workspace.page("p-home").unwrap().title,
        accepted_title
    );
    let pending = store_b
        .pending_cluster_publications(&workspace_id, 10)
        .unwrap();
    assert_eq!(pending.len(), 1);
    assert_eq!(pending[0].id, format!("pub-{}", winner.to_lowercase()));
    assert!(
        store_b
            .cluster_mutation_outcome(
                &workspace_id,
                &owner.id,
                &format!("mut-{}", winner.to_lowercase())
            )
            .unwrap()
            .is_some()
    );
    assert!(
        store_b
            .cluster_mutation_outcome(
                &workspace_id,
                &owner.id,
                &format!("mut-{}", loser.to_lowercase())
            )
            .unwrap()
            .is_none(),
        "rejected write must not leave a mutation outcome"
    );

    // Sequential operations under the same lease continue to succeed with
    // their updated expected revisions.
    let context = ClusterWriteContext {
        expected_workspace_revision: 11,
        expected_collaboration_revision: 4,
        ..context.clone()
    };
    let mut sequential = final_workspace.clone();
    sequential.version = 12;
    sequential.page_mut("p-home").unwrap().title = "Sequential".into();
    store_a
        .persist_cluster_documents_fenced(
            &context,
            &workspace_id,
            Some(&sequential),
            &collab,
            &ClusterPublication {
                id: "pub-sequential".into(),
                event: access_event("node-a", "sequential"),
            },
            None,
            &ClusterCrdtChanges::default(),
        )
        .unwrap();

    // Collaboration-only writes sharing the expected revisions also serialize;
    // the rejected write leaves neither its publication nor mutation outcome.
    let context = ClusterWriteContext {
        expected_workspace_revision: 12,
        expected_collaboration_revision: 4,
        ..context.clone()
    };
    let mut lock = blocker.transaction().unwrap();
    lock.query_one("SELECT 1 FROM workspace_meta WHERE id = 1 FOR UPDATE", &[])
        .unwrap();
    let mut threads = Vec::new();
    for (label, publication, mutation) in [
        ("A", "collab-pub-a", "collab-mut-a"),
        ("B", "collab-pub-b", "collab-mut-b"),
    ] {
        let store = if label == "A" {
            store_a.clone()
        } else {
            store_b.clone()
        };
        let context = context.clone();
        let workspace_id = workspace_id.clone();
        let mut candidate = collab.clone();
        candidate.version = 5;
        candidate.members[0].name = format!("Collaborator {label}");
        let outcome = ClusterMutationOutcome {
            identity: ClusterMutationIdentity {
                id: mutation.into(),
                member_id: owner.id.clone(),
                fingerprint: label.into(),
            },
            workspace_revision: 12,
            collaboration_revision: 5,
        };
        threads.push(std::thread::spawn(move || {
            let record = ClusterPublication {
                id: publication.into(),
                event: access_event("node-a", &format!("collab {label}")),
            };
            let result = store.persist_cluster_documents_fenced(
                &context,
                &workspace_id,
                None,
                &candidate,
                &record,
                Some(&outcome),
                &ClusterCrdtChanges::default(),
            );
            (label, result)
        }));
    }
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        let waiting: i64 = monitor
            .query_one(
                "SELECT COUNT(*) FROM pg_stat_activity
                 WHERE datname = current_database() AND wait_event_type = 'Lock'
                   AND query LIKE '%workspace_meta%'",
                &[],
            )
            .unwrap()
            .get(0);
        if waiting >= 2 {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "collab-only writers did not serialize on the authoritative row"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    lock.commit().unwrap();
    let results: Vec<_> = threads
        .into_iter()
        .map(|thread| thread.join().unwrap())
        .collect();
    let accepted: Vec<_> = results
        .iter()
        .filter(|(_, result)| result.is_ok())
        .collect();
    let rejected: Vec<_> = results
        .iter()
        .filter(|(_, result)| result.is_err())
        .collect();
    assert_eq!(accepted.len(), 1, "results: {results:?}");
    assert_eq!(rejected.len(), 1, "results: {results:?}");
    let winner = accepted[0].0;
    let loser = rejected[0].0;
    let final_collab = store_b.load_collab().unwrap().unwrap();
    assert_eq!(final_collab.version, 5);
    assert_eq!(
        final_collab.members[0].name,
        format!("Collaborator {winner}")
    );
    let pending: Vec<String> = store_b
        .pending_cluster_publications(&workspace_id, 20)
        .unwrap()
        .into_iter()
        .map(|record| record.id)
        .collect();
    assert!(pending.contains(&"pub-sequential".to_string()));
    assert!(pending.contains(&format!("collab-pub-{}", winner.to_lowercase())));
    assert!(!pending.contains(&format!("collab-pub-{}", loser.to_lowercase())));
    assert!(
        store_b
            .cluster_mutation_outcome(
                &workspace_id,
                &owner.id,
                &format!("collab-mut-{}", winner.to_lowercase())
            )
            .unwrap()
            .is_some()
    );
    assert!(
        store_b
            .cluster_mutation_outcome(
                &workspace_id,
                &owner.id,
                &format!("collab-mut-{}", loser.to_lowercase())
            )
            .unwrap()
            .is_none()
    );
    drop(lease);
}

#[test]
fn postgres_borrowed_block_projection_matches_model_serialization_for_all_fields() {
    let Some(url) = common::postgres_test_url() else {
        return;
    };
    reset_database(&url);
    let mut workspace = Workspace::new("projection-equivalence");
    let mut page = Page::new("projection-page", "Projection page", "");
    let mut kinds: Vec<BlockKind> = BlockKind::all().to_vec();
    kinds.extend([
        BlockKind::Heading4,
        BlockKind::TableRow,
        BlockKind::Toggle,
        BlockKind::ChildPage,
        BlockKind::ColumnList,
        BlockKind::Column,
        BlockKind::Image,
        BlockKind::Unsupported,
    ]);
    for (index, kind) in kinds.into_iter().enumerate() {
        let mut block = Block::new(
            format!("projection-block-{index}"),
            kind,
            "line1\nline2\ttab \\slash \"quote\"",
        );
        block.object = "custom-block".into();
        block.rich_text = vec![
            RichText::text("plain"),
            RichText::with_link("linked", "https://example.test/path?q=1"),
            RichText::equation("x^2 + y^2"),
            RichText::Mention {
                mention: Mention::Page {
                    id: "projection-page".into(),
                },
                annotations: Annotations {
                    bold: true,
                    italic: true,
                    strikethrough: true,
                    underline: true,
                    code: true,
                    color: "red".into(),
                },
                plain_text: "mention".into(),
                href: Some("https://example.test/#mention".into()),
            },
        ];
        block.checked = true;
        block.collapsed = true;
        block.parent_block = Some("parent-block".into());
        block.created_time = "2026-12-27T00:00:00Z".into();
        block.created_by = Some("m-owner".into());
        block.last_edited_time = "2026-12-27T01:00:00Z".into();
        block.last_edited_by = Some("m-owner".into());
        block.in_trash = true;
        block.unsupported_type = Some("future_type".into());
        block.table_width = Some(7);
        block.has_column_header = true;
        block.has_row_header = true;
        block.cells = vec![
            vec![RichText::text("cell 1"), RichText::equation("a+b")],
            vec![RichText::with_link("cell 2", "https://example.test")],
        ];
        block.child_page_title = Some("Child title".into());
        if index == 0 {
            block.image = Some(ImageBlock {
                asset: std::sync::Arc::new(ImageAsset {
                    id: "asset-1".into(),
                    name: "asset.png".into(),
                    mime: "image/png".into(),
                    data: "aGVsbG8=".into(),
                    url: Some("https://example.test/asset.png".into()),
                    width: 32,
                    height: 16,
                    kind: ImageAssetKind::BlockImage,
                    page_id: Some("projection-page".into()),
                }),
                width_percent: 75,
                crop: Some(ImageCrop::from_edges(10, 20, 300, 400)),
            });
            block.colors = BlockColors {
                foreground: Some("red".into()),
                background: Some("blue".into()),
            };
        }
        block.reactions.push(BlockReaction {
            emoji: "👍".into(),
            start: 0,
            end: 2,
            created_by: Some("m-owner".into()),
        });
        if index == 0 {
            let child = Block::new(
                "projection-child",
                BlockKind::Paragraph,
                "nested child text\nwith newline",
            );
            block.children.push(child);
        }
        page.blocks.push(block);
    }
    workspace.add_page(page).unwrap();
    let store = PostgresStore::open(&url).unwrap();
    store
        .persist_snapshots(&workspace, &CollabState::new())
        .unwrap();
    let mut client = postgres::Client::connect(&url, postgres::NoTls).unwrap();
    let mut expected = Vec::new();
    fn collect_blocks(blocks: &[Block], out: &mut Vec<Block>) {
        for block in blocks {
            out.push(block.clone());
            collect_blocks(&block.children, out);
        }
    }
    collect_blocks(
        &workspace.page("projection-page").unwrap().blocks,
        &mut expected,
    );
    for block in expected {
        let stored: String = client
            .query_one(
                "SELECT json FROM workspace_blocks WHERE id = $1",
                &[&block.id],
            )
            .unwrap()
            .get(0);
        let mut model = block.clone();
        model.children.clear();
        assert_eq!(
            stored,
            serde_json::to_string(&model).unwrap(),
            "stored JSON mismatch for block {}",
            block.id
        );
    }
    let loaded = store.load_workspace().unwrap().unwrap();
    assert_eq!(
        loaded.page("projection-page").unwrap().blocks.len(),
        workspace.page("projection-page").unwrap().blocks.len()
    );
    assert_eq!(
        loaded.page("projection-page").unwrap(),
        workspace.page("projection-page").unwrap()
    );
    client.batch_execute(TRUNCATE).unwrap();
}
