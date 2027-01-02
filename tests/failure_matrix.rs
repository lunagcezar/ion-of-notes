//! Consecutive-failure matrix and restart scenarios (spec 0771).

mod common;

use ion_of_notes::collab::CollabState;
use ion_of_notes::model::{Page, Workspace, reconcile_workspace_confirmation};
use ion_of_notes::server::WorkspaceServer;
use ion_of_notes::server::{
    API_VERSION, ApiRequest, ApiResponse, CollabTransport, Envelope, Method, RequestTransport,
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
    let context = controller
        .conflict_context()
        .expect("conflict preserves base/local/remote context");
    assert_eq!(
        context.base.page("p-home").unwrap().title,
        "Home",
        "conflict context keeps the base value"
    );
    assert_eq!(context.local.page("p-home").unwrap().title, "Local title");
    assert_eq!(context.remote.page("p-home").unwrap().title, "Remote title");
    assert_eq!(context.remote_revision, conflicting_confirmed.version);
    assert_eq!(
        conflict.workspace.page("p-home").unwrap().title,
        "Local title",
        "conflict controller retains the local draft"
    );
    assert!(matches!(
        ion_of_notes::model::reconcile_workspace_confirmation_result(&base, &local, &confirmed),
        ReconciliationResult::Merged(_)
    ));
    let repeated = controller.confirm(&base, &local, &confirmed);
    assert_eq!(
        repeated.conflicts, conflict.conflicts,
        "repeated confirmation must remain conflicted until explicit resolution"
    );
    controller.clear_conflicts();
    let clean = controller.confirm(&base, &local, &confirmed);
    assert!(clean.conflicts.is_empty());
    assert!(!controller.has_conflicts());
}

#[derive(Clone, Copy, Debug)]
enum MatrixOperation {
    CreatePage,
    PatchPage,
    CreateComment,
    CreateUpload,
}

#[derive(Clone, Copy, Debug)]
enum MatrixFault {
    BeforeCommit,
    LostCommit,
    TruncatedSuccess,
    RestartAfterLostCommit,
}

struct MatrixTransport {
    inner: WorkspaceServer,
    fault: MatrixFault,
    fired: bool,
}

impl RequestTransport for MatrixTransport {
    fn handle(&mut self, request: &ApiRequest) -> ApiResponse {
        if !self.fired {
            self.fired = true;
            match self.fault {
                MatrixFault::BeforeCommit => {
                    return ApiResponse {
                        status: 503,
                        body: "simulated pre-commit outage".into(),
                        request_id: None,
                    };
                }
                MatrixFault::LostCommit | MatrixFault::RestartAfterLostCommit => {
                    let committed = self.inner.handle(request);
                    assert!(
                        (200..300).contains(&committed.status),
                        "lost-ack fault must commit first: {}",
                        committed.body
                    );
                    return ApiResponse {
                        status: 503,
                        body: "simulated lost response after commit".into(),
                        request_id: None,
                    };
                }
                MatrixFault::TruncatedSuccess => {
                    let mut committed = self.inner.handle(request);
                    assert!(
                        (200..300).contains(&committed.status),
                        "truncated-response fault must commit first: {}",
                        committed.body
                    );
                    committed.body = "{\"data\":".into();
                    return committed;
                }
            }
        }
        self.inner.handle(request)
    }
}

impl CollabTransport for MatrixTransport {
    fn crdt_sync(
        &mut self,
        page_id: &str,
        vector: Option<&[u8]>,
    ) -> Result<(Vec<u8>, Vec<u8>), String> {
        self.inner.crdt_sync(page_id, vector)
    }
    fn apply_crdt_update(
        &mut self,
        page_id: &str,
        update: &[u8],
        actor: &str,
    ) -> Result<Vec<u8>, String> {
        self.inner.apply_crdt_update(page_id, update, actor)
    }
    fn subscribe_realtime(
        &self,
    ) -> Option<tokio::sync::broadcast::Receiver<ion_of_notes::server::realtime::ServerMessage>>
    {
        None
    }
    fn publish_awareness(
        &mut self,
        awareness: ion_of_notes::server::realtime::Awareness,
    ) -> Result<(), String> {
        self.inner.publish_awareness(awareness)
    }
}

#[test]
fn parametrized_operation_failure_matrix_preserves_single_effect() {
    use ion_of_notes::model::{CommentInput, ParentDto, RichText};
    use ion_of_notes::server::{ApiResponse, Method, RequestTransport};

    let operations = [
        MatrixOperation::CreatePage,
        MatrixOperation::PatchPage,
        MatrixOperation::CreateComment,
        MatrixOperation::CreateUpload,
    ];
    let faults = [
        MatrixFault::BeforeCommit,
        MatrixFault::LostCommit,
        MatrixFault::TruncatedSuccess,
        MatrixFault::RestartAfterLostCommit,
    ];
    for (operation_index, operation) in operations.into_iter().enumerate() {
        for (fault_index, fault) in faults.into_iter().enumerate() {
            let case = format!("matrix-{operation:?}-{fault:?}");
            let directory = common::temp_dir(&case);
            let db = directory.join("shared.sqlite");
            let mut initial = Workspace::seed(&case);
            initial.ensure_data_sources();
            initial.ensure_views();
            initial.sync_revision_digest();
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
            let expected = format!("matrix-{operation:?}-{fault:?}-{case}");
            let request = match operation {
                MatrixOperation::CreatePage => v2(
                    Method::Post,
                    "/api/v2/pages",
                    Some(serde_json::json!({"title": expected, "icon": ""}).to_string()),
                ),
                MatrixOperation::PatchPage => {
                    let mut page = initial.page("p-home").unwrap().clone();
                    page.title = expected.clone();
                    v2(
                        Method::Patch,
                        "/api/v2/pages/p-home",
                        Some(serde_json::to_string(&page).unwrap()),
                    )
                }
                MatrixOperation::CreateComment => v2(
                    Method::Post,
                    "/api/v2/comments",
                    Some(
                        serde_json::to_string(&CommentInput {
                            parent: ParentDto::Page {
                                page_id: "p-home".into(),
                            },
                            discussion_id: None,
                            property_id: None,
                            anchor: None,
                            rich_text: vec![RichText::text(&expected)],
                            attachments: Vec::new(),
                            display_name: None,
                        })
                        .unwrap(),
                    ),
                ),
                MatrixOperation::CreateUpload => v2(
                    Method::Post,
                    "/api/v2/file_uploads",
                    Some(
                        serde_json::json!({
                            "filename": format!("{expected}.txt"),
                            "content_type": "text/plain",
                            "content_length": 4,
                            "page_id": "p-home"
                        })
                        .to_string(),
                    ),
                ),
            }
            .with_header(
                "Idempotency-Key",
                format!("00000000-0000-4000-8000-{operation_index:06}{fault_index:06}"),
            );
            let mut transport = MatrixTransport {
                inner: open(),
                fault,
                fired: false,
            };
            let first = transport.handle(&request);
            match fault {
                MatrixFault::TruncatedSuccess => {
                    assert!((200..300).contains(&first.status));
                    assert!(serde_json::from_str::<serde_json::Value>(&first.body).is_err());
                }
                _ => assert_eq!(first.status, 503, "unexpected first status: {}", first.body),
            }
            let server: WorkspaceServer = if matches!(fault, MatrixFault::RestartAfterLostCommit) {
                drop(transport);
                let mut restarted = open();
                let second = restarted.handle(&request);
                assert!(
                    (200..300).contains(&second.status),
                    "restart retry failed for {operation:?}/{fault:?}: {}",
                    second.body
                );
                // Reopen again to assert durable single effect rather than only memory.
                open()
            } else {
                let second: ApiResponse = transport.handle(&request);
                assert!(
                    (200..300).contains(&second.status),
                    "retry failed for {operation:?}/{fault:?}: {}",
                    second.body
                );
                transport.inner
            };
            match operation {
                MatrixOperation::CreatePage => {
                    assert_eq!(
                        server
                            .workspace
                            .pages
                            .iter()
                            .filter(|page| page.title == expected)
                            .count(),
                        1,
                        "{case}"
                    );
                }
                MatrixOperation::PatchPage => {
                    let page = server.workspace.page("p-home").unwrap();
                    assert_eq!(page.title, expected, "{case}");
                    assert_eq!(
                        page.edit_revision, 1,
                        "replay must not reapply PATCH {case}"
                    );
                }
                MatrixOperation::CreateComment => {
                    assert_eq!(
                        server
                            .workspace
                            .comments
                            .iter()
                            .filter(|comment| comment
                                .rich_text
                                .iter()
                                .any(|text| text.plain_text() == expected))
                            .count(),
                        1,
                        "{case}"
                    );
                }
                MatrixOperation::CreateUpload => {
                    assert_eq!(
                        server
                            .workspace
                            .file_uploads
                            .iter()
                            .filter(|upload| upload.filename.as_deref()
                                == Some(format!("{expected}.txt").as_str()))
                            .count(),
                        1,
                        "{case}"
                    );
                }
            }
            assert_eq!(
                server.workspace.compute_revision_digest(),
                server.workspace.revision_digest,
                "{case}"
            );
            let _ = std::fs::remove_dir_all(directory);
        }
    }
}

#[test]
fn stale_page_patch_is_rejected_after_crdt_trash_and_full_replace() {
    use ion_of_notes::store::SnapshotStore;
    use ion_of_notes::store::sqlite::SqliteStore;
    use yrs::updates::decoder::Decode;
    use yrs::{Doc, ReadTxn, StateVector, Text, Transact, Update};

    fn open(db: &std::path::Path) -> WorkspaceServer {
        let store = SqliteStore::open(db).expect("store");
        let workspace = store.load_workspace().unwrap().unwrap();
        let collab = store.load_collab().unwrap().unwrap();
        let mut server =
            WorkspaceServer::with_stores(workspace, collab, store.clone(), store.clone());
        server.use_snapshot_store(store);
        server
    }

    for scenario in ["crdt", "trash", "replace"] {
        let directory = common::temp_dir(&format!("stale-after-{scenario}"));
        let db = directory.join("shared.sqlite");
        let mut initial = Workspace::seed(&format!("stale mutation {scenario}"));
        initial.ensure_data_sources();
        initial.ensure_views();
        initial.sync_revision_digest();
        let collab = CollabState::new();
        SqliteStore::open(&db)
            .expect("seed store")
            .persist_snapshots(&initial, &collab)
            .expect("seed");
        let mut server = open(&db);
        let stale = server.workspace.page("p-home").unwrap().clone();
        match scenario {
            "crdt" => {
                let block_id = stale.blocks[0].id.clone();
                let (initial_update, _) = server.crdt_sync("p-home", None).unwrap();
                let doc = Doc::new();
                let text_ref = doc.get_or_insert_text(format!("block:{block_id}"));
                doc.transact_mut()
                    .apply_update(Update::decode_v1(&initial_update).unwrap())
                    .unwrap();
                let update = {
                    let mut txn = doc.transact_mut();
                    text_ref.insert(&mut txn, 0, "PEER ");
                    txn.encode_diff_v1(&StateVector::default())
                };
                server
                    .apply_crdt_update("p-home", &update, "m-owner")
                    .expect("CRDT update");
            }
            "trash" => {
                let response = server.handle(&v2(Method::Post, "/api/v2/pages/p-home/trash", None));
                assert_eq!(response.status, 200, "{}", response.body);
            }
            "replace" => {
                let mut peer = server.workspace.clone();
                peer.page_mut("p-home").unwrap().title = "peer".into();
                let response = server.handle(&v2(
                    Method::Put,
                    "/api/v2/workspace",
                    Some(serde_json::to_string(&peer).unwrap()),
                ));
                assert_eq!(response.status, 200, "{}", response.body);
            }
            _ => unreachable!(),
        }
        let mut stale_edit = stale.clone();
        stale_edit.favorite = !stale_edit.favorite;
        if scenario == "trash" {
            stale_edit.title = "stale title overwrite".into();
        }
        let rejected = server.handle(&v2(
            Method::Patch,
            "/api/v2/pages/p-home",
            Some(serde_json::to_string(&stale_edit).unwrap()),
        ));
        assert_eq!(
            rejected.status, 400,
            "stale PATCH must be rejected after {scenario}: {}",
            rejected.body
        );
        drop(server);
        let persisted = SqliteStore::open(&db)
            .expect("reopen")
            .load_workspace()
            .unwrap()
            .unwrap();
        let page = persisted.page("p-home").unwrap();
        match scenario {
            "crdt" => {
                assert!(
                    page.blocks
                        .iter()
                        .any(|block| block.text.starts_with("PEER ")),
                    "CRDT-confirmed text must survive stale PATCH"
                );
                assert_eq!(
                    page.favorite, stale.favorite,
                    "rejected stale favorite change must not apply"
                );
            }
            "trash" => {
                assert!(page.trashed, "trash state must survive stale PATCH");
                assert_eq!(page.title, stale.title);
            }
            "replace" => {
                assert_eq!(page.title, "peer");
                assert_eq!(page.favorite, stale.favorite);
            }
            _ => unreachable!(),
        }
        assert_eq!(
            persisted.compute_revision_digest(),
            persisted.revision_digest
        );
        let _ = std::fs::remove_dir_all(directory);
    }
}

#[test]
fn structural_page_mutations_survive_sqlite_reopen() {
    use ion_of_notes::model::BlockKind;
    use ion_of_notes::store::SnapshotStore;
    use ion_of_notes::store::sqlite::SqliteStore;

    fn open(db: &std::path::Path) -> WorkspaceServer {
        let store = SqliteStore::open(db).expect("store");
        let workspace = store.load_workspace().unwrap().unwrap();
        let collab = store.load_collab().unwrap().unwrap();
        let mut server =
            WorkspaceServer::with_stores(workspace, collab, store.clone(), store.clone());
        server.use_snapshot_store(store);
        server
    }
    fn close_and_load(server: WorkspaceServer, db: &std::path::Path) -> Workspace {
        drop(server);
        SqliteStore::open(db)
            .expect("reopen")
            .load_workspace()
            .unwrap()
            .unwrap()
    }
    fn marker_count(page: &Workspace, parent: &str, child: &str) -> usize {
        page.page(parent)
            .unwrap()
            .blocks
            .iter()
            .filter(|block| block.kind == BlockKind::ChildPage && block.text == child)
            .count()
    }

    for case in ["order", "tree_trash", "tree_restore", "child_marker"] {
        let directory = common::temp_dir(&format!("structural-{case}"));
        let db = directory.join("shared.sqlite");
        let mut initial = Workspace::seed(&format!("structural {case}"));
        let mut child = ion_of_notes::model::Page::new("child", "Child", "");
        child.parent = Some("p-home".to_string());
        initial.add_page(child).unwrap();
        initial.normalize_subpage_lists();
        if case == "tree_restore" {
            initial.trash_page("child");
        }
        initial.ensure_data_sources();
        initial.ensure_views();
        initial.sync_revision_digest();
        let collab = CollabState::new();
        SqliteStore::open(&db)
            .expect("seed store")
            .persist_snapshots(&initial, &collab)
            .expect("seed");
        let mut server = open(&db);
        match case {
            "order" => {
                let ids: Vec<String> = server
                    .workspace
                    .pages
                    .iter()
                    .rev()
                    .map(|page| page.id.clone())
                    .collect();
                let response = server.handle(&v2(
                    Method::Post,
                    "/api/v2/pages/reorder",
                    Some(serde_json::json!({ "ids": ids }).to_string()),
                ));
                assert_eq!(response.status, 200, "{}", response.body);
                let persisted = close_and_load(server, &db);
                assert_eq!(
                    persisted
                        .pages
                        .iter()
                        .map(|page| page.id.clone())
                        .collect::<Vec<_>>(),
                    ids,
                    "reorder must survive SQLite reopen"
                );
                assert_eq!(
                    persisted.compute_revision_digest(),
                    persisted.revision_digest
                );
            }
            "tree_trash" => {
                let response = server.handle(&v2(Method::Post, "/api/v2/pages/child/trash", None));
                assert_eq!(response.status, 200, "{}", response.body);
                let persisted = close_and_load(server, &db);
                assert!(persisted.page("child").unwrap().trashed);
                assert_eq!(marker_count(&persisted, "p-home", "child"), 0);
                assert_eq!(
                    persisted.compute_revision_digest(),
                    persisted.revision_digest
                );
            }
            "tree_restore" => {
                let response =
                    server.handle(&v2(Method::Post, "/api/v2/pages/child/restore", None));
                assert_eq!(response.status, 200, "{}", response.body);
                let persisted = close_and_load(server, &db);
                assert!(!persisted.page("child").unwrap().trashed);
                assert_eq!(marker_count(&persisted, "p-home", "child"), 1);
                assert_eq!(
                    persisted.compute_revision_digest(),
                    persisted.revision_digest
                );
            }
            "child_marker" => {
                let response = server.handle(&v2(Method::Post, "/api/v2/pages/child/trash", None));
                assert_eq!(response.status, 200, "{}", response.body);
                let persisted = close_and_load(server, &db);
                assert_eq!(
                    marker_count(&persisted, "p-home", "child"),
                    0,
                    "parent marker removal must survive SQLite reopen"
                );
                assert_eq!(
                    persisted.compute_revision_digest(),
                    persisted.revision_digest
                );
            }
            _ => unreachable!(),
        }
        let _ = std::fs::remove_dir_all(directory);
    }
}

#[test]
fn confirmation_reconciliation_preserves_remote_order_and_insertions() {
    use ion_of_notes::model::{
        Block, BlockKind, ReconciliationResult, reconcile_workspace_confirmation,
        reconcile_workspace_confirmation_result,
    };

    let mut base = Workspace::seed("order reconcile");
    base.bump_version();
    let original_ids: Vec<String> = base.pages.iter().map(|page| page.id.clone()).collect();
    let mut confirmed = base.clone();
    confirmed.replace_pages(confirmed.pages.iter().rev().cloned().collect::<Vec<_>>());
    let confirmed_ids: Vec<String> = confirmed.pages.iter().map(|page| page.id.clone()).collect();
    let result = reconcile_workspace_confirmation_result(&base, &base, &confirmed);
    match result {
        ReconciliationResult::Merged(workspace) => {
            assert_eq!(
                workspace
                    .pages
                    .iter()
                    .map(|page| page.id.clone())
                    .collect::<Vec<_>>(),
                confirmed_ids,
                "remote-only reorder must be adopted without creating a local reorder"
            );
        }
        ReconciliationResult::Conflict { conflicts, .. } => {
            panic!("unexpected conflicts {conflicts:?}")
        }
    }
    assert!(
        confirmed_ids != original_ids,
        "fixture must actually reorder the workspace"
    );
    let confirmed_projection = reconcile_workspace_confirmation(&base, &base, &confirmed);
    assert_eq!(
        confirmed_projection, confirmed,
        "merge(base, base, confirmed) must equal confirmed"
    );

    // Local favourite change plus remote block insertion at the beginning.
    let mut local = base.clone();
    local.page_mut("p-home").unwrap().favorite = false;
    let mut remote_page = base.page("p-home").unwrap().clone();
    remote_page.blocks.insert(
        0,
        Block::new("first", BlockKind::Paragraph, "inserted at start"),
    );
    let mut remote_blocks = base.clone();
    *remote_blocks.page_mut("p-home").unwrap() = remote_page;
    remote_blocks.bump_version();
    let merged = reconcile_workspace_confirmation(&base, &local, &remote_blocks);
    let merged_page = merged.page("p-home").unwrap();
    assert_eq!(
        merged_page.blocks.first().map(|block| block.id.as_str()),
        Some("first"),
        "remote block insertion must keep its leading position"
    );
    assert!(!merged_page.favorite, "independent local change must merge");
    assert!(merged_page.blocks.iter().any(|block| block.id == "h2"));

    // Incompatible base reorders report a structural order conflict and keep local order.
    let mut base3 = Workspace::new("order conflict");
    for id in ["a", "b", "c"] {
        base3
            .add_page(ion_of_notes::model::Page::new(id, id, ""))
            .unwrap();
    }
    base3.bump_version();
    let mut local3 = base3.clone();
    local3.replace_pages(vec![
        local3.page("b").unwrap().clone(),
        local3.page("a").unwrap().clone(),
        local3.page("c").unwrap().clone(),
    ]);
    let mut confirmed3 = base3.clone();
    confirmed3.replace_pages(vec![
        confirmed3.page("a").unwrap().clone(),
        confirmed3.page("c").unwrap().clone(),
        confirmed3.page("b").unwrap().clone(),
    ]);
    confirmed3.bump_version();
    match reconcile_workspace_confirmation_result(&base3, &local3, &confirmed3) {
        ReconciliationResult::Conflict { draft, conflicts } => {
            assert!(
                conflicts.iter().any(|conflict| conflict.field == "order"),
                "incompatible reorder must report structural order conflict: {conflicts:?}"
            );
            assert_eq!(
                draft
                    .pages
                    .iter()
                    .map(|page| page.id.clone())
                    .collect::<Vec<_>>(),
                vec!["b".to_string(), "a".to_string(), "c".to_string()],
                "conflicted order keeps the local draft"
            );
        }
        ReconciliationResult::Merged(_) => panic!("incompatible order must conflict"),
    }
}

#[test]
fn shared_workspace_mutation_plan_reports_entity_changes_once() {
    use ion_of_notes::model::{Page, WorkspaceMutationPlan};

    let mut before = Workspace::seed("mutation plan");
    before.bump_version();
    let mut after = before.clone();
    after.page_mut("p-home").unwrap().title = "changed".into();
    after.add_page(Page::new("added", "Added", "")).unwrap();
    after.remove_page("p-notes").unwrap();
    after.pages.swap(0, 1);
    after.name = "metadata changed".into();
    let plan = WorkspaceMutationPlan::between(&before, &after);
    assert!(plan.changed_pages.contains(&"p-home".to_string()));
    assert!(plan.changed_pages.contains(&"added".to_string()));
    assert_eq!(plan.removed_pages, vec!["p-notes".to_string()]);
    assert!(plan.order_changed || plan.is_structural());
    assert!(plan.metadata_changed);
    assert!(plan.is_structural());
    assert!(WorkspaceMutationPlan::between(&before, &before).is_empty());
}

#[test]
fn heterogeneous_intermediate_operation_matrix_preserves_final_state() {
    use ion_of_notes::client::Client;
    use ion_of_notes::store::SnapshotStore;
    use ion_of_notes::store::sqlite::SqliteStore;
    use yrs::updates::decoder::Decode;
    use yrs::{Doc, ReadTxn, StateVector, Text, Transact, Update};

    for chain in [
        "reorder_then_restart",
        "crdt_then_stale_patch",
        "trash_restore_then_child_trash",
        "replace_then_stale_patch",
    ] {
        let directory = common::temp_dir(&format!("heterogeneous-{chain}"));
        let db = directory.join("shared.sqlite");
        let mut initial = Workspace::seed(&format!("heterogeneous {chain}"));
        let mut child = Page::new("child", "Child", "");
        child.parent = Some("p-home".into());
        initial.add_page(child).unwrap();
        initial.normalize_subpage_lists();
        initial.ensure_data_sources();
        initial.ensure_views();
        initial.sync_revision_digest();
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
        let stale = server.workspace.page("p-home").unwrap().clone();
        match chain {
            "reorder_then_restart" => {
                let ids: Vec<String> = server
                    .workspace
                    .pages
                    .iter()
                    .rev()
                    .map(|page| page.id.clone())
                    .collect();
                let response = server.handle(&v2(
                    Method::Post,
                    "/api/v2/pages/reorder",
                    Some(serde_json::json!({ "ids": ids }).to_string()),
                ));
                assert_eq!(response.status, 200, "{}", response.body);
            }
            "crdt_then_stale_patch" => {
                let block_id = stale.blocks[0].id.clone();
                let (initial_update, _) = server.crdt_sync("p-home", None).unwrap();
                let doc = Doc::new();
                let text_ref = doc.get_or_insert_text(format!("block:{block_id}"));
                doc.transact_mut()
                    .apply_update(Update::decode_v1(&initial_update).unwrap())
                    .unwrap();
                let update = {
                    let mut txn = doc.transact_mut();
                    text_ref.insert(&mut txn, 0, "CHAIN ");
                    txn.encode_diff_v1(&StateVector::default())
                };
                server
                    .apply_crdt_update("p-home", &update, "m-owner")
                    .unwrap();
                let mut stale_edit = stale.clone();
                stale_edit.favorite = !stale_edit.favorite;
                assert_eq!(
                    server
                        .handle(&v2(
                            Method::Patch,
                            "/api/v2/pages/p-home",
                            Some(serde_json::to_string(&stale_edit).unwrap()),
                        ))
                        .status,
                    400
                );
            }
            "trash_restore_then_child_trash" => {
                for path in [
                    "/api/v2/pages/child/trash",
                    "/api/v2/pages/p-home/restore",
                    "/api/v2/pages/child/trash",
                ] {
                    let response = server.handle(&v2(Method::Post, path, None));
                    assert_eq!(response.status, 200, "{path}: {}", response.body);
                }
                let response =
                    server.handle(&v2(Method::Post, "/api/v2/pages/child/restore", None));
                assert_eq!(response.status, 200, "{}", response.body);
                let response = server.handle(&v2(Method::Post, "/api/v2/pages/p-home/trash", None));
                assert_eq!(response.status, 200, "{}", response.body);
                let response =
                    server.handle(&v2(Method::Post, "/api/v2/pages/p-home/restore", None));
                assert_eq!(response.status, 200, "{}", response.body);
                let response = server.handle(&v2(Method::Post, "/api/v2/pages/child/trash", None));
                assert_eq!(response.status, 200, "{}", response.body);
            }
            "replace_then_stale_patch" => {
                let mut peer = server.workspace.clone();
                peer.page_mut("p-home").unwrap().title = "chain peer".into();
                let response = server.handle(&v2(
                    Method::Put,
                    "/api/v2/workspace",
                    Some(serde_json::to_string(&peer).unwrap()),
                ));
                assert_eq!(response.status, 200, "{}", response.body);
                let mut stale_edit = stale.clone();
                stale_edit.favorite = !stale_edit.favorite;
                assert_eq!(
                    server
                        .handle(&v2(
                            Method::Patch,
                            "/api/v2/pages/p-home",
                            Some(serde_json::to_string(&stale_edit).unwrap()),
                        ))
                        .status,
                    400
                );
            }
            _ => unreachable!(),
        }
        drop(server);
        let reopened = open();
        let persisted = &reopened.workspace;
        assert_eq!(
            persisted.compute_revision_digest(),
            persisted.revision_digest,
            "{chain}"
        );
        match chain {
            "reorder_then_restart" => {
                assert_eq!(
                    persisted.pages.first().map(|page| page.id.as_str()),
                    Some("child"),
                    "{chain}"
                );
            }
            "crdt_then_stale_patch" => {
                assert!(
                    persisted
                        .page("p-home")
                        .unwrap()
                        .blocks
                        .iter()
                        .any(|block| block.text.starts_with("CHAIN "))
                );
                assert_eq!(persisted.page("p-home").unwrap().favorite, stale.favorite);
            }
            "trash_restore_then_child_trash" => {
                assert!(persisted.page("child").unwrap().trashed);
                assert!(
                    persisted
                        .page("p-home")
                        .unwrap()
                        .blocks
                        .iter()
                        .all(
                            |block| !(block.kind == ion_of_notes::model::BlockKind::ChildPage
                                && block.text == "child")
                        )
                );
            }
            "replace_then_stale_patch" => {
                assert_eq!(persisted.page("p-home").unwrap().title, "chain peer");
                assert_eq!(persisted.page("p-home").unwrap().favorite, stale.favorite);
            }
            _ => unreachable!(),
        }
        let _ = std::fs::remove_dir_all(directory);
    }
    // Client-side chains are covered by dedicated regressions:
    // lifecycle descendant slot supersession (spec 0800), conflict autosave
    // suspension (spec 0799), and comment registry capacity/recovery (0801-0803).
    let _ = Client::new(WorkspaceServer::new(Workspace::seed("matrix control")));
}

#[test]
fn deterministic_property_invariants_hold_for_generated_workspaces() {
    use ion_of_notes::model::{
        Block, BlockKind, Page, ReconciliationResult, reconcile_workspace_confirmation,
        reconcile_workspace_confirmation_result,
    };
    use ion_of_notes::store::SnapshotStore;
    use ion_of_notes::store::sqlite::SqliteStore;

    fn next(seed: &mut u64) -> u64 {
        *seed ^= *seed << 13;
        *seed ^= *seed >> 7;
        *seed ^= *seed << 17;
        *seed
    }
    fn list(seed: &mut u64, len: usize) -> Vec<String> {
        let mut ids: Vec<String> = (0..len).map(|index| format!("p{index}")).collect();
        for index in (1..ids.len()).rev() {
            let swap = (next(seed) as usize) % (index + 1);
            ids.swap(index, swap);
        }
        ids
    }

    // Reconciliation identity and deterministic merged outputs.
    let mut seed = 0x51f15e_u64;
    for _ in 0..40 {
        let mut base = Workspace::new("property base");
        let count = 2 + (next(&mut seed) as usize % 4);
        for index in 0..count {
            let id = format!("p{index}");
            let mut page = Page::new(&id, format!("Page {index}"), "");
            page.blocks = vec![Block::new(
                format!("{id}-b0"),
                BlockKind::Paragraph,
                format!("body {index}"),
            )];
            base.add_page(page).unwrap();
        }
        base.bump_version();

        let mut confirmed = base.clone();
        let ids = list(&mut seed, count);
        confirmed.replace_pages(
            ids.iter()
                .map(|id| confirmed.page(id).unwrap().clone())
                .collect(),
        );
        let target = format!("p{}", next(&mut seed) as usize % count);
        if config_allow_mutation(&mut seed) {
            confirmed.page_mut(&target).unwrap().title =
                format!("Confirmed {}", next(&mut seed) % 100);
        }
        confirmed.bump_version();
        assert_eq!(
            reconcile_workspace_confirmation(&base, &base, &confirmed),
            confirmed,
            "reconcile(base, base, confirmed) must preserve confirmed state"
        );

        let mut local = base.clone();
        if config_allow_mutation(&mut seed) {
            let local_target = format!("p{}", next(&mut seed) as usize % count);
            local.page_mut(&local_target).unwrap().favorite =
                !local.page_mut(&local_target).unwrap().favorite;
        }
        assert_eq!(
            reconcile_workspace_confirmation(&base, &local, &base),
            local,
            "reconcile(base, local, base) must preserve local draft"
        );
        match reconcile_workspace_confirmation_result(&base, &local, &confirmed) {
            ReconciliationResult::Merged(merged) => {
                for id in ids.iter() {
                    assert!(merged.page(id).is_some(), "merged page set lost {id}");
                }
                let merged_ids: Vec<String> = merged.pages.iter().map(|p| p.id.clone()).collect();
                assert_eq!(
                    merged_ids
                        .iter()
                        .cloned()
                        .collect::<std::collections::BTreeSet<_>>(),
                    ids.iter()
                        .cloned()
                        .collect::<std::collections::BTreeSet<_>>(),
                    "merge must preserve the page set"
                );
            }
            ReconciliationResult::Conflict { draft, conflicts } => {
                assert!(!conflicts.is_empty());
                assert_eq!(
                    draft
                        .pages
                        .iter()
                        .map(|page| page.id.clone())
                        .collect::<std::collections::BTreeSet<_>>(),
                    ids.iter()
                        .cloned()
                        .collect::<std::collections::BTreeSet<_>>()
                );
            }
        }
    }

    // Persistence property: random API mutations leave in-memory and reopened
    // SQLite state identical with coherent digest and preserved order/content.
    let directory = common::temp_dir("property-persistence");
    let db = directory.join("shared.sqlite");
    let mut initial = Workspace::seed("property persistence");
    let mut child = Page::new("child", "Child", "");
    child.parent = Some("p-home".into());
    initial.add_page(child).unwrap();
    initial.normalize_subpage_lists();
    initial.ensure_data_sources();
    initial.ensure_views();
    initial.sync_revision_digest();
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
    for step in 0..24 {
        let action = next(&mut seed) % 4;
        let response = match action {
            0 => {
                let ids: Vec<String> = server
                    .workspace
                    .pages
                    .iter()
                    .map(|page| page.id.clone())
                    .collect();
                let mut perm = ids.clone();
                let swap = (next(&mut seed) as usize) % perm.len().max(1);
                if !perm.is_empty() {
                    perm.swap(0, swap);
                }
                server.handle(&v2(
                    Method::Post,
                    "/api/v2/pages/reorder",
                    Some(serde_json::json!({ "ids": perm }).to_string()),
                ))
            }
            1 => {
                let index = (next(&mut seed) as usize) % server.workspace.pages.len();
                let mut page = server.workspace.pages[index].clone();
                page.title = format!("Property title {step}");
                server.handle(&v2(
                    Method::Patch,
                    &format!("/api/v2/pages/{}", page.id),
                    Some(serde_json::to_string(&page).unwrap()),
                ))
            }
            2 => {
                let ids: Vec<String> = server
                    .workspace
                    .pages
                    .iter()
                    .map(|page| page.id.clone())
                    .collect();
                let id = ids[(next(&mut seed) as usize) % ids.len()].clone();
                let path = if server.workspace.page(&id).unwrap().trashed {
                    format!("/api/v2/pages/{id}/restore")
                } else {
                    format!("/api/v2/pages/{id}/trash")
                };
                server.handle(&v2(Method::Post, &path, None))
            }
            _ => server.handle(&v2(
                Method::Post,
                "/api/v2/pages",
                Some(
                    serde_json::json!({"title": format!("Generated {step}"), "icon": ""})
                        .to_string(),
                ),
            )),
        };
        assert!(
            (200..300).contains(&response.status),
            "property step {step} action {action}: {}",
            response.body
        );
        assert_eq!(
            server.workspace.compute_revision_digest(),
            server.workspace.revision_digest,
            "step {step} digest"
        );
        let reopened = open();
        assert_eq!(
            reopened.workspace, server.workspace,
            "persistence property mismatch at step {step} action {action}"
        );
        server = reopened;
    }
    let _ = std::fs::remove_dir_all(directory);
}

fn config_allow_mutation(seed: &mut u64) -> bool {
    *seed ^= *seed << 13;
    *seed ^= *seed >> 7;
    *seed ^= *seed << 17;
    *seed & 1 == 0
}

#[test]
fn shared_conflict_policy_governs_autosave_and_resolution_choices() {
    use ion_of_notes::model::{
        ConfirmationController, ConflictPolicy, ConflictResolution, WorkspaceConflict,
    };

    let conflicts = vec![WorkspaceConflict {
        resource: "page.p-home".into(),
        field: "title".into(),
    }];
    assert!(!ConflictPolicy::autosave_allowed(&conflicts));
    assert!(ConflictPolicy::requires_explicit_choice(&conflicts));
    assert!(ConflictPolicy::autosave_allowed(&[]));
    assert!(ConflictPolicy::resolution_preserves_local_draft(
        ConflictResolution::KeepLocal
    ));
    assert!(ConflictPolicy::resolution_preserves_local_draft(
        ConflictResolution::SaveAsCopy
    ));
    assert!(!ConflictPolicy::resolution_preserves_local_draft(
        ConflictResolution::KeepRemote
    ));
    assert!(ConflictPolicy::resolution_overwrites_remote_in_place(
        ConflictResolution::KeepLocal
    ));
    assert!(!ConflictPolicy::resolution_overwrites_remote_in_place(
        ConflictResolution::KeepRemote
    ));

    let mut base = Workspace::seed("policy");
    base.bump_version();
    let mut local = base.clone();
    local.page_mut("p-home").unwrap().title = "local draft".into();
    let mut remote = base.clone();
    remote.page_mut("p-home").unwrap().title = "remote".into();
    remote.bump_version();
    let mut controller = ConfirmationController::new();
    let outcome = controller.confirm(&base, &local, &remote);
    assert!(!ConflictPolicy::autosave_allowed(&outcome.conflicts));
    assert!(ConflictPolicy::requires_explicit_choice(
        controller.conflicts()
    ));
}

#[test]
fn conflict_resolution_applies_only_conflicted_fields_blocks_and_entities() {
    use ion_of_notes::model::{
        ConfirmationController, ConflictResolution, apply_workspace_conflict_resolution,
    };
    let mut base = Workspace::seed("resolution fields");
    base.page_mut("p-home").unwrap().title = "Base title".into();
    base.page_mut("p-home").unwrap().blocks[0].text = "Base block".into();
    base.page_mut("p-home").unwrap().blocks[1].text = "Independent base".into();
    base.bump_version();
    let mut local = base.clone();
    local.page_mut("p-home").unwrap().title = "Local title".into();
    local.page_mut("p-home").unwrap().blocks[0].text = "Local block".into();
    local.page_mut("p-home").unwrap().blocks[1].text = "Independent local".into();
    let mut remote = base.clone();
    remote.page_mut("p-home").unwrap().title = "Remote title".into();
    remote.page_mut("p-home").unwrap().blocks[0].text = "Remote block".into();
    remote.bump_version();
    let mut controller = ConfirmationController::new();
    let outcome = controller.confirm(&base, &local, &remote);
    assert!(
        outcome
            .conflicts
            .iter()
            .any(|item| item.resource == "page.p-home" && item.field == "title")
    );
    assert!(
        outcome
            .conflicts
            .iter()
            .any(|item| item.resource == "page.p-home" && item.field == "block.h1")
            || outcome
                .conflicts
                .iter()
                .any(|item| item.resource == "page.p-home" && item.field.starts_with("block."))
    );
    let context = controller.conflict_context().expect("context").clone();

    let mut keep_remote = outcome.workspace.clone();
    assert!(apply_workspace_conflict_resolution(
        &mut keep_remote,
        &context.local,
        &context.remote,
        &outcome.conflicts,
        ConflictResolution::KeepRemote,
    ));
    let page = keep_remote.page("p-home").unwrap();
    assert_eq!(page.title, "Remote title");
    assert_eq!(page.blocks[0].text, "Remote block");
    assert_eq!(
        page.blocks[1].text, "Independent local",
        "independent local block edits survive remote field/block resolution"
    );

    let mut keep_local = outcome.workspace.clone();
    assert!(apply_workspace_conflict_resolution(
        &mut keep_local,
        &context.local,
        &context.remote,
        &outcome.conflicts,
        ConflictResolution::KeepLocal,
    ));
    let page = keep_local.page("p-home").unwrap();
    assert_eq!(page.title, "Local title");
    assert_eq!(page.blocks[0].text, "Local block");
    assert_eq!(page.blocks[1].text, "Independent local");
}

#[test]
fn conflict_resolution_preserves_local_content_when_keeping_remote_order_or_deletion() {
    use ion_of_notes::model::{
        ConfirmationController, ConflictResolution, apply_workspace_conflict_resolution,
    };
    // Order conflict: apply remote order without replacing page content.
    let mut base = Workspace::seed("resolution order");
    base.bump_version();
    let mut local = base.clone();
    let mut local_order: Vec<String> = local.pages.iter().map(|page| page.id.clone()).collect();
    local_order.reverse();
    local.replace_pages(
        local_order
            .iter()
            .map(|id| local.page(id).unwrap().clone())
            .collect(),
    );
    local.page_mut("p-home").unwrap().title = "Independent local title".into();
    let mut remote = base.clone();
    let mut remote_order: Vec<String> = remote.pages.iter().map(|page| page.id.clone()).collect();
    remote_order.rotate_left(2);
    remote.replace_pages(
        remote_order
            .iter()
            .map(|id| remote.page(id).unwrap().clone())
            .collect(),
    );
    remote.bump_version();
    let mut controller = ConfirmationController::new();
    let outcome = controller.confirm(&base, &local, &remote);
    assert!(
        outcome
            .conflicts
            .iter()
            .any(|item| item.resource == "workspace.pages" && item.field == "order")
    );
    let context = controller.conflict_context().unwrap().clone();
    let mut draft = outcome.workspace.clone();
    assert!(apply_workspace_conflict_resolution(
        &mut draft,
        &context.local,
        &context.remote,
        &outcome.conflicts,
        ConflictResolution::KeepRemote,
    ));
    let draft_order: Vec<String> = draft.pages.iter().map(|page| page.id.clone()).collect();
    assert_eq!(draft_order, remote_order);
    assert_eq!(
        draft.page("p-home").unwrap().title,
        "Independent local title",
        "remote order resolution preserves independent local content"
    );

    // Remote deletion: keep remote removes page; keep local retains local page.
    let mut base = Workspace::seed("resolution deletion");
    base.bump_version();
    let mut local = base.clone();
    local.page_mut("p-home").unwrap().title = "Local edited".into();
    local.page_mut("p-start").unwrap().favorite = true;
    let mut remote = base.clone();
    remote.remove_page("p-home").unwrap();
    remote.bump_version();
    let mut controller = ConfirmationController::new();
    let outcome = controller.confirm(&base, &local, &remote);
    let context = controller.conflict_context().unwrap().clone();
    assert!(
        outcome
            .conflicts
            .iter()
            .any(|item| item.resource == "page.p-home" && item.field == "deleted")
    );
    let mut keep_remote = outcome.workspace.clone();
    assert!(apply_workspace_conflict_resolution(
        &mut keep_remote,
        &context.local,
        &context.remote,
        &outcome.conflicts,
        ConflictResolution::KeepRemote,
    ));
    assert!(keep_remote.page("p-home").is_none());
    let mut keep_local = outcome.workspace.clone();
    assert!(apply_workspace_conflict_resolution(
        &mut keep_local,
        &context.local,
        &context.remote,
        &outcome.conflicts,
        ConflictResolution::KeepLocal,
    ));
    assert_eq!(keep_local.page("p-home").unwrap().title, "Local edited");
    assert!(keep_local.page("p-start").unwrap().favorite);
}

#[test]
fn successive_remote_deletion_normalizes_prior_page_field_conflicts() {
    use ion_of_notes::model::{
        ConfirmationController, ConflictResolution, apply_workspace_conflict_resolution,
    };
    let mut base = Workspace::seed("successive conflict");
    base.bump_version();
    let mut local = base.clone();
    local.page_mut("p-home").unwrap().title = "Local title".into();
    let mut remote_title = base.clone();
    remote_title.page_mut("p-home").unwrap().title = "Remote title".into();
    remote_title.bump_version();
    let mut controller = ConfirmationController::new();
    let first = controller.confirm(&base, &local, &remote_title);
    assert!(
        first
            .conflicts
            .iter()
            .any(|item| item.resource == "page.p-home" && item.field == "title")
    );

    let mut remote_deleted = base.clone();
    remote_deleted.remove_page("p-home").unwrap();
    remote_deleted.bump_version();
    let second = controller.confirm(&remote_title, &first.workspace, &remote_deleted);
    assert!(
        second
            .conflicts
            .iter()
            .any(|item| item.resource == "page.p-home" && item.field == "deleted"),
        "remote deletion conflict must be present"
    );
    assert!(
        !second
            .conflicts
            .iter()
            .any(|item| item.resource == "page.p-home" && item.field == "title"),
        "superseded title conflict must be normalized away: {:?}",
        second.conflicts
    );
    let context = controller.conflict_context().expect("context").clone();
    let mut draft = second.workspace.clone();
    assert!(
        apply_workspace_conflict_resolution(
            &mut draft,
            &context.local,
            &context.remote,
            &second.conflicts,
            ConflictResolution::KeepRemote,
        ),
        "normalized deletion conflict must be resolvable"
    );
    assert!(draft.page("p-home").is_none());
}
