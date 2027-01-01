//! Consecutive-failure matrix and restart scenarios (spec 0771).

mod common;

use ion_of_notes::collab::CollabState;
use ion_of_notes::model::{Page, Workspace, reconcile_workspace_confirmation};
use ion_of_notes::server::WorkspaceServer;
use ion_of_notes::server::{
    API_VERSION, ApiRequest, ApiResponse, Envelope, Method, RequestTransport,
};
use ion_of_notes::store::SnapshotStore;
use ion_of_notes::store::sqlite::SqliteStore;

fn data<T: serde::de::DeserializeOwned>(response: ApiResponse) -> T {
    let envelope: Envelope<T> = serde_json::from_str(&response.body).unwrap();
    envelope.data.unwrap()
}
fn v2(method: Method, path: &str, body: Option<String>) -> ApiRequest {
    ApiRequest::new(method, path, body)
        .with_header("ion-of-notes-version", API_VERSION)
        .with_header("authorization", "Bearer owner-token")
}

#[test]
fn concurrent_peer_edit_survives_stale_replacement_and_restart() {
    let directory = common::temp_dir("failure-matrix-peer");
    let db = directory.join("shared.sqlite");
    let initial = Workspace::seed("failure matrix peer");
    let collab = CollabState::new();
    SqliteStore::open(&db)
        .expect("seed store")
        .persist_snapshots(&initial, &collab)
        .expect("seed");
    let open = || {
        let store = SqliteStore::open(&db).expect("store");
        let workspace = store.load_workspace().unwrap().unwrap();
        let collab = store.load_collab().unwrap().unwrap();
        let mut server =
            WorkspaceServer::with_stores(workspace, collab, store.clone(), store.clone());
        server.use_snapshot_store(store);
        server
    };
    let mut server = open();
    let initial_copy: Workspace = data(server.handle(&v2(Method::Get, "/api/v2/workspace", None)));
    let mut local = initial_copy.page("p-home").unwrap().clone();
    local.title = "Local edit".into();
    assert_eq!(
        server
            .handle(&v2(
                Method::Patch,
                "/api/pages/p-home",
                Some(serde_json::to_string(&local).unwrap())
            ))
            .status,
        200
    );
    let mut peer = initial_copy.page("p-start").unwrap().clone();
    peer.title = "Peer edit".into();
    assert_eq!(
        server
            .handle(&v2(
                Method::Patch,
                "/api/pages/p-start",
                Some(serde_json::to_string(&peer).unwrap())
            ))
            .status,
        200
    );
    let mut stale = initial_copy.clone();
    stale.page_mut("p-home").unwrap().title = "Local edit".into();
    stale.version = server.workspace.version;
    let rejected = server.handle(&v2(
        Method::Put,
        "/api/v2/workspace",
        Some(serde_json::to_string(&stale).unwrap()),
    ));
    assert_eq!(rejected.status, 400);
    drop(server);
    let restarted = open();
    assert_eq!(
        restarted.workspace.page("p-start").unwrap().title,
        "Peer edit"
    );
    assert_eq!(
        restarted.workspace.page("p-home").unwrap().title,
        "Local edit"
    );
    let _ = std::fs::remove_dir_all(directory);
}

#[test]
fn confirmation_reconciliation_keeps_peer_page_creation_and_local_duplicate() {
    let mut base = Workspace::seed("matrix reconcile");
    base.bump_version();
    let mut local = base.clone();
    local.page_mut("p-home").unwrap().title = "Local copy source edit".into();
    let mut duplicate = Page::new("local-copy", "Home (copy)", "");
    duplicate.parent = local.page("p-home").unwrap().parent.clone();
    local.add_page(duplicate).unwrap();
    let mut confirmed = base.clone();
    confirmed
        .add_page(Page::new("peer-copy", "Peer page", ""))
        .unwrap();
    confirmed.page_mut("p-start").unwrap().title = "Peer edit".into();
    confirmed.bump_version();
    let merged = reconcile_workspace_confirmation(&base, &local, &confirmed);
    assert!(merged.page("peer-copy").is_some());
    assert!(merged.page("local-copy").is_some());
    assert_eq!(
        merged.page("p-home").unwrap().title,
        "Local copy source edit"
    );
    assert_eq!(merged.page("p-start").unwrap().title, "Peer edit");
    assert_eq!(merged.version, confirmed.version);
    assert_eq!(merged.revision_digest, confirmed.revision_digest);
}
