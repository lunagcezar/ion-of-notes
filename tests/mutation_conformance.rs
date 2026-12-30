//! Cross-adapter mutation/idempotency conformance (spec 0706).

mod common;

use ion_of_notes::collab::CollabState;
use ion_of_notes::model::Workspace;
use ion_of_notes::server::WorkspaceServer;
use ion_of_notes::store::{SnapshotStore, SqliteStore};

#[test]
fn memory_and_sqlite_share_the_idempotency_contract() {
    let mut memory = WorkspaceServer::new(Workspace::seed("conformance-memory"));
    common::idempotency::assert_idempotency_contract(
        &mut memory,
        "5a9a1f3a-1e6a-4b5f-9c4a-000000000001",
        "Conformance memory",
    );

    let dir = common::temp_dir("mutation-conformance");
    let db = dir.join("shared.sqlite");
    let workspace = Workspace::seed("conformance-sqlite");
    let collab = CollabState::new();
    SqliteStore::open(&db)
        .expect("seed store")
        .persist_snapshots(&workspace, &collab)
        .expect("seed snapshot");
    let open = || {
        let store = SqliteStore::open(&db).expect("store");
        let workspace = store.load_workspace().expect("load").expect("workspace");
        let collab = store.load_collab().expect("load").expect("collab");
        let mut server =
            WorkspaceServer::with_stores(workspace, collab, store.clone(), store.clone());
        server.use_snapshot_store(store);
        server
    };
    let mut server = open();
    let key = "5a9a1f3a-1e6a-4b5f-9c4a-000000000002";
    let request =
        common::idempotency::assert_idempotency_contract(&mut server, key, "Conformance sqlite");
    drop(server);
    let mut reopened = open();
    common::idempotency::assert_replay_after_restart(&mut reopened, &request, "Conformance sqlite");
    std::fs::remove_dir_all(dir).unwrap();
}
