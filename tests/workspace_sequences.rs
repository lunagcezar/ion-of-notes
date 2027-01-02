//! Deterministic command-sequence invariants across memory and SQLite adapters
//! (spec 0835).

mod common;

use ion_of_notes::app::DesktopApi;
use ion_of_notes::client::Client;
use ion_of_notes::collab::CollabState;
use ion_of_notes::model::{PageDraft, Workspace, WorkspaceIntegrity};
use ion_of_notes::ops::{backup_workspace, restore_workspace};
use ion_of_notes::server::WorkspaceServer;
use ion_of_notes::store::{SnapshotStore, SqliteStore};
use std::path::Path;

fn run_sequence(
    mut client: Client<DesktopApi>,
    seed: u64,
    steps: usize,
    sqlite_database: Option<&Path>,
) -> Workspace {
    let mut flush = |client: &mut Client<DesktopApi>| {
        if let DesktopApi::Local(server) = client.api_mut() {
            server.flush_persistence().expect("flush persistence");
        }
    };
    let previous =
        common::sequence::run_deterministic_sequence(&mut client, seed, steps, &mut flush);
    if let Some(database) = sqlite_database {
        let persisted = SqliteStore::open(database)
            .expect("reopen sqlite")
            .load_workspace()
            .expect("load persisted")
            .expect("persisted workspace");
        assert_eq!(persisted, previous, "durability after SQLite reopen");
        let root = database.parent().expect("database parent");
        let uploads = root.join("uploads");
        std::fs::create_dir_all(&uploads).expect("uploads dir");
        let bundle = root.join("bundle");
        let destination = root.join("restored");
        backup_workspace(database, &uploads, &bundle).expect("backup sequence workspace");
        restore_workspace(&bundle, &destination).expect("restore sequence workspace");
        let restored = SqliteStore::open(destination.join("database.sqlite3"))
            .expect("open restored")
            .load_workspace()
            .expect("load restored")
            .expect("restored workspace");
        assert_eq!(restored, previous, "backup/restore recoverability");
        WorkspaceIntegrity::validate(&restored).expect("restored integrity");
    }
    previous
}

#[test]
fn deterministic_command_sequences_preserve_invariants_in_memory_and_sqlite() {
    let mut workspace = Workspace::seed("sequence-memory");
    workspace.ensure_data_sources();
    workspace.ensure_views();
    workspace.sync_revision_digest();
    let memory = Client::new(DesktopApi::Local(Box::new(WorkspaceServer::new(
        workspace.clone(),
    ))));
    let final_memory = run_sequence(memory, 0x5100_1234, 36, None);
    assert!(
        final_memory.pages.len() > Workspace::seed("seed").pages.len(),
        "sequence creates pages and keeps them coherent"
    );

    let root = common::temp_dir("workspace-sequence-sqlite");
    let database = root.join("database.sqlite3");
    let store = SqliteStore::open(&database).expect("sqlite store");
    store
        .persist_snapshots(&workspace.clone(), &CollabState::new())
        .expect("seed snapshots");
    let mut server =
        WorkspaceServer::with_stores(workspace, CollabState::new(), store.clone(), store.clone());
    server.use_snapshot_store(store);
    let sqlite = Client::new(DesktopApi::Local(Box::new(server)));
    let final_sqlite = run_sequence(sqlite, 0x5100_1234, 36, Some(&database));
    assert_eq!(
        final_memory
            .pages
            .iter()
            .map(|p| &p.title)
            .collect::<Vec<_>>(),
        final_sqlite
            .pages
            .iter()
            .map(|p| &p.title)
            .collect::<Vec<_>>(),
        "same deterministic sequence yields equivalent page content on both adapters"
    );
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn structural_subtree_sequence_restores_coherently_before_restart_backup_and_restore() {
    let workspace = Workspace::seed("structural-sequence");
    let root = common::temp_dir("workspace-structural-sequence");
    let database = root.join("database.sqlite3");
    let store = SqliteStore::open(&database).expect("sqlite store");
    store
        .persist_snapshots(&workspace.clone(), &CollabState::new())
        .expect("seed snapshots");
    let mut server =
        WorkspaceServer::with_stores(workspace, CollabState::new(), store.clone(), store.clone());
    server.use_snapshot_store(store);
    let mut client = Client::new(DesktopApi::Local(Box::new(server)));

    client.trash_page_v2("p-projects").expect("trash parent");
    client.restore_page_v2("p-tasks").expect("restore child");
    let workspace = client.workspace_v2().expect("workspace");
    assert!(!workspace.page("p-projects").unwrap().trashed);
    assert!(!workspace.page("p-tasks").unwrap().trashed);
    client
        .move_page_v2("p-tasks", Some("p-home"))
        .expect("move subtree");
    client
        .duplicate_page_v2("p-home")
        .expect("duplicate subtree page");
    let full = client.workspace_v2().expect("final structural workspace");
    assert!(WorkspaceIntegrity::validate(&full).is_ok());
    assert_eq!(full.compute_revision_digest(), full.revision_digest);
    if let DesktopApi::Local(server) = client.api_mut() {
        server.flush_persistence().expect("flush");
    }
    let bundle = root.join("bundle");
    let uploads = root.join("uploads");
    std::fs::create_dir_all(&uploads).unwrap();
    backup_workspace(&database, &uploads, &bundle).expect("backup");
    let destination = root.join("restored");
    restore_workspace(&bundle, &destination).expect("restore");
    let restored = SqliteStore::open(destination.join("database.sqlite3"))
        .unwrap()
        .load_workspace()
        .unwrap()
        .unwrap();
    assert_eq!(restored, full);
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn page_mutation_responses_match_get_replay_restart_and_backup() {
    use ion_of_notes::model::Page;
    use ion_of_notes::ops::{backup_workspace, restore_workspace};
    use ion_of_notes::server::{API_VERSION, ApiRequest, Envelope, Method, RequestTransport};

    let root = common::temp_dir("mutation-conformance");
    let database = root.join("database.sqlite3");
    let uploads = root.join("uploads");
    std::fs::create_dir_all(&uploads).unwrap();
    let mut workspace = Workspace::seed("mutation-conformance");
    workspace.ensure_data_sources();
    workspace.ensure_views();
    workspace.sync_revision_digest();
    let seed = SqliteStore::open(&database).expect("seed store");
    seed.persist_snapshots(&workspace, &CollabState::new())
        .expect("seed snapshots");
    let mut server =
        WorkspaceServer::with_stores(workspace, CollabState::new(), seed.clone(), seed.clone());
    server.use_snapshot_store(seed);
    let mut client = Client::new(DesktopApi::Local(Box::new(server)));

    let created = client
        .create_page_v2(&PageDraft {
            title: "Response conformance".into(),
            icon: "R".into(),
            parent: Some("p-home".into()),
        })
        .expect("create");
    assert_eq!(client.get_page_v2(&created.id).unwrap(), created);
    let noop = created.clone();
    let noop = client.update_page_v2(&noop).expect("no-op PATCH");
    assert_eq!(noop.edit_revision, created.edit_revision);
    assert_eq!(client.get_page_v2(&created.id).unwrap(), noop);
    let mut edited = noop.clone();
    edited.title = "Edited response".into();
    let edited = client.update_page_v2(&edited).expect("content PATCH");
    assert_eq!(client.get_page_v2(&created.id).unwrap(), edited);
    let moved = client
        .move_page_v2(&created.id, Some("p-start"))
        .expect("move");
    assert_eq!(client.get_page_v2(&created.id).unwrap(), moved);
    let copy = client.duplicate_page_v2(&created.id).expect("duplicate");
    assert_eq!(client.get_page_v2(&copy.id).unwrap(), copy);
    let mut replaced = client.workspace_v2().expect("workspace");
    replaced.name = "Conformance replaced".into();
    let replaced = client
        .replace_workspace_v2(&replaced)
        .expect("replace workspace");
    assert_eq!(client.workspace_v2().expect("GET workspace"), replaced);
    if let DesktopApi::Local(server) = client.api_mut() {
        server.flush_persistence().expect("flush");
    }
    let final_workspace = client.workspace_v2().expect("final workspace");
    drop(client);

    let reopened_store = SqliteStore::open(&database).expect("reopen store");
    let reopened_workspace = reopened_store
        .load_workspace()
        .expect("load workspace")
        .expect("workspace");
    let reopened_collab = reopened_store
        .load_collab()
        .expect("load collab")
        .expect("collab");
    assert_eq!(reopened_workspace, final_workspace);
    assert_eq!(reopened_workspace.page(&moved.id), Some(&moved));
    assert_eq!(reopened_workspace.page(&copy.id), Some(&copy));

    let mut restarted = WorkspaceServer::with_stores(
        reopened_workspace.clone(),
        reopened_collab.clone(),
        reopened_store.clone(),
        reopened_store.clone(),
    );
    restarted.use_snapshot_store(reopened_store);
    let key = "5a9a1f3a-1e6a-4b5f-9c4a-000000000044";
    let draft = PageDraft {
        title: "Keyed conformance page".into(),
        icon: "K".into(),
        parent: Some("p-home".into()),
    };
    let body = serde_json::to_string(&draft).unwrap();
    let request = ApiRequest::new(Method::Post, "/api/v2/pages", Some(body))
        .with_header("ion-of-notes-version", API_VERSION)
        .with_header("authorization", "Bearer owner-token")
        .with_header("Idempotency-Key", key);
    let response = restarted.handle(&request);
    assert_eq!(response.status, 201, "{}", response.body);
    let envelope: Envelope<Page> = serde_json::from_str(&response.body).expect("envelope");
    let created_keyed = envelope.data.expect("page");
    let get_request = ApiRequest::new(
        Method::Get,
        format!("/api/v2/pages/{}", created_keyed.id),
        None,
    )
    .with_header("ion-of-notes-version", API_VERSION)
    .with_header("authorization", "Bearer owner-token");
    let get_response = restarted.handle(&get_request);
    let get_envelope: Envelope<Page> =
        serde_json::from_str(&get_response.body).expect("GET envelope");
    assert_eq!(
        get_envelope.data.expect("GET page"),
        created_keyed,
        "keyed create response must match GET"
    );
    let replay = restarted.handle(&request);
    assert_eq!(replay.status, 201);
    let replay_envelope: Envelope<Page> =
        serde_json::from_str(&replay.body).expect("replay envelope");
    assert_eq!(
        replay_envelope.data.expect("replayed page"),
        created_keyed,
        "idempotent replay must return the normalized page"
    );

    let final_workspace = restarted.workspace.clone();
    drop(restarted);
    let bundle = root.join("bundle");
    backup_workspace(&database, &uploads, &bundle).expect("backup final workspace");
    let restored_destination = root.join("restored");
    restore_workspace(&bundle, &restored_destination).expect("restore final workspace");
    let restored_store =
        SqliteStore::open(restored_destination.join("database.sqlite3")).expect("open restored");
    let restored_workspace = restored_store
        .load_workspace()
        .expect("load restored workspace")
        .expect("restored workspace");
    assert_eq!(
        restored_workspace, final_workspace,
        "backup/restore must preserve normalized mutation results"
    );
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn deterministic_sequence_matrix_matches_memory_sqlite_and_http_transport() {
    use ion_of_notes::remote::RemoteRest;
    use ion_of_notes::server::OWNER_TOKEN;
    use ion_of_notes::server::web::router;

    let mut workspace = Workspace::seed("sequence-matrix");
    workspace.ensure_data_sources();
    workspace.ensure_views();
    workspace.sync_revision_digest();

    let memory = Client::new(DesktopApi::Local(Box::new(WorkspaceServer::new(
        workspace.clone(),
    ))));
    let final_memory = run_sequence(memory, 0x5100_1234, 36, None);
    let memory_signature = common::sequence::content_signature(&final_memory);

    let root = common::temp_dir("workspace-sequence-http");
    let database = root.join("database.sqlite3");
    let store = SqliteStore::open(&database).expect("sqlite store");
    store
        .persist_snapshots(&workspace.clone(), &CollabState::new())
        .expect("seed snapshots");
    let mut server = WorkspaceServer::with_stores(
        workspace.clone(),
        CollabState::new(),
        store.clone(),
        store.clone(),
    );
    server.use_snapshot_store(store);
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .expect("runtime");
    let (base, handle) = runtime.block_on(common::start_loopback(router(server)));
    let rest = RemoteRest::connect(&base, OWNER_TOKEN);
    let mut client = Client::with_token(rest, OWNER_TOKEN);
    let final_http =
        common::sequence::run_deterministic_sequence(&mut client, 0x5100_1234, 36, |_| {});
    handle.abort();
    drop(runtime);
    assert_eq!(
        common::sequence::content_signature(&final_http),
        memory_signature,
        "HTTP transport sequence matches in-process memory adapter"
    );
    let persisted = SqliteStore::open(&database)
        .expect("reopen sqlite after HTTP sequence")
        .load_workspace()
        .expect("load persisted HTTP workspace")
        .expect("persisted workspace");
    assert_eq!(
        persisted, final_http,
        "HTTP mutation persistence matches final workspace"
    );
    let _ = std::fs::remove_dir_all(root);
}
