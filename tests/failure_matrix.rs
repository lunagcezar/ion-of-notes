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

#[test]
fn three_way_confirmation_merges_independent_same_page_changes() {
    use ion_of_notes::model::{
        Block, BlockKind, ReconciliationResult, RichText, reconcile_workspace_confirmation,
        reconcile_workspace_confirmation_result,
    };

    let mut base = Workspace::seed("three way");
    base.bump_version();
    let mut local = base.clone();
    let page = local.page_mut("p-home").unwrap();
    page.favorite = !page.favorite;
    page.blocks.push(Block::new(
        "local-block",
        BlockKind::Paragraph,
        "local addition",
    ));
    let mut confirmed = base.clone();
    confirmed.page_mut("p-home").unwrap().title = "Peer confirmed".into();
    confirmed
        .page_mut("p-home")
        .unwrap()
        .blocks
        .iter_mut()
        .find(|block| block.id == "h2")
        .unwrap()
        .text = "Peer overview".into();
    confirmed.page_mut("p-home").unwrap().blocks[1].rich_text =
        vec![RichText::text("Peer overview")];
    confirmed.bump_version();
    let result = reconcile_workspace_confirmation_result(&base, &local, &confirmed);
    assert!(matches!(result, ReconciliationResult::Merged(_)));
    let merged = reconcile_workspace_confirmation(&base, &local, &confirmed);
    let page = merged.page("p-home").unwrap();
    assert_eq!(page.title, "Peer confirmed");
    assert!(!page.favorite);
    assert!(
        page.blocks
            .iter()
            .any(|block| block.id == "local-block" && block.text == "local addition")
    );
    assert!(
        page.blocks
            .iter()
            .any(|block| block.id == "h2" && block.text == "Peer overview")
    );
    assert_eq!(merged.version, confirmed.version);
    assert_eq!(merged.revision_digest, confirmed.revision_digest);

    let mut local_conflict = base.clone();
    local_conflict.page_mut("p-home").unwrap().title = "Local title".into();
    let mut confirmed_conflict = base.clone();
    confirmed_conflict.page_mut("p-home").unwrap().title = "Remote title".into();
    let result =
        reconcile_workspace_confirmation_result(&base, &local_conflict, &confirmed_conflict);
    match result {
        ReconciliationResult::Conflict { draft, conflicts } => {
            assert_eq!(draft.page("p-home").unwrap().title, "Local title");
            assert!(
                conflicts.iter().any(|conflict| {
                    conflict.resource == "page.p-home" && conflict.field == "title"
                }),
                "{conflicts:?}"
            );
        }
        ReconciliationResult::Merged(_) => panic!("same-field divergence must report conflict"),
    }
}

#[test]
fn stale_page_patch_cannot_overwrite_later_confirmed_edit() {
    use ion_of_notes::client::Client;

    let directory = common::temp_dir("stale-page-patch");
    let db = directory.join("shared.sqlite");
    let mut initial = Workspace::seed("stale page patch");
    initial.ensure_data_sources();
    initial.ensure_views();
    initial.sync_revision_digest();
    let collab = CollabState::new();
    SqliteStore::open(&db)
        .expect("seed store")
        .persist_snapshots(&initial, &collab)
        .expect("seed");
    let store = SqliteStore::open(&db).expect("store");
    let workspace = store.load_workspace().unwrap().unwrap();
    let collab = store.load_collab().unwrap().unwrap();
    let mut server = WorkspaceServer::with_stores(workspace, collab, store.clone(), store.clone());
    server.use_snapshot_store(store);
    let mut client = Client::new(server);
    let original = client.get_page("p-home").expect("page");
    let mut favorite_edit = original.clone();
    favorite_edit.favorite = !favorite_edit.favorite;
    client
        .update_page(&favorite_edit)
        .expect("favorite PATCH commits");
    let mut peer_edit = client.get_page("p-home").expect("fresh peer page");
    peer_edit.title = "Peer title".into();
    client
        .update_page(&peer_edit)
        .expect("peer PATCH commits from fresh base");
    let stale = client.update_page(&favorite_edit);
    assert!(stale.is_err(), "stale full-page PATCH must be rejected");
    drop(client);
    let persisted = SqliteStore::open(&db)
        .expect("reopen")
        .load_workspace()
        .unwrap()
        .unwrap();
    let page = persisted.page("p-home").unwrap();
    assert_eq!(page.title, "Peer title");
    assert!(!page.favorite);
    assert_eq!(
        persisted.compute_revision_digest(),
        persisted.revision_digest
    );
    let _ = std::fs::remove_dir_all(directory);
}

#[test]
fn shared_confirmation_controller_tracks_conflicts_and_clears_on_merge() {
    use ion_of_notes::model::{ConfirmationController, ReconciliationResult};

    let mut base = Workspace::seed("controller");
    base.bump_version();
    let mut local = base.clone();
    local.page_mut("p-home").unwrap().favorite = true;
    let mut confirmed = base.clone();
    confirmed.page_mut("p-start").unwrap().title = "Peer title".into();
    confirmed.bump_version();
    let mut controller = ConfirmationController::new();
    let outcome = controller.confirm(&base, &local, &confirmed);
    assert!(outcome.conflicts.is_empty());
    assert!(!controller.has_conflicts());
    assert!(outcome.workspace.page("p-home").unwrap().favorite);
    assert_eq!(
        outcome.workspace.page("p-start").unwrap().title,
        "Peer title"
    );

    let mut conflicting_local = base.clone();
    conflicting_local.page_mut("p-home").unwrap().title = "Local title".into();
    let mut conflicting_confirmed = base.clone();
    conflicting_confirmed.page_mut("p-home").unwrap().title = "Remote title".into();
    conflicting_confirmed.bump_version();
    let conflict = controller.confirm(&base, &conflicting_local, &conflicting_confirmed);
    assert!(
        conflict
            .conflicts
            .iter()
            .any(|item| item.resource == "page.p-home" && item.field == "title")
    );
    assert!(controller.has_conflicts());
    assert_eq!(controller.conflicts(), conflict.conflicts.as_slice());
    assert_eq!(
        conflict.workspace.page("p-home").unwrap().title,
        "Local title",
        "conflict controller retains the local draft"
    );
    assert!(matches!(
        ion_of_notes::model::reconcile_workspace_confirmation_result(&base, &local, &confirmed),
        ReconciliationResult::Merged(_)
    ));
    let clean = controller.confirm(&base, &local, &confirmed);
    assert!(clean.conflicts.is_empty());
    assert!(!controller.has_conflicts());
}
