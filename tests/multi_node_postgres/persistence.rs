//! PostgreSQL persistence integration scenarios (spec 550).

use crate::common;
use crate::support::{
    TRUNCATE, access_event, build_named_node, build_named_node_with_ttl, login, reset_database,
    response_data, v1, v2,
};
use ion_of_notes::auth::{Account, AuthStore, hash_password};
use ion_of_notes::cluster::{
    ClusterMutationIdentity, ClusterMutationOutcome, ClusterPublication, ClusterWriteContext,
    ClusterWriteScope, PostgresSharedAdapters, RevisionCoordinator,
};
use ion_of_notes::collab::CollabState;
use ion_of_notes::model::{
    Annotations, Block, BlockColors, BlockKind, BlockReaction, ImageAsset, ImageAssetKind,
    ImageBlock, ImageCrop, Mention, Page, PageDraft, RichText, Workspace, now_iso,
};
use ion_of_notes::server::{Method, RequestTransport};
use ion_of_notes::store::{
    ClusterCrdtChanges, ClusterDocumentStore, ClusterPageMarker, PostgresStore, SnapshotStore,
};
use std::collections::HashMap;
use std::io;
use std::sync::{Arc, Barrier, Mutex};
use std::time::{Duration, Instant};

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
        created_at: 0,
        response: None,
        resource: None,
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
fn postgres_projection_delta_loads_only_changed_and_removed_pages() {
    let Some(url) = common::postgres_test_url() else {
        return;
    };
    reset_database(&url);
    let mut workspace = Workspace::seed("projection delta");
    workspace.version = 5;
    let mut collab = CollabState::new();
    collab.version = 2;
    let setup = PostgresStore::open(&url).unwrap();
    setup.persist_snapshots(&workspace, &collab).unwrap();
    let store = PostgresStore::open(&url).unwrap();
    let initial = store
        .load_cluster_projection()
        .unwrap()
        .expect("initial projection");
    let page_count = initial.page_markers.len();
    assert!(page_count >= 2, "seed workspace needs multiple pages");
    assert!(
        initial
            .page_markers
            .iter()
            .any(|marker| marker.page_id == "p-home")
    );

    let mut next = workspace.clone();
    next.version = 6;
    let home = next.page_mut("p-home").unwrap();
    home.title = "Delta title".into();
    home.blocks[0].text = "Delta body".into();
    let mut next_collab = collab.clone();
    next_collab.version = 3;
    store.persist_page(&next, &next_collab, "p-home").unwrap();

    let delta = store
        .load_cluster_projection_delta(&initial.revisions, &initial.page_markers)
        .unwrap()
        .expect("delta projection");
    assert_eq!(delta.workspace_head.version, 6);
    assert_eq!(delta.workspace_head.pages.len(), 0);
    assert_eq!(delta.page_order.len(), page_count);
    assert_eq!(delta.changed_pages.len(), 1);
    assert_eq!(delta.changed_pages[0].page.id, "p-home");
    assert_eq!(delta.changed_pages[0].page.title, "Delta title");
    assert_eq!(
        delta.changed_pages[0].page.blocks[0].text, "Delta body",
        "changed page must carry its block tree"
    );
    assert!(delta.removed_pages.is_empty());
    assert_eq!(delta.revisions.workspace, 6);
    assert_eq!(delta.revisions.collaboration, 3);
    assert_eq!(
        delta.collaboration.as_ref().map(|collab| collab.version),
        Some(3)
    );

    // Applying the returned markers yields a no-op delta until another write.
    let mut merged: Vec<ClusterPageMarker> = initial
        .page_markers
        .iter()
        .filter(|marker| !delta.removed_pages.contains(&marker.page_id))
        .cloned()
        .collect();
    for changed in &delta.changed_pages {
        merged.retain(|marker| marker.page_id != changed.page.id);
        merged.push(ClusterPageMarker {
            page_id: changed.page.id.clone(),
            marker: changed.marker.clone(),
        });
    }
    let no_op = store
        .load_cluster_projection_delta(&delta.revisions, &merged)
        .unwrap()
        .expect("no-op delta");
    assert!(no_op.changed_pages.is_empty());
    assert!(no_op.removed_pages.is_empty());
    assert!(no_op.collaboration.is_none());

    // Removing a page reports it as removed without re-sending unchanged pages.
    let mut removed_workspace = next;
    removed_workspace.version = 7;
    removed_workspace.remove_page("p-home").unwrap();
    let mut removed_collab = next_collab;
    removed_collab.version = 4;
    store
        .persist_snapshots(&removed_workspace, &removed_collab)
        .unwrap();
    let removal = store
        .load_cluster_projection_delta(&delta.revisions, &merged)
        .unwrap()
        .expect("removal delta");
    assert_eq!(removal.removed_pages, vec!["p-home".to_string()]);
    assert!(
        removal
            .changed_pages
            .iter()
            .all(|changed| changed.page.id != "p-home")
    );
    assert_eq!(removal.workspace_head.version, 7);
    let mut client = postgres::Client::connect(&url, postgres::NoTls).unwrap();
    client.batch_execute(TRUNCATE).unwrap();
}

#[test]
fn postgres_full_snapshot_baseline_reuses_unchanged_block_json() {
    let Some(url) = common::postgres_test_url() else {
        return;
    };
    reset_database(&url);
    let mut workspace = Workspace::seed("full copy baseline");
    workspace.version = 2;
    let mut collab = CollabState::new();
    collab.version = 1;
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
        expected_workspace_revision: 2,
        expected_collaboration_revision: 1,
    };
    let mut client = postgres::Client::connect(&url, postgres::NoTls).unwrap();
    let block_json = |block_id: &str| -> String {
        postgres::Client::query_one(
            &mut postgres::Client::connect(&url, postgres::NoTls).unwrap(),
            "SELECT json FROM workspace_blocks WHERE id = $1",
            &[&block_id],
        )
        .unwrap()
        .get(0)
    };
    let changed_block = workspace.page("p-home").unwrap().blocks[0].id.clone();
    let unchanged_block = workspace.page("p-tasks").unwrap().blocks[0].id.clone();
    let stale_unchanged_json = block_json(&unchanged_block);
    let stale_changed_json = block_json(&changed_block);

    let mut candidate = workspace.clone();
    candidate.version = 3;
    candidate.page_mut("p-home").unwrap().title = "Updated full title".into();
    candidate.page_mut("p-home").unwrap().blocks[0].text = "Updated full body".into();
    let mut next_collab = collab.clone();
    next_collab.version = 2;
    store
        .persist_cluster_documents_fenced_scoped_baseline(
            &context,
            &workspace_id,
            Some(&candidate),
            Some(&workspace),
            &next_collab,
            &ClusterPublication {
                id: "full-baseline".into(),
                event: access_event("node-a", "full baseline"),
            },
            None,
            &ClusterCrdtChanges::default(),
            &ClusterWriteScope::Full,
        )
        .unwrap();
    let unchanged_json = client
        .query_one(
            "SELECT json FROM workspace_blocks WHERE id = $1",
            &[&unchanged_block],
        )
        .unwrap()
        .get::<_, String>(0);
    assert_eq!(unchanged_json, stale_unchanged_json);
    let changed_json = client
        .query_one(
            "SELECT json FROM workspace_blocks WHERE id = $1",
            &[&changed_block],
        )
        .unwrap()
        .get::<_, String>(0);
    assert_ne!(changed_json, stale_changed_json);
    assert!(changed_json.contains("Updated full body"));
    let loaded = store.load_workspace().unwrap().unwrap();
    assert_eq!(loaded.page("p-home").unwrap().title, "Updated full title");
    assert_eq!(
        loaded.page("p-home").unwrap().blocks[0].text,
        "Updated full body"
    );
    assert_eq!(
        loaded.page("p-tasks").unwrap().blocks[0].text,
        workspace.page("p-tasks").unwrap().blocks[0].text
    );
    adapters.commit_lease(&lease, 3).unwrap();
    drop(lease);
    client.batch_execute(TRUNCATE).unwrap();
}

#[test]
fn postgres_full_snapshot_reparsed_blocks_reuse_baseline_json() {
    let Some(url) = common::postgres_test_url() else {
        return;
    };
    reset_database(&url);
    let mut workspace = Workspace::seed("reparsed baseline");
    workspace.version = 2;
    let mut collab = CollabState::new();
    collab.version = 1;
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
        expected_workspace_revision: 2,
        expected_collaboration_revision: 1,
    };
    let mut client = postgres::Client::connect(&url, postgres::NoTls).unwrap();
    let unchanged_block = workspace.page("p-tasks").unwrap().blocks[0].id.clone();
    let changed_block = workspace.page("p-home").unwrap().blocks[0].id.clone();
    let stale_unchanged_json: String = client
        .query_one(
            "SELECT json FROM workspace_blocks WHERE id = $1",
            &[&unchanged_block],
        )
        .unwrap()
        .get(0);
    // Whitespace is valid JSON but not canonical serialization, so observing
    // it after the write proves the existing row bytes were reused instead of
    // re-serializing an equal reparsed block.
    let reused_bytes = format!("{stale_unchanged_json} ");
    client
        .execute(
            "UPDATE workspace_blocks SET json = $1 WHERE id = $2",
            &[&reused_bytes, &unchanged_block],
        )
        .unwrap();
    let stale_changed_json: String = client
        .query_one(
            "SELECT json FROM workspace_blocks WHERE id = $1",
            &[&changed_block],
        )
        .unwrap()
        .get(0);

    let mut candidate: Workspace =
        serde_json::from_str(&serde_json::to_string(&workspace).unwrap()).unwrap();
    assert_eq!(candidate, workspace);
    candidate.version = 3;
    candidate.page_mut("p-home").unwrap().blocks[0].text = "Reparsed full body".into();
    let mut next_collab = collab.clone();
    next_collab.version = 2;
    store
        .persist_cluster_documents_fenced_scoped_baseline(
            &context,
            &workspace_id,
            Some(&candidate),
            Some(&workspace),
            &next_collab,
            &ClusterPublication {
                id: "reparsed-baseline".into(),
                event: access_event("node-a", "reparsed baseline"),
            },
            None,
            &ClusterCrdtChanges::default(),
            &ClusterWriteScope::Full,
        )
        .unwrap();
    let unchanged_json: String = client
        .query_one(
            "SELECT json FROM workspace_blocks WHERE id = $1",
            &[&unchanged_block],
        )
        .unwrap()
        .get(0);
    assert_eq!(
        unchanged_json, reused_bytes,
        "equal reparsed block must reuse the stored baseline JSON bytes"
    );
    let changed_json: String = client
        .query_one(
            "SELECT json FROM workspace_blocks WHERE id = $1",
            &[&changed_block],
        )
        .unwrap()
        .get(0);
    assert_ne!(changed_json, stale_changed_json);
    assert!(changed_json.contains("Reparsed full body"));
    let loaded = store.load_workspace().unwrap().unwrap();
    assert_eq!(
        loaded.page("p-home").unwrap().blocks[0].text,
        "Reparsed full body"
    );
    assert_eq!(
        loaded.page("p-tasks").unwrap().blocks[0].text,
        workspace.page("p-tasks").unwrap().blocks[0].text
    );
    adapters.commit_lease(&lease, 3).unwrap();
    drop(lease);
    client.batch_execute(TRUNCATE).unwrap();
}

#[test]
fn postgres_page_scoped_baseline_reuses_unchanged_block_json() {
    let Some(url) = common::postgres_test_url() else {
        return;
    };
    reset_database(&url);
    let mut workspace = Workspace::seed("page scoped baseline");
    workspace.version = 2;
    let mut collab = CollabState::new();
    collab.version = 1;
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
        expected_workspace_revision: 2,
        expected_collaboration_revision: 1,
    };
    let mut client = postgres::Client::connect(&url, postgres::NoTls).unwrap();
    let page = workspace.page("p-home").unwrap();
    let changed_id = page.blocks[0].id.clone();
    let unchanged_id = page.blocks[1].id.clone();
    let stale_changed: String = client
        .query_one(
            "SELECT json FROM workspace_blocks WHERE id = $1",
            &[&changed_id],
        )
        .unwrap()
        .get(0);
    let stale_unchanged: String = client
        .query_one(
            "SELECT json FROM workspace_blocks WHERE id = $1",
            &[&unchanged_id],
        )
        .unwrap()
        .get(0);
    let preserved = format!("{stale_unchanged} ");
    client
        .execute(
            "UPDATE workspace_blocks SET json = $1 WHERE id = $2",
            &[&preserved, &unchanged_id],
        )
        .unwrap();
    let mut candidate = workspace.clone();
    candidate.version = 3;
    candidate.page_mut("p-home").unwrap().blocks[0].text = "Scoped changed body".into();
    let mut next_collab = collab.clone();
    next_collab.version = 2;
    store
        .persist_cluster_documents_fenced_scoped_baseline(
            &context,
            &workspace_id,
            Some(&candidate),
            Some(&workspace),
            &next_collab,
            &ClusterPublication {
                id: "scoped-baseline".into(),
                event: access_event("node-a", "scoped baseline"),
            },
            None,
            &ClusterCrdtChanges::default(),
            &ClusterWriteScope::Page("p-home".into()),
        )
        .unwrap();
    let unchanged_json: String = client
        .query_one(
            "SELECT json FROM workspace_blocks WHERE id = $1",
            &[&unchanged_id],
        )
        .unwrap()
        .get(0);
    assert_eq!(unchanged_json, preserved);
    let changed_json: String = client
        .query_one(
            "SELECT json FROM workspace_blocks WHERE id = $1",
            &[&changed_id],
        )
        .unwrap()
        .get(0);
    assert_ne!(changed_json, stale_changed);
    assert!(changed_json.contains("Scoped changed body"));
    let loaded = store.load_workspace().unwrap().unwrap();
    assert_eq!(
        loaded.page("p-home").unwrap().blocks[0].text,
        "Scoped changed body"
    );
    assert_eq!(
        loaded.page("p-home").unwrap().blocks[1].text,
        page.blocks[1].text
    );
    adapters.commit_lease(&lease, 3).unwrap();
    drop(lease);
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
        created_at: 0,
        response: None,
        resource: None,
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
    let unrelated_page = |title: &str, edit_revision: u64| {
        let mut page = initial_page.clone();
        page.title = title.into();
        page.edit_revision = edit_revision;
        page
    };
    let mut edit_revision = 0u64;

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
    let page = unrelated_page("After membership", edit_revision);
    let response = node_a.handle(&v1(
        &token,
        Method::Patch,
        "/api/pages/p-home",
        Some(serde_json::to_string(&page).unwrap()),
    ));
    assert_eq!(response.status, 200, "{}", response.body);
    let updated: Page = response_data(&response);
    edit_revision = updated.edit_revision;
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
    let page = unrelated_page("After share", edit_revision);
    let response = node_b.handle(&v1(
        &token,
        Method::Patch,
        "/api/pages/p-home",
        Some(serde_json::to_string(&page).unwrap()),
    ));
    assert_eq!(response.status, 200, "{}", response.body);
    let updated: Page = response_data(&response);
    edit_revision = updated.edit_revision;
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
    let page = unrelated_page("After account", edit_revision);
    let response = node_a.handle(&v1(
        &token,
        Method::Patch,
        "/api/pages/p-home",
        Some(serde_json::to_string(&page).unwrap()),
    ));
    assert_eq!(response.status, 200, "{}", response.body);
    let updated: Page = response_data(&response);
    edit_revision = updated.edit_revision;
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
    let page = unrelated_page("After comment", edit_revision);
    let response = node_a.handle(&v1(
        &token,
        Method::Patch,
        "/api/pages/p-home",
        Some(serde_json::to_string(&page).unwrap()),
    ));
    assert_eq!(response.status, 200, "{}", response.body);
    let _updated: Page = response_data(&response);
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
    let replaced_confirmed: Workspace = response_data(&response);
    edit_revision = replaced_confirmed
        .page("p-home")
        .expect("replaced page")
        .edit_revision;
    let page = unrelated_page("After workspace", edit_revision);
    let response = node_a.handle(&v1(
        &token,
        Method::Patch,
        "/api/pages/p-home",
        Some(serde_json::to_string(&page).unwrap()),
    ));
    assert_eq!(response.status, 200, "{}", response.body);
    let _updated: Page = response_data(&response);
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
            created_at: 0,
            response: None,
            resource: None,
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
            created_at: 0,
            response: None,
            resource: None,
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
