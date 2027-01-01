//! PostgreSQL adapter round-trip (opt-in, spec-137).
//!
//! Set `ION_OF_NOTES_POSTGRES_TEST_URL` to a disposable database. Without it the
//! test is a no-op so the default gate needs no external service.

#![cfg(feature = "postgres")]

mod common;

use ion_of_notes::auth::{Account, AuthStore, Session};
use ion_of_notes::cluster::{
    ClusterEvent, ClusterMutationIdentity, ClusterMutationOutcome, ClusterPublication,
};
use ion_of_notes::collab::CollabState;
use ion_of_notes::model::{Workspace, now_iso};
use ion_of_notes::server::{RequestTransport, WorkspaceServer};
use ion_of_notes::store::{ClusterCrdtChanges, ClusterDocumentStore, PostgresStore, SnapshotStore};

#[test]
fn postgres_mutation_conformance_when_configured() {
    let Some(url) = common::postgres_test_url() else {
        return;
    };
    let store = PostgresStore::open(&url).expect("open");
    let mut client = postgres::Client::connect(&url, postgres::NoTls).expect("postgres connect");
    client
        .batch_execute(
            "TRUNCATE workspace_meta, workspace_pages, workspace_blocks, collab, collab_versions, accounts, sessions, cluster_publications, cluster_mutations, cluster_crdt_documents, cluster_workspace_leases, cluster_worker_leases, cluster_event_sequences, cluster_events, cluster_event_publications, cluster_content_objects",
        )
        .expect("truncate");
    drop(client);
    let workspace = Workspace::seed("conformance-postgres");
    let collab = CollabState::new();
    store
        .persist_snapshots(&workspace, &collab)
        .expect("snapshot");
    let open = || {
        let store = PostgresStore::open(&url).expect("reopen");
        let workspace = store.load_workspace().expect("load").expect("workspace");
        let collab = store.load_collab().expect("load").expect("collab");
        let mut server =
            WorkspaceServer::with_stores(workspace, collab, store.clone(), store.clone());
        server.use_snapshot_store(store);
        server
    };
    let mut server = open();
    let key = "5a9a1f3a-1e6a-4b5f-9c4a-000000000003";
    let request =
        common::idempotency::assert_idempotency_contract(&mut server, key, "Conformance postgres");
    drop(server);
    let mut reopened = open();
    common::idempotency::assert_replay_after_restart(
        &mut reopened,
        &request,
        "Conformance postgres",
    );

    let mut admin = postgres::Client::connect(&url, postgres::NoTls).expect("postgres connect");
    admin
        .execute(
            "UPDATE cluster_mutations SET outcome_json = CASE
             WHEN mutation_id LIKE 'idempotent:%'
             THEN jsonb_set(outcome_json::jsonb, '{created_at}', '1'::jsonb)::text
             ELSE (outcome_json::jsonb - 'created_at')::text
         END WHERE workspace_id = $1",
            &[&workspace.settings.id],
        )
        .expect("age original receipt and simulate a legacy outcome");
    let mut expired = open();
    assert_eq!(expired.prune_idempotent_responses().unwrap(), 2);
    assert_eq!(expired.handle(&request).status, 201);
    assert_eq!(
        store
            .load_workspace()
            .unwrap()
            .unwrap()
            .pages
            .iter()
            .filter(|page| page.title == "Conformance postgres")
            .count(),
        2,
    );
}

#[test]
fn postgres_roundtrip_when_configured() {
    let Some(url) = common::postgres_test_url() else {
        return;
    };
    let store = PostgresStore::open(&url).expect("open");
    let mut client = postgres::Client::connect(&url, postgres::NoTls).expect("postgres connect");
    client
        .batch_execute(
            "TRUNCATE workspace_meta, workspace_pages, workspace_blocks, collab, collab_versions, accounts, sessions, cluster_publications, cluster_mutations, cluster_crdt_documents, cluster_workspace_leases, cluster_worker_leases, cluster_event_sequences, cluster_events, cluster_event_publications, cluster_content_objects",
        )
        .expect("truncate");
    drop(client);

    let workspace = Workspace::seed("postgres-tests");
    let collab = CollabState::new();
    store
        .persist_snapshots(&workspace, &collab)
        .expect("snapshot");
    assert_eq!(
        store.load_workspace().expect("load").expect("workspace"),
        workspace
    );
    assert_eq!(store.load_collab().expect("load").expect("collab"), collab);
    let workspace_id = &workspace.settings.id;
    let record = ClusterPublication {
        id: "postgres-publication".into(),
        event: ClusterEvent::AccessChanged {
            node_id: "postgres-node".into(),
            reason: "test publication".into(),
        },
    };
    let outcome = ClusterMutationOutcome {
        identity: ClusterMutationIdentity {
            id: "postgres-mutation".into(),
            member_id: "m-owner".into(),
            fingerprint: "write one".into(),
        },
        workspace_revision: workspace.version,
        collaboration_revision: collab.version,
        created_at: 0,
        response: None,
        resource: None,
    };
    store
        .persist_cluster_documents(
            workspace_id,
            Some(&workspace),
            &collab,
            &record,
            Some(&outcome),
            &ClusterCrdtChanges::default(),
        )
        .unwrap();
    let reopened = PostgresStore::open(&url).unwrap();
    let pending = reopened
        .pending_cluster_publications(workspace_id, 2)
        .unwrap();
    assert_eq!(pending.as_slice(), std::slice::from_ref(&record));
    assert_eq!(
        reopened
            .cluster_mutation_outcome(workspace_id, "m-owner", "postgres-mutation")
            .unwrap()
            .as_ref(),
        Some(&outcome)
    );
    assert!(
        reopened
            .cluster_mutation_outcome(workspace_id, "m-guest", "postgres-mutation")
            .unwrap()
            .is_none()
    );
    let mut rejected = workspace.clone();
    rejected.bump_version();
    let mut new_publication = record.clone();
    new_publication.id = "postgres-uncommitted-publication".into();
    assert!(
        reopened
            .persist_cluster_documents(
                workspace_id,
                Some(&rejected),
                &collab,
                &new_publication,
                Some(&outcome),
                &ClusterCrdtChanges::default(),
            )
            .is_err()
    );
    assert_eq!(reopened.load_workspace().unwrap().unwrap(), workspace);
    reopened
        .acknowledge_cluster_publication(workspace_id, &record.id)
        .unwrap();
    assert!(
        reopened
            .pending_cluster_publications(workspace_id, 2)
            .unwrap()
            .is_empty()
    );
    common::history_contract::assert_history_contract(|| PostgresStore::open(&url).unwrap());

    let account = Account {
        id: "account-postgres".to_string(),
        member_id: "m-owner".to_string(),
        email: "owner@workspace.local".to_string(),
        password_hash: "hash".to_string(),
        created_at: now_iso(),
    };
    store.upsert_account(&account).expect("account");
    assert_eq!(
        store
            .find_account("owner@workspace.local")
            .expect("find")
            .expect("account"),
        account
    );
    let session = Session {
        token_hash: "token-hash".to_string(),
        member_id: "m-owner".to_string(),
        created_at: now_iso(),
        expires_at: now_iso(),
    };
    store.save_session(&session).expect("session");
    assert_eq!(
        store
            .find_session("token-hash")
            .expect("find")
            .expect("session"),
        session
    );

    let mut client = postgres::Client::connect(&url, postgres::NoTls).expect("postgres connect");
    client
        .batch_execute(
            "TRUNCATE workspace_meta, workspace_pages, workspace_blocks, collab, collab_versions, accounts, sessions, cluster_publications, cluster_mutations, cluster_crdt_documents, cluster_workspace_leases, cluster_worker_leases, cluster_event_sequences, cluster_events, cluster_event_publications, cluster_content_objects",
        )
        .expect("truncate");
}

#[test]
fn postgres_obeys_transactional_snapshot_outcome_contract_when_configured() {
    let Some(url) = common::postgres_test_url() else {
        return;
    };
    let store = PostgresStore::open(&url).expect("open");
    let mut client = postgres::Client::connect(&url, postgres::NoTls).expect("postgres connect");
    client
        .batch_execute(
            "TRUNCATE workspace_meta, workspace_pages, workspace_blocks, collab, collab_versions, accounts, sessions, cluster_publications, cluster_mutations, cluster_crdt_documents, cluster_workspace_leases, cluster_worker_leases, cluster_event_sequences, cluster_events, cluster_event_publications, cluster_content_objects",
        )
        .expect("truncate");
    drop(client);
    common::transactional::assert_snapshot_outcome_contract(&store);
}

#[test]
fn postgres_obeys_structural_mutation_contract_when_configured() {
    use ion_of_notes::model::Page;

    let Some(url) = common::postgres_test_url() else {
        return;
    };
    let store = PostgresStore::open(&url).expect("open");
    let mut client = postgres::Client::connect(&url, postgres::NoTls).expect("postgres connect");
    client
        .batch_execute(
            "TRUNCATE workspace_meta, workspace_pages, workspace_blocks, collab, collab_versions, accounts, sessions, cluster_publications, cluster_mutations, cluster_crdt_documents, cluster_workspace_leases, cluster_worker_leases, cluster_event_sequences, cluster_events, cluster_event_publications, cluster_content_objects",
        )
        .expect("truncate");
    drop(client);
    let mut initial = Workspace::seed("postgres structural contract");
    let mut child = Page::new("child", "Child", "");
    child.parent = Some("p-home".into());
    initial.add_page(child).unwrap();
    let mut grand = Page::new("grand", "Grand", "");
    grand.parent = Some("child".into());
    initial.add_page(grand).unwrap();
    initial.normalize_subpage_lists();
    initial.ensure_data_sources();
    initial.ensure_views();
    initial.sync_revision_digest();
    store
        .persist_snapshots(&initial, &CollabState::new())
        .unwrap();
    drop(store);
    let open = || {
        let store = PostgresStore::open(&url).expect("reopen");
        let workspace = store.load_workspace().unwrap().unwrap();
        let collab = store.load_collab().unwrap().unwrap();
        let mut server =
            WorkspaceServer::with_stores(workspace, collab, store.clone(), store.clone());
        server.use_snapshot_store(store);
        server
    };
    common::transactional::assert_structural_mutation_contract(&initial, open);
}

#[test]
fn postgres_pool_drops_safely_inside_tokio_runtime() {
    let Some(url) = common::postgres_test_url() else {
        return;
    };
    let store = PostgresStore::open(&url).expect("open");
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()
        .expect("tokio runtime");
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        runtime.block_on(async move {
            drop(store);
        });
    }));
    assert!(
        result.is_ok(),
        "dropping synchronous PostgreSQL connections inside a Tokio runtime must not panic"
    );
    runtime.shutdown_background();
}

#[test]
fn postgres_command_sequence_preserves_invariants_when_configured() {
    use ion_of_notes::app::DesktopApi;
    use ion_of_notes::client::Client;
    use ion_of_notes::model::WorkspaceIntegrity;

    let Some(url) = common::postgres_test_url() else {
        return;
    };
    let store = PostgresStore::open(&url).expect("open");
    let mut admin = postgres::Client::connect(&url, postgres::NoTls).expect("postgres connect");
    admin
        .batch_execute(
            "TRUNCATE workspace_meta, workspace_pages, workspace_blocks, collab, collab_versions, accounts, sessions, cluster_publications, cluster_mutations, cluster_crdt_documents, cluster_workspace_leases, cluster_worker_leases, cluster_event_sequences, cluster_events, cluster_event_publications, cluster_content_objects",
        )
        .expect("truncate");
    drop(admin);
    let mut workspace = Workspace::seed("postgres-sequence");
    workspace.ensure_data_sources();
    workspace.ensure_views();
    workspace.sync_revision_digest();
    store
        .persist_snapshots(&workspace, &CollabState::new())
        .expect("seed snapshots");
    let snapshot_store = store.clone();
    let mut server =
        WorkspaceServer::with_stores(workspace, CollabState::new(), store.clone(), store.clone());
    server.use_snapshot_store(snapshot_store);
    let mut client = Client::new(DesktopApi::Local(Box::new(server)));
    let initial = client.workspace_v2().expect("initial workspace");
    let cursor = client
        .workspace_confirmation_v2(0)
        .expect("initial confirmation")
        .collaboration_cursor;
    for operation in [
        "trash",
        "restore-child",
        "move-child",
        "duplicate",
        "reorder",
        "replace-name",
    ] {
        match operation {
            "trash" => {
                client.trash_page_v2("p-projects").expect("trash");
            }
            "restore-child" => {
                client.restore_page_v2("p-tasks").expect("restore child");
            }
            "move-child" => {
                client
                    .move_page_v2("p-tasks", Some("p-home"))
                    .expect("move child");
            }
            "duplicate" => {
                client.duplicate_page_v2("p-home").expect("duplicate");
            }
            "reorder" => {
                let workspace = client.workspace_v2().expect("workspace");
                let mut ids: Vec<String> =
                    workspace.pages.iter().map(|page| page.id.clone()).collect();
                ids.rotate_left(1);
                client.reorder_pages_v2(&ids).expect("reorder");
            }
            _ => {
                let mut replacement = client.workspace_v2().expect("workspace");
                replacement.name = "Postgres sequenced".into();
                client
                    .replace_workspace_v2(&replacement)
                    .expect("replace workspace");
            }
        }
        if let DesktopApi::Local(server) = client.api_mut() {
            server.flush_persistence().expect("flush");
        }
        let workspace = client.workspace_v2().expect("workspace after operation");
        WorkspaceIntegrity::validate(&workspace).expect("integrity");
        assert_eq!(
            workspace.compute_revision_digest(),
            workspace.revision_digest,
            "digest coherence after {operation}"
        );
    }
    let final_workspace = client.workspace_v2().expect("final workspace");
    let confirmation = client
        .workspace_confirmation_v2(cursor)
        .expect("confirmation");
    if !confirmation.reset_required {
        assert_eq!(
            confirmation.apply_to(&initial).expect("reconstruction"),
            final_workspace
        );
    }
    let reopened = PostgresStore::open(&url)
        .expect("reopen")
        .load_workspace()
        .expect("load")
        .expect("workspace");
    assert_eq!(reopened, final_workspace, "durability in PostgreSQL");
}
