//! Remote HTTP/WebSocket transport tests (spec-044).

mod common;

use common::start_loopback as start_router;
use ion_of_notes::app::DesktopApi;
use ion_of_notes::auth::{Account, AuthStore, MemoryAuthStore, hash_password};
use ion_of_notes::client::{Client, ClientError};
use ion_of_notes::collab::{Access, ChangeOp, CollabState, MemberDraft, Role, Share};
use ion_of_notes::model::{
    BlockChildrenRequest, BlockInput, CommentInput, CommentReactionToggle, CommentStateInput,
    PageDraft, ParentDto, RichText, Workspace, now_iso,
};
use ion_of_notes::remote::{
    PendingAwareness, RemoteApi, RemoteRest, RemoteSession, clear_session_at, load_session_at,
    login, login_endpoints, parse_server_endpoints, save_session_at, validate_remote_url,
};
use ion_of_notes::server::WorkspaceServer;
use ion_of_notes::server::realtime::{Awareness, ServerMessage};
use ion_of_notes::server::web::router;
use ion_of_notes::store::{NoCollabStore, NoStore, SnapshotStore, SqliteStore};
use std::time::Duration;
use tokio::task::JoinHandle;

async fn start() -> (String, JoinHandle<()>) {
    start_server(WorkspaceServer::new(Workspace::seed("remote-tests"))).await
}

async fn start_server(server: WorkspaceServer) -> (String, JoinHandle<()>) {
    start_router(router(server)).await
}

fn remote_client(base: &str) -> Client<DesktopApi> {
    let remote = RemoteApi::connect(base, "owner-token").expect("remote connect");
    Client::with_token(DesktopApi::Remote(remote), "owner-token")
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn typed_media_client_reads_the_same_binary_data_locally_and_over_http() {
    const VIDEO: &[u8] = b"\x00\x00\x00\x18ftypisom\x00\x00\x02\x00isomiso2";
    let directory = common::temp_dir("typed-media-client");
    let mut server = WorkspaceServer::new(Workspace::seed("typed client media"));
    server.use_uploads_dir(directory.clone());
    let mut local = Client::new(DesktopApi::Local(Box::new(server)));
    let upload = local.upload_video_v2(VIDEO, Some("p-home")).unwrap();
    assert_eq!(local.download_video(&upload.id).unwrap(), VIDEO);
    assert!(matches!(
        local.download_video("missing"),
        Err(ClientError::NotFound(_))
    ));
    assert!(matches!(
        local.download_video("../video"),
        Err(ClientError::NotFound(_))
    ));

    let invalid_local = Client::with_token(local.into_inner(), "invalid-token");
    assert!(matches!(
        invalid_local.download_video(&upload.id),
        Err(ClientError::Http(401, _))
    ));
    let DesktopApi::Local(server) = invalid_local.into_inner() else {
        unreachable!()
    };
    let (url, server) = start_server(*server).await;
    let http = tokio::task::spawn_blocking(move || {
        let desktop = remote_client(&url);
        assert_eq!(desktop.download_video(&upload.id).unwrap(), VIDEO);
        let rest = RemoteRest::connect(&url, "owner-token");
        let worker = Client::with_token(rest.clone(), "owner-token");
        assert_eq!(worker.download_video(&upload.id).unwrap(), VIDEO);
        assert!(matches!(
            worker.download_video("missing"),
            Err(ClientError::NotFound(_))
        ));
        let invalid = Client::with_token(rest, "invalid-token");
        assert!(matches!(
            invalid.download_video(&upload.id),
            Err(ClientError::Http(401, _))
        ));
    })
    .await;
    server.abort();
    http.unwrap();
    std::fs::remove_dir_all(directory).unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn remote_multi_megabyte_video_upload_roundtrips_over_http() {
    const SIZE: usize = 3 * 1024 * 1024;
    let directory = common::temp_dir("remote-large-video");
    let mut server = WorkspaceServer::new(Workspace::seed("large video test"));
    server.use_uploads_dir(directory.clone());
    let (base, handle) = start_server(server).await;
    let uploaded = tokio::task::spawn_blocking(move || {
        let mut client = remote_client(&base);
        let mut video = vec![0u8; SIZE];
        let header = b"\x00\x00\x00\x18ftypisom\x00\x00";
        video[..header.len()].copy_from_slice(header);
        let upload = client
            .upload_video_v2(&video, Some("p-home"))
            .expect("large remote video upload");
        assert_eq!(upload.size, SIZE);
        assert_eq!(client.download_video(&upload.id).expect("download"), video);
        upload.id
    })
    .await
    .unwrap();
    assert!(uploaded.starts_with("media-video-"));
    handle.abort();
    let _ = std::fs::remove_dir_all(directory);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn typed_media_client_rejects_an_unexpected_success_payload() {
    let app = axum::Router::new().route(
        "/api/v2/media/blob/{id}",
        axum::routing::get(|| async { "a non-video response" }),
    );
    let (url, server) = start_router(app).await;
    let download = tokio::task::spawn_blocking(move || {
        Client::new(RemoteRest::connect(&url, "test-token")).download_video("test-video")
    })
    .await;
    server.abort();
    assert!(matches!(download.unwrap(), Err(ClientError::Decode(_))));
}

#[test]
fn remote_session_roundtrip_and_clear() {
    let path = common::temp_path("remote-session", "json");
    common::remove(&path);
    let session = RemoteSession {
        base_url: "http://127.0.0.1:8787".to_string(),
        email: "owner@workspace.local".to_string(),
        token: "sess_test".to_string(),
        failover_urls: Vec::new(),
        last_good_url: None,
    };
    save_session_at(&path, &session).expect("save session");
    assert_eq!(
        load_session_at(&path, "http://127.0.0.1:8787"),
        Some(session.clone())
    );
    assert_eq!(load_session_at(&path, "http://other.example"), None);

    clear_session_at(&path).expect("clear session");
    assert_eq!(load_session_at(&path, "http://127.0.0.1:8787"), None);
    common::remove(&path);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn login_creates_a_session_and_logout_revokes_it() {
    let workspace = Workspace::seed("remote-tests");
    let collab = CollabState::new();
    let owner = collab
        .members
        .iter()
        .find(|member| member.role == Role::Owner)
        .expect("owner");
    let auth = MemoryAuthStore::default();
    auth.upsert_account(&Account {
        id: "account-owner".to_string(),
        member_id: owner.id.clone(),
        email: owner.email.clone(),
        password_hash: hash_password("secret").expect("hash"),
        created_at: now_iso(),
    })
    .expect("account");
    let server =
        WorkspaceServer::with_stores_and_auth(workspace, collab, NoStore, NoCollabStore, auth);
    let (base, handle) = start_server(server).await;

    let session = login(&base, "owner@workspace.local", "secret").expect("login");
    assert!(session.token.starts_with("sess_"));
    assert!(login(&base, "owner@workspace.local", "wrong").is_err());
    let (_, workspace) = ion_of_notes::app::build_remote_desktop(&base, &session.token)
        .expect("new session can open the remote desktop workspace");
    assert_eq!(workspace.name, "remote-tests");
    let remote = RemoteRest::connect(&base, &session.token);
    let mut client = Client::with_token(remote.clone(), &session.token);
    client
        .workspace_v2()
        .expect("active session can read workspace");

    remote.log_out().expect("log out");
    assert!(ion_of_notes::app::build_remote_desktop(&base, &session.token).is_err());
    assert!(
        client.workspace_v2().is_err(),
        "revoked session still has access to the workspace"
    );

    handle.abort();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn remote_client_rest_and_crdt_roundtrip() {
    let (base, handle) = start().await;
    let mut client = remote_client(&base);

    let workspace = client.workspace().expect("workspace");
    assert_eq!(workspace.name, "remote-tests");

    let page = client
        .create_page_v2(&PageDraft {
            title: "Remote".to_string(),
            icon: "R".to_string(),
            parent: None,
        })
        .expect("create page");
    assert_eq!(client.get_page_v2(&page.id).unwrap().title, "Remote");

    let (update, state_vector) = client.crdt_sync(&page.id, None).expect("crdt sync");
    assert!(!update.is_empty());
    assert!(!state_vector.is_empty());
    let merged = client
        .apply_crdt_update(&page.id, &update, "m-owner")
        .expect("crdt update");
    assert!(!merged.is_empty());

    handle.abort();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn remote_client_receives_changes_and_awareness() {
    let (base, handle) = start().await;
    let mut client = remote_client(&base);
    let mut realtime = client.subscribe_realtime().expect("realtime");

    let ready = tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            if let Ok(ServerMessage::Ready { .. }) = realtime.recv().await {
                break;
            }
        }
    })
    .await;
    assert!(ready.is_ok(), "websocket did not become ready");

    let page = client
        .create_page_v2(&PageDraft {
            title: "Live remote".to_string(),
            icon: "L".to_string(),
            parent: None,
        })
        .expect("create page");

    let change = tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            if let Ok(ServerMessage::Change { change }) = realtime.recv().await
                && change.page_id == page.id
            {
                break change;
            }
        }
    })
    .await
    .expect("change timeout");
    assert_eq!(change.op, ChangeOp::Create);

    client
        .publish_awareness(&Awareness {
            session_id: "remote-test".to_string(),
            member_id: "m-owner".to_string(),
            name: "Remote Tester".to_string(),
            color: "#4C8BF5".to_string(),
            page_id: page.id.clone(),
            block_id: page.blocks[0].id.clone(),
            index: 0,
            selection_end: None,
        })
        .expect("awareness");

    let awareness = tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            if let Ok(ServerMessage::Awareness { members }) = realtime.recv().await
                && members.iter().any(|member| {
                    member.member_id == "m-owner"
                        && member.name == "Workspace Owner"
                        && member.index == 0
                })
            {
                break members;
            }
        }
    })
    .await
    .expect("awareness timeout");
    assert!(
        awareness
            .iter()
            .any(|member| member.page_id == page.id && member.block_id == page.blocks[0].id)
    );

    handle.abort();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn remote_rest_client_roundtrips_without_the_websocket() {
    let (base, handle) = start().await;
    let rest = RemoteRest::connect(&base, "owner-token");
    let mut client = Client::with_token(rest, "owner-token");
    let workspace = client.workspace().expect("workspace");
    let page_id = workspace.pages[0].id.clone();
    let page = client.get_page(&page_id).expect("page");
    assert_eq!(page.id, page_id);
    let results = client.search("Home").expect("search");
    assert!(!results.is_empty());
    handle.abort();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn remote_crud_operations_roundtrip() {
    let (base, handle) = start().await;
    let mut client = remote_client(&base);

    let page = client
        .create_page_v2(&PageDraft {
            title: "Async CRUD".to_string(),
            icon: "A".to_string(),
            parent: None,
        })
        .expect("create");
    let member = client
        .invite_member(&MemberDraft {
            name: "Remote Member".to_string(),
            email: "remote-member@workspace.local".to_string(),
            role: Role::Guest,
        })
        .expect("invite");
    assert_eq!(member.email, "remote-member@workspace.local");

    let share = client
        .set_share(&Share {
            page_id: page.id.clone(),
            subject: "remote-member@workspace.local".to_string(),
            access: Access::View,
        })
        .expect("share");
    assert_eq!(share.access, Access::View);

    let removed = client.delete_page(&page.id).expect("delete");
    assert!(removed.contains(&page.id));
    handle.abort();
}

#[test]
fn pending_awareness_keeps_only_the_latest_cursor() {
    let pending = PendingAwareness::new();
    let first = Awareness {
        session_id: "s".to_string(),
        member_id: "m-owner".to_string(),
        name: "You".to_string(),
        color: "#4C8BF5".to_string(),
        page_id: "p-home".to_string(),
        block_id: "h1".to_string(),
        index: 1,
        selection_end: None,
    };
    let mut second = first.clone();
    second.index = 7;

    pending.record(first.clone());
    pending.record(second.clone());
    assert_eq!(pending.snapshot(), Some(second.clone()));

    // A late clear for the older cursor must not delete the newer one.
    pending.clear_if(&first);
    assert_eq!(pending.snapshot(), Some(second.clone()));
    pending.clear_if(&second);
    assert_eq!(pending.snapshot(), None);
}

#[cfg(windows)]
#[test]
fn saved_session_is_private_on_windows() {
    let path = common::temp_path("remote-session-acl", "json");
    save_session_at(
        &path,
        &RemoteSession {
            base_url: "http://127.0.0.1:8787".to_string(),
            email: "owner@workspace.local".to_string(),
            token: "secret-token".to_string(),
            failover_urls: Vec::new(),
            last_good_url: None,
        },
    )
    .expect("save");
    common::assert_owner_private_acl(&path);
    common::remove(&path);
}

#[cfg(unix)]
#[test]
fn saved_session_is_private_on_unix() {
    use std::os::unix::fs::PermissionsExt;

    let path = common::temp_path("remote-session-permissions", "json");
    save_session_at(
        &path,
        &RemoteSession {
            base_url: "http://127.0.0.1:8787".to_string(),
            email: "owner@workspace.local".to_string(),
            token: "secret-token".to_string(),
            failover_urls: Vec::new(),
            last_good_url: None,
        },
    )
    .expect("save");
    let mode = std::fs::metadata(&path)
        .expect("metadata")
        .permissions()
        .mode()
        & 0o777;
    assert_eq!(mode, 0o600);
    common::remove(&path);
}

#[test]
fn remote_urls_require_tls_outside_loopback() {
    assert!(validate_remote_url("https://notes.example.com").is_ok());
    assert!(validate_remote_url("wss://notes.example.com").is_ok());
    assert!(validate_remote_url("http://127.0.0.1:8787").is_ok());
    assert!(validate_remote_url("http://localhost:8787").is_ok());
    assert!(validate_remote_url("ws://[::1]:8787").is_ok());
    assert!(validate_remote_url("http://notes.example.com").is_err());
    assert!(validate_remote_url("ws://192.168.1.4:8787").is_err());
    assert!(validate_remote_url("ftp://notes.example.com").is_err());
    assert!(validate_remote_url("notes.example.com").is_err());
}

#[test]
fn server_endpoint_lists_preserve_priority_and_validate_each_entry() {
    let parsed = parse_server_endpoints(
        "https://node-a.example, https://node-b.example/\nhttps://node-a.example;http://127.0.0.1:8787",
    )
    .expect("valid endpoint list");
    assert_eq!(
        parsed,
        vec![
            "https://node-a.example",
            "https://node-b.example",
            "http://127.0.0.1:8787"
        ]
    );
    assert!(parse_server_endpoints("   ").is_err());
    assert!(
        parse_server_endpoints("https://node-a.example, http://plain.example").is_err(),
        "plaintext non-loopback endpoints must be rejected"
    );
}

#[test]
fn failover_session_roundtrips_and_tries_last_good_endpoint_first() {
    let path = common::temp_path("remote-session-failover", "json");
    common::remove(&path);
    let session = RemoteSession {
        base_url: "https://node-a.example/".into(),
        email: "owner@workspace.local".into(),
        token: "sess_failover".into(),
        failover_urls: vec![
            "https://node-b.example".into(),
            "https://node-c.example".into(),
        ],
        last_good_url: Some("https://node-b.example".into()),
    };
    assert_eq!(
        session.attempt_order(),
        vec![
            "https://node-b.example",
            "https://node-a.example",
            "https://node-c.example"
        ]
    );
    assert_eq!(
        session.endpoints_text(),
        "https://node-a.example, https://node-b.example, https://node-c.example"
    );
    save_session_at(&path, &session).expect("save failover session");
    assert_eq!(
        load_session_at(&path, "https://node-b.example/"),
        Some(session.clone())
    );
    assert_eq!(
        load_session_at(&path, "https://node-c.example"),
        Some(session.clone())
    );
    assert_eq!(load_session_at(&path, "https://node-d.example"), None);
    common::remove(&path);

    // Older sessions without the new optional fields still load.
    let legacy_path = common::temp_path("remote-session-legacy", "json");
    std::fs::write(
        &legacy_path,
        r#"{"base_url":"https://legacy.example","email":"owner@workspace.local","token":"sess_legacy"}"#,
    )
    .unwrap();
    let legacy = load_session_at(&legacy_path, "https://legacy.example").expect("legacy session");
    assert!(legacy.failover_urls.is_empty());
    assert_eq!(legacy.last_good_url, None);
    assert_eq!(legacy.attempt_order(), vec!["https://legacy.example"]);
    common::remove(&legacy_path);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn login_endpoints_fails_over_from_an_unreachable_node() {
    let workspace = Workspace::seed("failover-login");
    let collab = CollabState::new();
    let owner = collab
        .members
        .iter()
        .find(|member| member.role == Role::Owner)
        .expect("owner");
    let auth = MemoryAuthStore::default();
    auth.upsert_account(&Account {
        id: "account-owner".to_string(),
        member_id: owner.id.clone(),
        email: owner.email.clone(),
        password_hash: hash_password("secret").expect("hash"),
        created_at: now_iso(),
    })
    .expect("account");
    let server =
        WorkspaceServer::with_stores_and_auth(workspace, collab, NoStore, NoCollabStore, auth);
    let (base, handle) = start_server(server).await;
    let dead = "http://127.0.0.1:1".to_string();
    let (session, active) = login_endpoints(
        &[dead.clone(), base.clone()],
        "owner@workspace.local",
        "secret",
    )
    .expect("login uses second endpoint");
    assert!(session.token.starts_with("sess_"));
    assert_eq!(active, base);
    let only_dead = login_endpoints(&[dead], "owner@workspace.local", "secret");
    assert!(only_dead.is_err());
    handle.abort();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn runtime_rest_and_media_transport_fail_over_to_a_live_node() {
    const VIDEO: &[u8] = b"\x00\x00\x00\x18ftypisom\x00\x00\x02\x00isomiso2";
    let workspace_a = Workspace::seed("failover-runtime-a");
    let mut server_b = WorkspaceServer::new(workspace_a.clone());
    let upload_dir = common::temp_dir("failover-media");
    server_b.use_uploads_dir(upload_dir.clone());
    let (base_a, handle_a) = start_server(WorkspaceServer::new(workspace_a.clone())).await;
    let (base_b, handle_b) = start_server(server_b).await;

    let dead = "http://127.0.0.1:1".to_string();
    let rest = RemoteRest::connect_endpoints(&[dead, base_b.clone()], "owner-token");
    let mut client = Client::with_token(rest.clone(), "owner-token");
    assert_eq!(
        client.workspace_v2().expect("workspace via failover").name,
        "failover-runtime-a"
    );
    assert_eq!(rest.base_url(), base_b);

    // Start active on A, then abort A and require the next request to switch.
    let rest = RemoteRest::connect_endpoints(&[base_a.clone(), base_b.clone()], "owner-token");
    let mut client = Client::with_token(rest.clone(), "owner-token");
    client.workspace_v2().expect("workspace on A");
    assert_eq!(rest.base_url(), base_a);
    handle_a.abort();
    tokio::time::sleep(Duration::from_millis(50)).await;
    let workspace = client.workspace_v2().expect("failover after A stopped");
    assert_eq!(workspace.name, "failover-runtime-a");
    assert_eq!(rest.base_url(), base_b);

    // A node answering 503 for the workspace route also fails over.
    let unavailable =
        axum::Router::new().fallback(|| async { axum::http::StatusCode::SERVICE_UNAVAILABLE });
    let (base_unavailable, handle_unavailable) = start_router(unavailable).await;
    let rest =
        RemoteRest::connect_endpoints(&[base_unavailable.clone(), base_b.clone()], "owner-token");
    let mut client = Client::with_token(rest.clone(), "owner-token");
    assert_eq!(
        client.workspace_v2().expect("503 failover").name,
        "failover-runtime-a"
    );
    assert_eq!(rest.base_url(), base_b);

    let expected_b = base_b.clone();
    let media = tokio::task::spawn_blocking(move || {
        let mut uploader =
            Client::with_token(RemoteRest::connect(&base_b, "owner-token"), "owner-token");
        let upload = uploader.upload_video_v2(VIDEO, Some("p-home")).unwrap();
        let rest = RemoteRest::connect_endpoints(&[base_unavailable, base_b], "owner-token");
        let bytes = Client::with_token(rest.clone(), "owner-token")
            .download_video(&upload.id)
            .expect("media failover");
        assert_eq!(bytes, VIDEO);
        rest.base_url()
    })
    .await
    .expect("media task");
    assert_eq!(media, expected_b);
    handle_unavailable.abort();
    handle_b.abort();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn real_client_fails_over_after_primary_node_stops_with_shared_store() {
    let dir = common::temp_dir("failover-shared-stop");
    let db = dir.join("shared.sqlite");
    let workspace = Workspace::seed("failover-shared-stop");
    let collab = CollabState::new();
    let seed = SqliteStore::open(&db).expect("seed store");
    seed.persist_snapshots(&workspace, &collab)
        .expect("seed snapshot");
    let mut first = WorkspaceServer::with_stores(
        workspace.clone(),
        collab.clone(),
        seed.clone(),
        seed.clone(),
    );
    first.use_snapshot_store(seed.clone());
    let (base_first, first_handle) = start_server(first).await;
    let bases = vec![base_first.clone()];
    let first_client = bases.clone();
    let created = tokio::task::spawn_blocking(move || {
        let rest = RemoteRest::connect_endpoints(&first_client, "owner-token");
        let mut client = Client::with_token(rest.clone(), "owner-token");
        let page = client
            .create_page_v2(&PageDraft {
                title: "Persisted before failure".into(),
                icon: String::new(),
                parent: None,
            })
            .expect("create on primary");
        (page.id.clone(), rest.base_url().to_string())
    })
    .await
    .expect("initial client task");
    assert_eq!(created.1, base_first);
    let page_id = created.0;
    let page_id_for_client = page_id.clone();
    first_handle.abort();
    tokio::time::sleep(Duration::from_millis(50)).await;
    let second_store = SqliteStore::open(&db).expect("second store");
    let persisted = second_store
        .load_workspace()
        .expect("load shared store")
        .expect("shared workspace");
    let persisted_collab = second_store
        .load_collab()
        .expect("load shared collab")
        .unwrap_or_default();
    let mut second = WorkspaceServer::with_stores(
        persisted,
        persisted_collab,
        second_store.clone(),
        second_store.clone(),
    );
    second.use_snapshot_store(second_store);
    let (base_second, second_handle) = start_server(second).await;
    let mut second_client = bases.clone();
    second_client.push(base_second.clone());
    let failed_over = tokio::task::spawn_blocking(move || {
        let rest = RemoteRest::connect_endpoints(&second_client, "owner-token");
        let mut client = Client::with_token(rest.clone(), "owner-token");
        let page = client
            .get_page_v2(&page_id_for_client)
            .expect("read persisted page on secondary");
        assert_eq!(page.title, "Persisted before failure");
        let next = client
            .create_page_v2(&PageDraft {
                title: "Written after failover".into(),
                icon: String::new(),
                parent: None,
            })
            .expect("write on secondary");
        (next.id.clone(), rest.base_url().to_string())
    });
    let failed_over = failed_over.await.expect("failover client task");
    assert_eq!(failed_over.1, base_second);
    assert_ne!(failed_over.0, page_id);
    let persisted = SqliteStore::open(&db)
        .expect("reopen shared store")
        .load_workspace()
        .expect("load workspace")
        .expect("persisted workspace");
    assert!(
        persisted
            .pages
            .iter()
            .any(|page| page.id == page_id && page.title == "Persisted before failure")
    );
    assert!(
        persisted
            .pages
            .iter()
            .any(|page| page.title == "Written after failover")
    );
    second_handle.abort();
    std::fs::remove_dir_all(dir).unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn failover_create_page_after_lost_commit_ack_is_idempotent() {
    let dir = common::temp_dir("failover-idempotent");
    let db = dir.join("shared.sqlite");
    let workspace = Workspace::seed("failover-idempotent");
    let collab = CollabState::new();
    let seed = SqliteStore::open(&db).expect("seed store");
    seed.persist_snapshots(&workspace, &collab)
        .expect("seed snapshot");
    let mut first = WorkspaceServer::with_stores(
        workspace.clone(),
        collab.clone(),
        seed.clone(),
        seed.clone(),
    );
    first.use_snapshot_store(seed.clone());
    let second_store = SqliteStore::open(&db).expect("second store");
    let mut second = WorkspaceServer::with_stores(
        workspace,
        collab,
        second_store.clone(),
        second_store.clone(),
    );
    second.use_snapshot_store(second_store);
    first.simulate_write_timeout(true);
    let (base_first, first_handle) = start_server(first).await;
    let (base_second, second_handle) = start_server(second).await;
    let active = tokio::task::spawn_blocking(move || {
        let rest = RemoteRest::connect_endpoints(&[base_first, base_second], "owner-token");
        let mut client = Client::with_token(rest.clone(), "owner-token");
        let page = client
            .create_page_v2(&PageDraft {
                title: "Only once".into(),
                icon: String::new(),
                parent: None,
            })
            .expect("create page across failover");
        assert_eq!(page.title, "Only once");
        rest.base_url()
    })
    .await
    .expect("create task");
    assert!(active.contains("127.0.0.1"));
    let persisted = SqliteStore::open(&db)
        .expect("reopen store")
        .load_workspace()
        .expect("load workspace")
        .expect("persisted workspace");
    assert_eq!(
        persisted
            .pages
            .iter()
            .filter(|page| page.title == "Only once")
            .count(),
        1,
        "failover must not duplicate a committed page create"
    );
    first_handle.abort();
    second_handle.abort();
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn keyed_mutation_replay_covers_block_comment_and_upload_after_restart() {
    use ion_of_notes::server::{API_VERSION, ApiRequest, Method, RequestTransport};
    const VIDEO: &[u8] = b"\x00\x00\x00\x18ftypisom\x00\x00\x02\x00isomiso2";
    let dir = common::temp_dir("keyed-mutations");
    let db = dir.join("shared.sqlite");
    let uploads = dir.join("uploads");
    let workspace = Workspace::seed("keyed-mutations");
    let collab = CollabState::new();
    let seed = SqliteStore::open(&db).expect("seed");
    seed.persist_snapshots(&workspace, &collab)
        .expect("seed snapshot");
    let open = || {
        let store = SqliteStore::open(&db).expect("store");
        let mut server = WorkspaceServer::with_stores(
            workspace.clone(),
            collab.clone(),
            store.clone(),
            store.clone(),
        );
        server.use_snapshot_store(store);
        server.use_uploads_dir(uploads.clone());
        server
    };
    let request = |method: Method, path: &str, body: Option<String>, key: &str| {
        ApiRequest::new(method, path, body)
            .with_header("ion-of-notes-version", API_VERSION)
            .with_header("authorization", "Bearer owner-token")
            .with_header("Idempotency-Key", key)
    };
    let mut server = open();
    let block_body = serde_json::to_string(&BlockChildrenRequest {
        children: vec![BlockInput {
            r#type: "paragraph".into(),
            text: Some("Idempotent block".into()),
            ..Default::default()
        }],
    })
    .unwrap();
    let block_request = request(
        Method::Patch,
        "/api/v2/blocks/p-home/children",
        Some(block_body),
        "b1a6f1b0-6f5a-4e0b-9e54-1f2f7e1e0001",
    );
    let block_first = server.handle(&block_request);
    assert!(
        (200..300).contains(&block_first.status),
        "{}",
        block_first.body
    );

    let comment_body = serde_json::to_string(&CommentInput {
        parent: ParentDto::Page {
            page_id: "p-home".into(),
        },
        discussion_id: None,
        property_id: None,
        anchor: None,
        rich_text: vec![RichText::text("Idempotent comment")],
        attachments: Vec::new(),
        display_name: None,
    })
    .unwrap();
    let comment_request = request(
        Method::Post,
        "/api/v2/comments",
        Some(comment_body),
        "b1a6f1b0-6f5a-4e0b-9e54-1f2f7e1e0002",
    );
    let comment_first = server.handle(&comment_request);
    assert!(
        (200..300).contains(&comment_first.status),
        "{}",
        comment_first.body
    );

    let mut upload_request = request(
        Method::Post,
        "/api/v2/media/video?page_id=p-home",
        None,
        "b1a6f1b0-6f5a-4e0b-9e54-1f2f7e1e0003",
    );
    upload_request.body_bytes = Some(VIDEO.to_vec());
    let upload_first = server.handle(&upload_request);
    assert!(
        (200..300).contains(&upload_first.status),
        "{}",
        upload_first.body
    );
    drop(server);

    let without_receipt = |body: &str| {
        let mut value: serde_json::Value = serde_json::from_str(body).unwrap();
        if let Some(data) = value.get_mut("data").and_then(|data| data.as_object_mut()) {
            data.remove("mutation_id");
            data.remove("workspace_revision");
        }
        value
    };
    let mut reopened = open();
    let block_replay = reopened.handle(&block_request);
    assert_eq!(block_replay.status, block_first.status);
    assert_eq!(
        without_receipt(&block_replay.body),
        without_receipt(&block_first.body)
    );
    let comment_replay = reopened.handle(&comment_request);
    assert_eq!(comment_replay.status, comment_first.status);
    assert_eq!(
        without_receipt(&comment_replay.body),
        without_receipt(&comment_first.body)
    );
    let upload_replay = reopened.handle(&upload_request);
    assert_eq!(upload_replay.status, upload_first.status);
    assert_eq!(
        without_receipt(&upload_replay.body),
        without_receipt(&upload_first.body)
    );
    let persisted = SqliteStore::open(&db)
        .expect("reopen")
        .load_workspace()
        .expect("load")
        .expect("workspace");
    assert_eq!(
        persisted
            .page("p-home")
            .unwrap()
            .blocks
            .iter()
            .filter(|block| block.text == "Idempotent block")
            .count(),
        1
    );
    assert_eq!(
        persisted
            .comments
            .iter()
            .filter(|comment| comment
                .rich_text
                .iter()
                .any(|text| text.plain_text() == "Idempotent comment"))
            .count(),
        1
    );
    assert_eq!(
        persisted
            .file_uploads
            .iter()
            .filter(|upload| upload.content_type.as_deref() == Some("video/mp4"))
            .count(),
        1
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn keyed_mutation_receipt_failure_replays_atomically_after_restart() {
    use ion_of_notes::model::Page;
    use ion_of_notes::server::{API_VERSION, ApiRequest, Method, RequestTransport};
    let dir = common::temp_dir("keyed-receipt-atomic");
    let db = dir.join("shared.sqlite");
    let workspace = Workspace::seed("keyed-receipt-atomic");
    let collab = CollabState::new();
    SqliteStore::open(&db)
        .expect("seed store")
        .persist_snapshots(&workspace, &collab)
        .expect("seed snapshot");
    let open = || {
        let store = SqliteStore::open(&db).expect("store");
        let mut server = WorkspaceServer::with_stores(
            store.load_workspace().unwrap().unwrap(),
            store.load_collab().unwrap().unwrap(),
            store.clone(),
            store.clone(),
        );
        server.use_snapshot_store(store);
        server
    };
    let key = "6e1a86c5-1b73-4e6d-9a84-6f75e3e00001";
    let request = ApiRequest::new(
        Method::Post,
        "/api/v2/pages",
        Some(serde_json::json!({"title": "Receipt atomic", "icon": ""}).to_string()),
    )
    .with_header("ion-of-notes-version", API_VERSION)
    .with_header("authorization", "Bearer owner-token")
    .with_header("Idempotency-Key", key);

    let admin = rusqlite::Connection::open(&db).expect("admin sqlite");
    admin
        .execute_batch(
            "CREATE TRIGGER fail_receipt BEFORE INSERT ON cluster_mutations
             WHEN NEW.mutation_id LIKE 'idempotent:%'
             BEGIN SELECT RAISE(ABORT, 'receipt failed'); END;",
        )
        .expect("install receipt failure");
    let mut server = open();
    let failed = server.handle(&request);
    assert!(
        !(200..300).contains(&failed.status),
        "receipt failure must be reported: {}",
        failed.body
    );
    drop(server);
    let persisted = SqliteStore::open(&db)
        .expect("reopen")
        .load_workspace()
        .expect("load")
        .expect("workspace");
    assert_eq!(
        persisted
            .pages
            .iter()
            .filter(|page| page.title == "Receipt atomic")
            .count(),
        1,
        "the mutation effect is already durable"
    );

    let original = persisted
        .pages
        .iter()
        .find(|page| page.title == "Receipt atomic")
        .unwrap()
        .clone();
    let mut later = open();
    let mut revised = original.clone();
    revised.title = "Edited after creation".into();
    let edit = later.handle(&ApiRequest::new(
        Method::Patch,
        format!("/api/pages/{}", revised.id),
        Some(serde_json::to_string(&revised).unwrap()),
    ));
    assert_eq!(edit.status, 200, "{}", edit.body);
    drop(later);

    admin
        .execute_batch("DROP TRIGGER fail_receipt;")
        .expect("remove receipt failure");
    let mut restarted = open();
    let replay = restarted.handle(&request);
    assert!(
        (200..300).contains(&replay.status),
        "replay after restart must succeed: {}",
        replay.body
    );
    let envelope: serde_json::Value = serde_json::from_str(&replay.body).unwrap();
    let returned: Page =
        serde_json::from_value(envelope["data"].clone()).expect("typed page replay");
    assert_eq!(returned, original);
    drop(restarted);
    admin
        .execute(
            "UPDATE cluster_mutations SET outcome_json = json_remove(outcome_json, '$.response')
         WHERE mutation_id = ?1",
            [key],
        )
        .unwrap();
    let legacy = open().handle(&request);
    assert_eq!(legacy.status, 410, "{}", legacy.body);
    let error: ion_of_notes::server::ApiError = serde_json::from_str(&legacy.body).unwrap();
    assert_eq!(error.code, "mutation_response_unavailable");
    assert_eq!(error.additional_data.unwrap()["mutation_id"], key);

    let persisted = SqliteStore::open(&db)
        .expect("reopen")
        .load_workspace()
        .expect("load")
        .expect("workspace");
    assert_eq!(
        persisted
            .pages
            .iter()
            .filter(|page| page.id == original.id)
            .count(),
        1,
        "replaying a committed key must not duplicate the page"
    );
    assert_eq!(persisted.page(&original.id).unwrap().title, revised.title);
    assert_eq!(persisted.pages.len(), workspace.pages.len() + 1);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn keyed_mutation_outcome_failure_rolls_back_effect() {
    use ion_of_notes::server::{API_VERSION, ApiRequest, Method, RequestTransport};
    let dir = common::temp_dir("keyed-outcome-atomic");
    let db = dir.join("shared.sqlite");
    let workspace = Workspace::seed("keyed-outcome-atomic");
    let collab = CollabState::new();
    SqliteStore::open(&db)
        .expect("seed store")
        .persist_snapshots(&workspace, &collab)
        .expect("seed snapshot");
    let open = || {
        let store = SqliteStore::open(&db).expect("store");
        let mut server = WorkspaceServer::with_stores(
            workspace.clone(),
            collab.clone(),
            store.clone(),
            store.clone(),
        );
        server.use_snapshot_store(store);
        server
    };
    let key = "6e1a86c5-1b73-4e6d-9a84-6f75e3e00002";
    let request = ApiRequest::new(
        Method::Post,
        "/api/v2/pages",
        Some(serde_json::json!({"title": "Outcome atomic", "icon": ""}).to_string()),
    )
    .with_header("ion-of-notes-version", API_VERSION)
    .with_header("authorization", "Bearer owner-token")
    .with_header("Idempotency-Key", key);

    let admin = rusqlite::Connection::open(&db).expect("admin sqlite");
    admin
        .execute_batch(
            "CREATE TRIGGER fail_outcome BEFORE INSERT ON cluster_mutations
             BEGIN SELECT RAISE(ABORT, 'outcome failed'); END;",
        )
        .expect("install outcome failure");
    let mut server = open();
    let failed = server.handle(&request);
    assert!(
        !(200..300).contains(&failed.status),
        "outcome failure must be reported: {}",
        failed.body
    );
    drop(server);
    let persisted = SqliteStore::open(&db)
        .expect("reopen")
        .load_workspace()
        .expect("load")
        .expect("workspace");
    assert_eq!(
        persisted
            .pages
            .iter()
            .filter(|page| page.title == "Outcome atomic")
            .count(),
        0,
        "the workspace effect must roll back with the failed outcome"
    );

    admin
        .execute_batch("DROP TRIGGER fail_outcome;")
        .expect("remove outcome failure");
    let mut retry = open();
    let ok = retry.handle(&request);
    assert!(
        (200..300).contains(&ok.status),
        "retry must succeed: {}",
        ok.body
    );
    drop(retry);
    let persisted = SqliteStore::open(&db)
        .expect("reopen")
        .load_workspace()
        .expect("load")
        .expect("workspace");
    assert_eq!(
        persisted
            .pages
            .iter()
            .filter(|page| page.title == "Outcome atomic")
            .count(),
        1,
        "retry after rolled-back outcome must persist one page"
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn idempotency_key_reused_with_different_payload_conflicts_in_memory() {
    use ion_of_notes::server::{API_VERSION, ApiRequest, Method, RequestTransport};
    let mut server = WorkspaceServer::new(Workspace::seed("idempotency-mismatch"));
    let key = "1d31f4d0-80d2-4a7e-8b4b-7a1b2c3d4e01";
    let request = |title: &str| {
        ApiRequest::new(
            Method::Post,
            "/api/v2/pages",
            Some(serde_json::json!({"title": title, "icon": ""}).to_string()),
        )
        .with_header("ion-of-notes-version", API_VERSION)
        .with_header("authorization", "Bearer owner-token")
        .with_header("Idempotency-Key", key)
    };
    let first = server.handle(&request("First payload"));
    assert_eq!(first.status, 201, "{}", first.body);
    let mismatch = server.handle(&request("Different payload"));
    assert_eq!(
        mismatch.status, 409,
        "same key with different payload must conflict: {}",
        mismatch.body
    );
    assert_eq!(
        server
            .workspace
            .pages
            .iter()
            .filter(|page| page.title == "First payload")
            .count(),
        1
    );
    assert!(
        !server
            .workspace
            .pages
            .iter()
            .any(|page| page.title == "Different payload")
    );
}

#[test]
fn idempotency_key_reused_with_different_payload_conflicts_after_restart() {
    use ion_of_notes::server::{API_VERSION, ApiRequest, Method, RequestTransport};
    let dir = common::temp_dir("idempotency-mismatch-restart");
    let db = dir.join("shared.sqlite");
    let workspace = Workspace::seed("idempotency-mismatch-restart");
    let collab = CollabState::new();
    SqliteStore::open(&db)
        .expect("seed store")
        .persist_snapshots(&workspace, &collab)
        .expect("seed snapshot");
    let open = || {
        let store = SqliteStore::open(&db).expect("store");
        let mut server = WorkspaceServer::with_stores(
            workspace.clone(),
            collab.clone(),
            store.clone(),
            store.clone(),
        );
        server.use_snapshot_store(store);
        server
    };
    let key = "1d31f4d0-80d2-4a7e-8b4b-7a1b2c3d4e02";
    let request = |title: &str| {
        ApiRequest::new(
            Method::Post,
            "/api/v2/pages",
            Some(serde_json::json!({"title": title, "icon": ""}).to_string()),
        )
        .with_header("ion-of-notes-version", API_VERSION)
        .with_header("authorization", "Bearer owner-token")
        .with_header("Idempotency-Key", key)
    };
    let mut first_server = open();
    assert_eq!(first_server.handle(&request("Durable first")).status, 201);
    drop(first_server);
    let mut restarted = open();
    let mismatch = restarted.handle(&request("Durable different"));
    assert_eq!(
        mismatch.status, 409,
        "durable same key with different payload must conflict: {}",
        mismatch.body
    );
    drop(restarted);
    let persisted = SqliteStore::open(&db)
        .expect("reopen")
        .load_workspace()
        .expect("load")
        .expect("workspace");
    assert_eq!(
        persisted
            .pages
            .iter()
            .filter(|page| page.title == "Durable first")
            .count(),
        1
    );
    assert!(
        !persisted
            .pages
            .iter()
            .any(|page| page.title == "Durable different")
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn in_memory_mutation_identity_survives_response_eviction() {
    use ion_of_notes::server::{API_VERSION, ApiError, ApiRequest, Method, RequestTransport};

    let mut server = WorkspaceServer::new(Workspace::seed("mutation-identity"));
    server.configure_idempotency_cache(1, 4096, Duration::from_secs(3600));
    let create = |index, title| {
        ApiRequest::new(
            Method::Post,
            "/api/v2/pages",
            Some(serde_json::json!({"title": title, "icon": ""}).to_string()),
        )
        .with_header("ion-of-notes-version", API_VERSION)
        .with_header("authorization", "Bearer owner-token")
        .with_header(
            "Idempotency-Key",
            format!("2a1b8e31-6f3e-4d8b-9a9f-00000000000{index}"),
        )
    };
    let first = create(1, "First accepted page");
    assert_eq!(server.handle(&first).status, 201);
    assert_eq!(
        server.handle(&create(2, "Second accepted page")).status,
        201
    );
    assert_eq!(server.idempotency_cache_stats().entries, 1);
    assert_eq!(server.idempotency_cache_stats().evictions, 1);

    let before_retry = server.workspace.clone();
    let replay = server.handle(&first);
    assert_eq!(replay.status, 410, "{}", replay.body);
    let outcome: ApiError = serde_json::from_str(&replay.body).unwrap();
    assert_eq!(outcome.code, "mutation_response_unavailable");
    assert_eq!(server.handle(&create(1, "Changed retry")).status, 409);
    assert_eq!(server.workspace, before_retry);
}

#[test]
fn oversized_idempotent_replies_bypass_the_response_cache() {
    use ion_of_notes::server::{API_VERSION, ApiRequest, Method, RequestTransport};

    let mut server = WorkspaceServer::new(Workspace::seed("strict-reply-budget"));
    server.configure_idempotency_cache(4, 4096, Duration::from_secs(3600));
    let create = |id, title: &str| {
        ApiRequest::new(
            Method::Post,
            "/api/v2/pages",
            Some(serde_json::json!({"title": title, "icon": ""}).to_string()),
        )
        .with_header("authorization", "Bearer owner-token")
        .with_header("ion-of-notes-version", API_VERSION)
        .with_header(
            "Idempotency-Key",
            format!("10afed1e-b8ea-4d84-86ec-00000000000{id}"),
        )
    };
    let small = create(1, "Small response");
    let large = create(2, &"L".repeat(12_000));
    assert_eq!(server.handle(&small).status, 201);
    let before_large = server.idempotency_cache_stats();
    assert_eq!(before_large.entries, 1);

    assert_eq!(server.handle(&large).status, 201);
    let after_large = server.idempotency_cache_stats();
    assert_eq!(after_large.entries, 1);
    assert_eq!(after_large.bytes, before_large.bytes);
    assert_eq!(server.handle(&small).status, 201);
    assert_eq!(server.handle(&large).status, 410);

    server.configure_idempotency_cache(4, 1, Duration::from_secs(3600));
    let reconfigured = server.idempotency_cache_stats();
    assert_eq!(reconfigured.entries, 0);
    assert_eq!(reconfigured.bytes, 0);
    assert_eq!(server.handle(&small).status, 410);
}

#[test]
fn durable_mutation_retention_protects_pending_publication_then_releases_key() {
    use ion_of_notes::server::{API_VERSION, ApiRequest, Method, RequestTransport};

    let dir = common::temp_dir("durable-mutation-retention");
    let db = dir.join("shared.sqlite");
    let workspace = Workspace::seed("durable-mutation-retention");
    let workspace_id = &workspace.settings.id;
    let store = SqliteStore::open(&db).unwrap();
    store
        .persist_snapshots(&workspace, &CollabState::new())
        .unwrap();
    let open = || {
        let mut server = WorkspaceServer::with_stores(
            store.load_workspace().unwrap().unwrap(),
            store.load_collab().unwrap().unwrap(),
            store.clone(),
            store.clone(),
        );
        server.use_snapshot_store(store.clone());
        server.configure_idempotency_cache(2, 4096, Duration::from_secs(60));
        server
    };
    let key = "787b4d6a-c237-4e3a-8df5-001453e8545d";
    let request = |title| {
        ApiRequest::new(
            Method::Post,
            "/api/v2/pages",
            Some(serde_json::json!({"title": title, "icon": ""}).to_string()),
        )
        .with_header("ion-of-notes-version", API_VERSION)
        .with_header("authorization", "Bearer owner-token")
        .with_header("Idempotency-Key", key)
    };
    assert_eq!(open().handle(&request("Original transaction")).status, 201);

    let admin = rusqlite::Connection::open(&db).unwrap();
    let times: (i64, i64) = admin.query_row(
        "SELECT COUNT(*), COUNT(DISTINCT json_extract(outcome_json, '$.created_at'))
         FROM cluster_mutations WHERE workspace_id = ?1 AND json_extract(outcome_json, '$.created_at') > 0",
        [workspace_id],
        |row| Ok((row.get(0)?, row.get(1)?)),
    ).unwrap();
    assert_eq!(
        times,
        (2, 1),
        "the receipt and outcome have the same acceptance time"
    );
    admin
        .execute(
            "UPDATE cluster_mutations SET outcome_json = CASE
             WHEN mutation_id LIKE 'idempotent:%' THEN json_set(outcome_json, '$.created_at', 1)
             ELSE json_remove(outcome_json, '$.created_at')
         END
         WHERE workspace_id = ?1",
            [workspace_id],
        )
        .unwrap();
    admin
        .execute(
            "INSERT INTO cluster_publications (workspace_id, publication_id, event_json)
         VALUES (?1, 'pending', '{}')",
            [workspace_id],
        )
        .unwrap();
    assert_eq!(
        open().prune_idempotent_responses().unwrap(),
        1,
        "only the HTTP receipt may expire"
    );
    assert_eq!(open().handle(&request("Changed transaction")).status, 409);
    admin
        .execute(
            "DELETE FROM cluster_publications WHERE workspace_id = ?1",
            [workspace_id],
        )
        .unwrap();

    assert_eq!(
        open().prune_idempotent_responses().unwrap(),
        1,
        "the committed outcome also expires"
    );
    assert_eq!(open().handle(&request("Changed transaction")).status, 201);
    let persisted = store.load_workspace().unwrap().unwrap();
    for title in ["Original transaction", "Changed transaction"] {
        assert_eq!(
            persisted
                .pages
                .iter()
                .filter(|page| page.title == title)
                .count(),
            1
        );
    }
    drop(admin);
    drop(store);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn idempotency_cache_bounds_and_durable_retention_are_explicit() {
    use ion_of_notes::cluster::ClusterMutationIdentity;
    use ion_of_notes::server::{API_VERSION, ApiRequest, Method, RequestTransport};
    use ion_of_notes::store::StoredIdempotentResponse;

    let mut memory = WorkspaceServer::new(Workspace::seed("idempotency-bounds"));
    memory.configure_idempotency_cache(2, 4096, Duration::from_secs(3600));
    for index in 0..3 {
        let key = format!("2a1b8e31-6f3e-4d8b-9a9f-00000000000{index}");
        let request = ApiRequest::new(
            Method::Post,
            "/api/v2/pages",
            Some(serde_json::json!({"title": format!("Bounded {index}"), "icon": ""}).to_string()),
        )
        .with_header("ion-of-notes-version", API_VERSION)
        .with_header("authorization", "Bearer owner-token")
        .with_header("Idempotency-Key", &key);
        assert_eq!(memory.handle(&request).status, 201);
    }
    let stats = memory.idempotency_cache_stats();
    assert_eq!(stats.entries, 2);
    assert_eq!(stats.max_entries, 2);
    assert_eq!(stats.max_bytes, 4096);
    assert!(stats.bytes <= stats.max_bytes);
    assert!(stats.evictions >= 1);
    assert_eq!(stats.retention_secs, 3600);

    let dir = common::temp_dir("idempotency-retention");
    let db = dir.join("shared.sqlite");
    let workspace = Workspace::seed("idempotency-retention");
    let collab = CollabState::new();
    let store = SqliteStore::open(&db).expect("store");
    store
        .persist_snapshots(&workspace, &collab)
        .expect("seed snapshot");
    let mut server = WorkspaceServer::with_stores(
        workspace.clone(),
        collab.clone(),
        store.clone(),
        store.clone(),
    );
    server.use_snapshot_store(store.clone());
    server.configure_idempotency_cache(8, 4096, Duration::from_secs(60));
    let owner = server.collab.owner_id();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();

    let old_key = "2a1b8e31-6f3e-4d8b-9a9f-000000000099";
    let old_body =
        serde_json::json!({"title": "Expired receipt must not replay", "icon": ""}).to_string();
    let old_fingerprint = ClusterMutationIdentity::fingerprint(
        Method::Post.as_str(),
        "/api/v2/pages",
        old_body.as_bytes(),
    );
    store
        .store_idempotent_response(
            &workspace.settings.id,
            &owner,
            old_key,
            &StoredIdempotentResponse {
                fingerprint: old_fingerprint,
                status: 201,
                body: r#"{"data":"stale receipt","error":null}"#.into(),
                created_at: now.saturating_sub(3600),
            },
        )
        .unwrap();
    let old_request = ApiRequest::new(Method::Post, "/api/v2/pages", Some(old_body))
        .with_header("ion-of-notes-version", API_VERSION)
        .with_header("authorization", "Bearer owner-token")
        .with_header("Idempotency-Key", old_key);
    server.configure_idempotency_cache(8, 4096, Duration::from_secs(7200));
    let cached = server.handle(&old_request);
    assert!(cached.body.contains("stale receipt"), "{}", cached.body);
    server.configure_idempotency_cache(8, 4096, Duration::from_secs(60));
    let executed = server.handle(&old_request);
    assert_eq!(executed.status, 201, "{}", executed.body);
    assert!(
        server
            .workspace
            .pages
            .iter()
            .any(|page| page.title == "Expired receipt must not replay")
    );

    let old_receipt = StoredIdempotentResponse {
        fingerprint: "old".into(),
        status: 201,
        body: "{}".into(),
        created_at: now.saturating_sub(3600),
    };
    store
        .store_idempotent_response(&workspace.settings.id, &owner, "old-id", &old_receipt)
        .unwrap();
    let recent_key = "2a1b8e31-6f3e-4d8b-9a9f-000000000098";
    let recent = ApiRequest::new(
        Method::Post,
        "/api/v2/pages",
        Some(serde_json::json!({"title": "Recent receipt", "icon": ""}).to_string()),
    )
    .with_header("ion-of-notes-version", API_VERSION)
    .with_header("authorization", "Bearer owner-token")
    .with_header("Idempotency-Key", recent_key);
    assert_eq!(server.handle(&recent).status, 201);
    assert_eq!(server.prune_idempotent_responses().unwrap(), 1);
    assert!(
        store
            .load_idempotent_response(&workspace.settings.id, &owner, "old-id")
            .unwrap()
            .is_none()
    );
    assert!(
        store
            .load_idempotent_response(&workspace.settings.id, &owner, recent_key)
            .unwrap()
            .is_some()
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn typed_client_reuses_pending_comment_identity_after_receipt_failure() {
    let dir = common::temp_dir("comment-typed-reconcile");
    let db = dir.join("shared.sqlite");
    let workspace = Workspace::seed("comment-typed-reconcile");
    let collab = CollabState::new();
    SqliteStore::open(&db)
        .expect("seed store")
        .persist_snapshots(&workspace, &collab)
        .expect("seed snapshot");
    let store = SqliteStore::open(&db).expect("store");
    let workspace = store.load_workspace().expect("load").expect("workspace");
    let collab = store.load_collab().expect("load").expect("collab");
    let mut server = WorkspaceServer::with_stores(workspace, collab, store.clone(), store.clone());
    server.use_snapshot_store(store);
    let admin = rusqlite::Connection::open(&db).expect("admin sqlite");
    admin
        .execute_batch(
            "CREATE TRIGGER fail_receipt BEFORE INSERT ON cluster_mutations
             WHEN NEW.mutation_id LIKE 'idempotent:%'
             BEGIN SELECT RAISE(ABORT, 'receipt failed'); END;",
        )
        .expect("install receipt failure");
    let mut client = Client::new(DesktopApi::Local(Box::new(server)));
    let input = CommentInput {
        parent: ParentDto::Page {
            page_id: "p-home".into(),
        },
        discussion_id: None,
        property_id: None,
        anchor: None,
        rich_text: vec![RichText::text("Typed comment once")],
        attachments: Vec::new(),
        display_name: None,
    };
    assert!(client.create_comment_v2(&input).is_err());
    let comment = client
        .create_comment_v2(&input)
        .expect("retry reuses the original idempotency key");
    assert_eq!(comment.rich_text[0].plain_text(), "Typed comment once");
    let comments = client
        .list_comments_v2(Some("p-home"), None)
        .expect("list comments");
    assert_eq!(
        comments
            .iter()
            .filter(|comment| comment
                .rich_text
                .iter()
                .any(|text| text.plain_text() == "Typed comment once"))
            .count(),
        1,
        "typed client retry must not duplicate the comment"
    );
    drop(client);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn typed_client_reconciles_committed_comment_without_response() {
    let dir = common::temp_dir("comment-typed-410");
    let db = dir.join("shared.sqlite");
    let workspace = Workspace::seed("comment-typed-410");
    let collab = CollabState::new();
    SqliteStore::open(&db)
        .expect("seed store")
        .persist_snapshots(&workspace, &collab)
        .expect("seed snapshot");
    let store = SqliteStore::open(&db).expect("store");
    let workspace = store.load_workspace().expect("load").expect("workspace");
    let collab = store.load_collab().expect("load").expect("collab");
    let mut server = WorkspaceServer::with_stores(workspace, collab, store.clone(), store.clone());
    server.use_snapshot_store(store);
    let admin = rusqlite::Connection::open(&db).expect("admin sqlite");
    admin
        .execute_batch(
            "CREATE TRIGGER fail_receipt BEFORE INSERT ON cluster_mutations
             WHEN NEW.mutation_id LIKE 'idempotent:%'
             BEGIN SELECT RAISE(ABORT, 'receipt failed'); END;",
        )
        .expect("install receipt failure");
    let mut client = Client::new(DesktopApi::Local(Box::new(server)));
    let input = CommentInput {
        parent: ParentDto::Page {
            page_id: "p-home".into(),
        },
        discussion_id: None,
        property_id: None,
        anchor: None,
        rich_text: vec![RichText::text("Legacy committed comment")],
        attachments: Vec::new(),
        display_name: None,
    };
    assert!(client.create_comment_v2(&input).is_err());
    let mutation_id: String = admin
        .query_row(
            "SELECT mutation_id FROM cluster_mutations
             WHERE mutation_id NOT LIKE 'idempotent:%'
             ORDER BY rowid DESC LIMIT 1",
            [],
            |row| row.get(0),
        )
        .expect("outcome row");
    admin
        .execute(
            "UPDATE cluster_mutations
             SET outcome_json = json_remove(outcome_json, '$.response')
             WHERE mutation_id = ?1",
            [&mutation_id],
        )
        .expect("remove prepared response");
    let reconciled = client
        .create_comment_v2(&input)
        .expect("410 outcome must reconcile against the committed comment");
    assert_eq!(
        reconciled.rich_text[0].plain_text(),
        "Legacy committed comment"
    );
    let comments = client
        .list_comments_v2(Some("p-home"), None)
        .expect("list comments");
    assert_eq!(
        comments
            .iter()
            .filter(|comment| comment
                .rich_text
                .iter()
                .any(|text| text.plain_text() == "Legacy committed comment"))
            .count(),
        1,
        "410 reconciliation must not submit a second comment"
    );
    drop(client);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn committed_comment_recovery_uses_the_recorded_resource_identity() {
    use ion_of_notes::server::{API_VERSION, ApiRequest, Method, RequestTransport};

    let dir = common::temp_dir("comment-resource-recovery");
    let db = dir.join("shared.sqlite");
    let workspace = Workspace::seed("comment-resource-recovery");
    let collab = CollabState::new();
    SqliteStore::open(&db)
        .expect("seed store")
        .persist_snapshots(&workspace, &collab)
        .expect("seed snapshot");
    let store = SqliteStore::open(&db).expect("store");
    let workspace = store.load_workspace().expect("load").expect("workspace");
    let collab = store.load_collab().expect("load").expect("collab");
    let mut server = WorkspaceServer::with_stores(workspace, collab, store.clone(), store.clone());
    server.use_snapshot_store(store);
    let admin = rusqlite::Connection::open(&db).expect("admin sqlite");
    admin
        .execute_batch(
            "CREATE TRIGGER fail_receipt BEFORE INSERT ON cluster_mutations
             WHEN NEW.mutation_id LIKE 'idempotent:%'
             BEGIN SELECT RAISE(ABORT, 'receipt failed'); END;",
        )
        .expect("install receipt failure");
    let mut client = Client::new(DesktopApi::Local(Box::new(server)));
    let input = CommentInput {
        parent: ParentDto::Page {
            page_id: "p-home".into(),
        },
        discussion_id: None,
        property_id: None,
        anchor: None,
        rich_text: vec![RichText::text("Same content")],
        attachments: Vec::new(),
        display_name: None,
    };
    let first_body = serde_json::to_string(&input).unwrap();
    let first_request = client
        .v2_request(Method::Post, "/api/v2/comments", Some(first_body.clone()))
        .unwrap();
    let first_key = first_request
        .header("Idempotency-Key")
        .expect("first key")
        .to_string();
    assert!(client.create_comment_v2(&input).is_err());
    let first_comment_id: String = admin
        .query_row(
            "SELECT json_extract(outcome_json, '$.resource.resource_id')
             FROM cluster_mutations WHERE mutation_id = ?1",
            [&first_key],
            |row| row.get(0),
        )
        .expect("recorded comment resource");
    assert!(first_comment_id.starts_with("comment-"));

    // A second identical comment is a different intent and must not be
    // mistaken for the first operation during recovery.
    let second_request = ApiRequest::new(Method::Post, "/api/v2/comments", Some(first_body))
        .with_header("ion-of-notes-version", API_VERSION)
        .with_header("authorization", "Bearer owner-token")
        .with_header("Idempotency-Key", "c2c2c2c2-1111-4222-8333-000000000044");
    let second = client.api_mut().handle(&second_request);
    assert!(
        second.status == 503,
        "the injected receipt failure must still leave the second comment committed: {}",
        second.body
    );
    let second_comment_id: String = admin
        .query_row(
            "SELECT json_extract(outcome_json, '$.resource.resource_id')
             FROM cluster_mutations WHERE mutation_id = ?1",
            ["c2c2c2c2-1111-4222-8333-000000000044"],
            |row| row.get(0),
        )
        .expect("second comment resource");
    assert_ne!(first_comment_id, second_comment_id);

    admin
        .execute(
            "UPDATE cluster_mutations
             SET outcome_json = json_remove(outcome_json, '$.response')
             WHERE mutation_id = ?1",
            [&first_key],
        )
        .expect("remove original response");
    let recovered = client
        .create_comment_v2(&input)
        .expect("410 outcome must recover the recorded resource");
    assert_eq!(
        recovered.id, first_comment_id,
        "recovery must return the original committed comment, not a newer identical one"
    );
    assert_ne!(recovered.id, second_comment_id);
    let comments = client
        .list_comments_v2(Some("p-home"), None)
        .expect("list comments");
    assert_eq!(
        comments
            .iter()
            .filter(|comment| comment
                .rich_text
                .iter()
                .any(|text| text.plain_text() == "Same content"))
            .count(),
        2,
        "recovery must not create another comment"
    );

    // A legacy outcome without resource metadata is ambiguous and must not
    // fall back to matching another comment by text.
    assert!(client.create_comment_v2(&input).is_err());
    let legacy_key: String = admin
        .query_row(
            "SELECT mutation_id FROM cluster_mutations
             WHERE mutation_id NOT LIKE 'idempotent:%'
               AND mutation_id NOT IN (?1, ?2)
             ORDER BY rowid DESC LIMIT 1",
            [
                &first_key,
                &"c2c2c2c2-1111-4222-8333-000000000044".to_string(),
            ],
            |row| row.get(0),
        )
        .expect("third committed outcome");
    admin
        .execute(
            "UPDATE cluster_mutations
             SET outcome_json = json_remove(outcome_json, '$.response', '$.resource')
             WHERE mutation_id = ?1",
            [&legacy_key],
        )
        .expect("remove legacy metadata");
    let legacy = client.create_comment_v2(&input);
    assert!(
        matches!(
            legacy,
            Err(ClientError::CommittedWithoutResponse {
                resource_id: None,
                ..
            })
        ),
        "legacy outcomes without a resource identity must stay ambiguous: {legacy:?}"
    );
    let comments = client
        .list_comments_v2(Some("p-home"), None)
        .expect("list comments");
    assert_eq!(
        comments
            .iter()
            .filter(|comment| comment
                .rich_text
                .iter()
                .any(|text| text.plain_text() == "Same content"))
            .count(),
        3,
        "an ambiguous legacy recovery must not guess or create another comment"
    );
    drop(client);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn reconciled_comment_completes_its_intent_before_a_new_identical_submission() {
    use ion_of_notes::server::Method;
    let dir = common::temp_dir("comment-reconcile-intent");
    let db = dir.join("shared.sqlite");
    let workspace = Workspace::seed("comment-reconcile-intent");
    let collab = CollabState::new();
    SqliteStore::open(&db)
        .expect("seed store")
        .persist_snapshots(&workspace, &collab)
        .expect("seed snapshot");
    let store = SqliteStore::open(&db).expect("store");
    let workspace = store.load_workspace().expect("load").expect("workspace");
    let collab = store.load_collab().expect("load").expect("collab");
    let mut server = WorkspaceServer::with_stores(workspace, collab, store.clone(), store.clone());
    server.use_snapshot_store(store);
    let admin = rusqlite::Connection::open(&db).expect("admin sqlite");
    admin
        .execute_batch(
            "CREATE TRIGGER fail_receipt BEFORE INSERT ON cluster_mutations
             WHEN NEW.mutation_id LIKE 'idempotent:%'
             BEGIN SELECT RAISE(ABORT, 'receipt failed'); END;",
        )
        .expect("install receipt failure");
    let mut client = Client::new(DesktopApi::Local(Box::new(server)));
    let input = CommentInput {
        parent: ParentDto::Page {
            page_id: "p-home".into(),
        },
        discussion_id: None,
        property_id: None,
        anchor: None,
        rich_text: vec![RichText::text("Intent once")],
        attachments: Vec::new(),
        display_name: None,
    };
    let request = client
        .v2_request(
            Method::Post,
            "/api/v2/comments",
            Some(serde_json::to_string(&input).unwrap()),
        )
        .unwrap();
    let key = request
        .header("Idempotency-Key")
        .expect("pending key")
        .to_string();
    assert!(client.create_comment_v2(&input).is_err());
    admin
        .execute(
            "UPDATE cluster_mutations
             SET outcome_json = json_remove(outcome_json, '$.response')
             WHERE mutation_id = ?1",
            [&key],
        )
        .expect("remove original response");
    let recovered = client
        .create_comment_v2(&input)
        .expect("reconcile the original committed comment");
    admin
        .execute_batch("DROP TRIGGER fail_receipt;")
        .expect("remove receipt failure");
    let next = client
        .create_comment_v2(&input)
        .expect("a new submission is a new intent");
    assert_ne!(
        recovered.id, next.id,
        "the reconciled intent must be complete before a new identical submission"
    );
    let comments = client
        .list_comments_v2(Some("p-home"), None)
        .expect("list comments");
    assert_eq!(
        comments
            .iter()
            .filter(|comment| comment
                .rich_text
                .iter()
                .any(|text| text.plain_text() == "Intent once"))
            .count(),
        2,
        "the new submission must create a second comment"
    );
    drop(client);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn composite_comment_submission_retries_without_duplicate_upload_or_comment() {
    use ion_of_notes::server::{ApiRequest, ApiResponse, Method, RequestTransport};

    struct TruncateFirstCommentSuccess {
        inner: WorkspaceServer,
        truncate_next_comment: bool,
    }

    impl RequestTransport for TruncateFirstCommentSuccess {
        fn handle(&mut self, request: &ApiRequest) -> ApiResponse {
            let mut response = self.inner.handle(request);
            if self.truncate_next_comment
                && request.method == Method::Post
                && request.path == "/api/v2/comments"
                && (200..300).contains(&response.status)
            {
                self.truncate_next_comment = false;
                response.body = response.body.chars().take(24).collect();
            }
            response
        }
    }

    let directory = common::temp_dir("composite-comment");
    let attachment = directory.join("attachment.txt");
    std::fs::write(&attachment, b"attachment payload").unwrap();
    let mut server = WorkspaceServer::new(Workspace::seed("composite-comment"));
    server.use_uploads_dir(directory.join("uploads"));
    let mut client = Client::new(TruncateFirstCommentSuccess {
        inner: server,
        truncate_next_comment: true,
    });
    let input = CommentInput {
        parent: ParentDto::Page {
            page_id: "p-home".into(),
        },
        discussion_id: None,
        property_id: None,
        anchor: None,
        rich_text: vec![RichText::text("Comment with attachment")],
        attachments: Vec::new(),
        display_name: None,
    };
    let mut submission =
        ion_of_notes::client::CommentSubmission::new(input.clone(), Some(attachment.clone()));
    assert!(matches!(
        client.submit_comment_submission(&mut submission),
        Err(ClientError::Decode(_))
    ));
    let (comment, upload) = client
        .submit_comment_submission(&mut submission)
        .expect("retry must reuse the confirmed upload and operation identity");
    let upload = upload.expect("confirmed upload");
    assert_eq!(upload.id, submission.confirmed_upload.as_ref().unwrap().id);
    assert_eq!(comment.rich_text[0].plain_text(), "Comment with attachment");
    assert_eq!(comment.attachments.len(), 1);
    assert!(matches!(
        &comment.attachments[0].file,
        ion_of_notes::model::FileObject::File { url, .. } if url.contains(&upload.id)
    ));
    let comments = client
        .list_comments_v2(Some("p-home"), None)
        .expect("list comments");
    assert_eq!(
        comments
            .iter()
            .filter(|comment| comment
                .rich_text
                .iter()
                .any(|text| text.plain_text() == "Comment with attachment"))
            .count(),
        1,
        "composite retry must create exactly one comment"
    );
    let uploads = client.list_file_uploads_v2().expect("list uploads");
    assert_eq!(
        uploads
            .iter()
            .filter(|candidate| candidate.id == upload.id)
            .count(),
        1,
        "the confirmed upload must be reused instead of duplicated"
    );

    // Direct use of the public upload/create methods must also reuse the
    // confirmed upload when the comment response is lost.
    let mut client = Client::new(TruncateFirstCommentSuccess {
        inner: WorkspaceServer::new(Workspace::seed("composite-direct")),
        truncate_next_comment: true,
    });
    let mut direct = CommentInput {
        parent: ParentDto::Page {
            page_id: "p-home".into(),
        },
        discussion_id: None,
        property_id: None,
        anchor: None,
        rich_text: vec![RichText::text("Direct composite retry")],
        attachments: Vec::new(),
        display_name: None,
    };
    let (attachment_input, _) =
        ion_of_notes::client::upload_comment_attachment(&mut client, &attachment, Some("p-home"))
            .expect("first upload");
    direct.attachments.push(attachment_input);
    assert!(client.create_comment_v2(&direct).is_err());
    direct.attachments.clear();
    let (attachment_input, _) =
        ion_of_notes::client::upload_comment_attachment(&mut client, &attachment, Some("p-home"))
            .expect("cached upload");
    direct.attachments.push(attachment_input);
    let comment = client
        .create_comment_v2(&direct)
        .expect("retry replays the committed comment");
    assert_eq!(comment.rich_text[0].plain_text(), "Direct composite retry");
    let comments = client
        .list_comments_v2(Some("p-home"), None)
        .expect("list comments");
    assert_eq!(
        comments
            .iter()
            .filter(|comment| comment
                .rich_text
                .iter()
                .any(|text| text.plain_text() == "Direct composite retry"))
            .count(),
        1
    );
    let _ = std::fs::remove_dir_all(directory);
}

#[test]
fn independent_block_append_and_reaction_survive_interleaved_successes() {
    use ion_of_notes::server::{ApiRequest, ApiResponse, Method, RequestTransport};

    struct LoseSelectedResponses {
        inner: WorkspaceServer,
        lose_block: bool,
        lose_reaction: bool,
    }

    impl RequestTransport for LoseSelectedResponses {
        fn handle(&mut self, request: &ApiRequest) -> ApiResponse {
            let response = self.inner.handle(request);
            if (200..300).contains(&response.status)
                && request.method == Method::Patch
                && request.path.ends_with("/children")
                && self.lose_block
                && request
                    .body
                    .as_deref()
                    .is_some_and(|body| body.contains("Block A"))
            {
                self.lose_block = false;
                return ApiResponse {
                    status: 503,
                    body: "simulated lost block response".into(),
                    request_id: None,
                };
            }
            if (200..300).contains(&response.status)
                && request.method == Method::Patch
                && request.path.ends_with("/state")
                && self.lose_reaction
                && request
                    .body
                    .as_deref()
                    .is_some_and(|body| body.contains("thumbs"))
            {
                self.lose_reaction = false;
                return ApiResponse {
                    status: 503,
                    body: "simulated lost reaction response".into(),
                    request_id: None,
                };
            }
            response
        }
    }

    let mut client = Client::new(LoseSelectedResponses {
        inner: WorkspaceServer::new(Workspace::seed("independent-operations")),
        lose_block: true,
        lose_reaction: true,
    });
    let block = |text: &str| {
        vec![BlockInput {
            r#type: "paragraph".into(),
            text: Some(text.into()),
            ..BlockInput::default()
        }]
    };
    assert!(
        client
            .append_block_children_v2("p-home", &block("Block A"))
            .is_err()
    );
    client
        .append_block_children_v2("p-home", &block("Block B"))
        .expect("independent block B");
    client
        .append_block_children_v2("p-home", &block("Block A"))
        .expect("retry block A replays the pending identity");
    let children = client.list_block_children_v2("p-home").expect("children");
    let mut texts: Vec<_> = children
        .iter()
        .filter_map(|block| block.rich_text.first().map(|text| text.plain_text()))
        .collect();
    texts.sort_unstable();
    assert_eq!(
        texts.iter().filter(|text| **text == "Block A").count(),
        1,
        "interleaved block B must not supersede pending block A: {texts:?}"
    );
    assert_eq!(texts.iter().filter(|text| **text == "Block B").count(), 1);

    let comment = client
        .create_comment_v2(&CommentInput {
            parent: ParentDto::Page {
                page_id: "p-home".into(),
            },
            discussion_id: None,
            property_id: None,
            anchor: None,
            rich_text: vec![RichText::text("Reaction target")],
            attachments: Vec::new(),
            display_name: None,
        })
        .expect("create comment");
    let reaction = CommentStateInput {
        reaction: Some(CommentReactionToggle {
            emoji: "thumbs_up".into(),
        }),
        ..CommentStateInput::default()
    };
    assert!(
        client
            .update_comment_state_v2(&comment.id, &reaction)
            .is_err()
    );
    let read = CommentStateInput {
        read: Some(true),
        ..CommentStateInput::default()
    };
    client
        .update_comment_state_v2(&comment.id, &read)
        .expect("independent read state");
    let replayed = client
        .update_comment_state_v2(&comment.id, &reaction)
        .expect("reaction retry replays pending identity");
    assert_eq!(
        replayed.reactions.len(),
        1,
        "a read update must not supersede a pending reaction toggle"
    );
    let state = client.get_comment_v2(&comment.id).expect("comment state");
    assert_eq!(state.reactions.len(), 1);
    assert!(state.read);
}

#[test]
fn interleaved_attached_comment_submissions_keep_distinct_intents_and_upload() {
    use ion_of_notes::server::{ApiRequest, ApiResponse, Method, RequestTransport};

    struct TruncateFirstAttachedComment {
        inner: WorkspaceServer,
        truncate_next: bool,
    }

    impl RequestTransport for TruncateFirstAttachedComment {
        fn handle(&mut self, request: &ApiRequest) -> ApiResponse {
            let mut response = self.inner.handle(request);
            if self.truncate_next
                && request.method == Method::Post
                && request.path == "/api/v2/comments"
                && request
                    .body
                    .as_deref()
                    .is_some_and(|body| body.contains("Attached A"))
                && (200..300).contains(&response.status)
            {
                self.truncate_next = false;
                response.body = response.body.chars().take(24).collect();
            }
            response
        }
    }

    let directory = common::temp_dir("interleaved-attached-comments");
    let attachment = directory.join("same.txt");
    std::fs::write(&attachment, b"same attachment bytes").unwrap();
    let mut server = WorkspaceServer::new(Workspace::seed("interleaved-attached-comments"));
    server.use_uploads_dir(directory.join("uploads"));
    let mut client = Client::new(TruncateFirstAttachedComment {
        inner: server,
        truncate_next: true,
    });
    let input = |text: &str| CommentInput {
        parent: ParentDto::Page {
            page_id: "p-home".into(),
        },
        discussion_id: None,
        property_id: None,
        anchor: None,
        rich_text: vec![RichText::text(text)],
        attachments: Vec::new(),
        display_name: None,
    };
    let mut first = input("Attached A");
    let (attachment_a, upload_a) =
        ion_of_notes::client::upload_comment_attachment(&mut client, &attachment, Some("p-home"))
            .expect("first upload");
    first.attachments.push(attachment_a);
    assert!(client.create_comment_v2(&first).is_err());

    let mut second = input("Attached B");
    let (attachment_b, upload_b) =
        ion_of_notes::client::upload_comment_attachment(&mut client, &attachment, Some("p-home"))
            .expect("shared upload for independent submission");
    assert_eq!(upload_a.id, upload_b.id);
    second.attachments.push(attachment_b);
    client
        .create_comment_v2(&second)
        .expect("independent comment B");

    first.attachments.clear();
    let (attachment_a_retry, upload_a_retry) =
        ion_of_notes::client::upload_comment_attachment(&mut client, &attachment, Some("p-home"))
            .expect("retry still owns shared upload");
    assert_eq!(upload_a.id, upload_a_retry.id);
    first.attachments.push(attachment_a_retry);
    client
        .create_comment_v2(&first)
        .expect("retry A replays committed comment");
    let comments = client
        .list_comments_v2(Some("p-home"), None)
        .expect("list comments");
    assert_eq!(
        comments
            .iter()
            .filter(|comment| comment
                .rich_text
                .iter()
                .any(|text| text.plain_text() == "Attached A"))
            .count(),
        1
    );
    assert_eq!(
        comments
            .iter()
            .filter(|comment| comment
                .rich_text
                .iter()
                .any(|text| text.plain_text() == "Attached B"))
            .count(),
        1
    );
    let uploads = client.list_file_uploads_v2().expect("list uploads");
    assert_eq!(
        uploads.len(),
        1,
        "interleaved submissions with the same file must keep one upload"
    );
    let _ = std::fs::remove_dir_all(directory);
}

#[test]
fn lost_send_or_complete_response_resumes_the_same_composite_upload() {
    use ion_of_notes::client::CommentSubmission;
    use ion_of_notes::server::{ApiRequest, ApiResponse, Method, RequestTransport};

    struct TruncateUploadStage {
        inner: WorkspaceServer,
        suffix: &'static str,
        truncate_next: bool,
    }

    impl RequestTransport for TruncateUploadStage {
        fn handle(&mut self, request: &ApiRequest) -> ApiResponse {
            let mut response = self.inner.handle(request);
            if self.truncate_next
                && request.method == Method::Post
                && request.path.ends_with(self.suffix)
                && (200..300).contains(&response.status)
            {
                self.truncate_next = false;
                response.body = response.body.chars().take(24).collect();
            }
            response
        }
    }

    for (label, suffix) in [("send", "/send"), ("complete", "/complete")] {
        let directory = common::temp_dir(&format!("staged-upload-{label}"));
        let attachment = directory.join("attachment.txt");
        std::fs::write(&attachment, format!("staged bytes {label}")).unwrap();
        let mut server = WorkspaceServer::new(Workspace::seed(&format!("staged-{label}")));
        server.use_uploads_dir(directory.join("uploads"));
        let mut client = Client::new(TruncateUploadStage {
            inner: server,
            suffix,
            truncate_next: true,
        });
        let input = CommentInput {
            parent: ParentDto::Page {
                page_id: "p-home".into(),
            },
            discussion_id: None,
            property_id: None,
            anchor: None,
            rich_text: vec![RichText::text(format!("Staged {label}"))],
            attachments: Vec::new(),
            display_name: None,
        };
        let mut submission = CommentSubmission::new(input, Some(attachment.clone()));
        assert!(matches!(
            client.submit_comment_submission(&mut submission),
            Err(ClientError::Decode(_))
        ));
        let (comment, upload) = client
            .submit_comment_submission(&mut submission)
            .unwrap_or_else(|error| panic!("{label} retry failed: {error:?}"));
        assert_eq!(comment.rich_text[0].plain_text(), format!("Staged {label}"));
        let upload = upload.expect("confirmed upload");
        assert_eq!(upload.id, submission.confirmed_upload.unwrap().id);
        let comments = client
            .list_comments_v2(Some("p-home"), None)
            .expect("list comments");
        assert_eq!(
            comments
                .iter()
                .filter(|candidate| candidate.id == comment.id)
                .count(),
            1
        );
        let uploads = client.list_file_uploads_v2().expect("list uploads");
        assert_eq!(
            uploads.len(),
            1,
            "lost {label} response must not leave duplicate uploads: {uploads:?}"
        );
        let _ = std::fs::remove_dir_all(directory);
    }
}

#[test]
fn explicit_operation_identity_does_not_complete_an_automatic_pending_intent() {
    use ion_of_notes::client::CommentSubmission;
    use ion_of_notes::server::{ApiRequest, ApiResponse, Method, RequestTransport};

    struct TruncateFirstAutomaticComment {
        inner: WorkspaceServer,
        truncate_next: bool,
    }

    impl RequestTransport for TruncateFirstAutomaticComment {
        fn handle(&mut self, request: &ApiRequest) -> ApiResponse {
            let mut response = self.inner.handle(request);
            if self.truncate_next
                && request.method == Method::Post
                && request.path == "/api/v2/comments"
                && (200..300).contains(&response.status)
            {
                self.truncate_next = false;
                response.body = response.body.chars().take(24).collect();
            }
            response
        }
    }

    let mut client = Client::new(TruncateFirstAutomaticComment {
        inner: WorkspaceServer::new(Workspace::seed("explicit-operation-isolation")),
        truncate_next: true,
    });
    let input = CommentInput {
        parent: ParentDto::Page {
            page_id: "p-home".into(),
        },
        discussion_id: None,
        property_id: None,
        anchor: None,
        rich_text: vec![RichText::text("Same explicit content")],
        attachments: Vec::new(),
        display_name: None,
    };
    assert!(matches!(
        client.create_comment_v2(&input),
        Err(ClientError::Decode(_))
    ));
    assert_eq!(client.pending_mutation_stats().entries, 1);
    let mut explicit = CommentSubmission::new(input.clone(), None);
    let (explicit_comment, _) = client
        .submit_comment_submission(&mut explicit)
        .expect("explicit submission with its own key");
    assert_eq!(client.pending_mutation_stats().entries, 1);
    let replayed = client
        .create_comment_v2(&input)
        .expect("automatic pending intent retry");
    assert_ne!(replayed.id, explicit_comment.id);
    let comments = client
        .list_comments_v2(Some("p-home"), None)
        .expect("list comments");
    assert_eq!(
        comments
            .iter()
            .filter(|comment| comment
                .rich_text
                .iter()
                .any(|text| text.plain_text() == "Same explicit content"))
            .count(),
        2,
        "explicit completion must not remove the automatic pending identity"
    );
}

#[test]
fn new_comment_state_intent_after_a_completed_change_uses_a_fresh_identity() {
    use ion_of_notes::model::CommentStateInput;
    use ion_of_notes::server::{ApiRequest, ApiResponse, Method, RequestTransport};

    struct LoseFirstStateResponse {
        inner: WorkspaceServer,
        lose_next: bool,
    }

    impl RequestTransport for LoseFirstStateResponse {
        fn handle(&mut self, request: &ApiRequest) -> ApiResponse {
            let response = self.inner.handle(request);
            if self.lose_next
                && request.method == Method::Patch
                && request.path.ends_with("/state")
                && response.status == 200
            {
                self.lose_next = false;
                return ApiResponse {
                    status: 503,
                    body: "simulated lost state response".into(),
                    request_id: None,
                };
            }
            response
        }
    }

    let mut client = Client::new(LoseFirstStateResponse {
        inner: WorkspaceServer::new(Workspace::seed("state-intent-lifecycle")),
        lose_next: true,
    });
    let input = CommentInput {
        parent: ParentDto::Page {
            page_id: "p-home".into(),
        },
        discussion_id: None,
        property_id: None,
        anchor: None,
        rich_text: vec![RichText::text("Lifecycle comment")],
        attachments: Vec::new(),
        display_name: None,
    };
    let comment = client.create_comment_v2(&input).expect("create comment");
    let resolve = CommentStateInput {
        resolved: Some(true),
        ..Default::default()
    };
    assert!(
        client
            .update_comment_state_v2(&comment.id, &resolve)
            .is_err()
    );
    let resolved = client.get_comment_v2(&comment.id).expect("read resolved");
    assert!(resolved.resolved);

    let reopen = CommentStateInput {
        resolved: Some(false),
        ..Default::default()
    };
    let reopened = client
        .update_comment_state_v2(&comment.id, &reopen)
        .expect("reopen comment");
    assert!(!reopened.resolved);

    let resolved_again = client
        .update_comment_state_v2(&comment.id, &resolve)
        .expect("resolve again with a new intent");
    assert!(resolved_again.resolved);
    let server_state = client
        .get_comment_v2(&comment.id)
        .expect("read server state");
    assert!(
        server_state.resolved,
        "a new resolve intent after reopen must execute instead of replaying the old response"
    );
}

#[test]
fn multi_field_comment_state_retry_preserves_composite_intent() {
    use ion_of_notes::server::{ApiRequest, ApiResponse, Method, RequestTransport};

    struct LoseFirstCompositeState {
        inner: WorkspaceServer,
        lose_next: bool,
    }

    impl RequestTransport for LoseFirstCompositeState {
        fn handle(&mut self, request: &ApiRequest) -> ApiResponse {
            let response = self.inner.handle(request);
            if self.lose_next
                && request.method == Method::Patch
                && request.path.ends_with("/state")
                && request.body.as_deref().is_some_and(|body| {
                    body.contains("\"read\":true") && body.contains("thumbs_up")
                })
                && (200..300).contains(&response.status)
            {
                self.lose_next = false;
                return ApiResponse {
                    status: 503,
                    body: "simulated lost composite state response".into(),
                    request_id: None,
                };
            }
            response
        }
    }

    let mut client = Client::new(LoseFirstCompositeState {
        inner: WorkspaceServer::new(Workspace::seed("multi-field-intent")),
        lose_next: true,
    });
    let comment = client
        .create_comment_v2(&CommentInput {
            parent: ParentDto::Page {
                page_id: "p-home".into(),
            },
            discussion_id: None,
            property_id: None,
            anchor: None,
            rich_text: vec![RichText::text("Composite target")],
            attachments: Vec::new(),
            display_name: None,
        })
        .expect("comment");
    let composite = CommentStateInput {
        read: Some(true),
        reaction: Some(CommentReactionToggle {
            emoji: "thumbs_up".into(),
        }),
        ..CommentStateInput::default()
    };
    assert!(
        client
            .update_comment_state_v2(&comment.id, &composite)
            .is_err()
    );
    client
        .update_comment_state_v2(
            &comment.id,
            &CommentStateInput {
                read: Some(false),
                ..CommentStateInput::default()
            },
        )
        .expect("read false update");
    client
        .update_comment_state_v2(&comment.id, &composite)
        .expect("composite retry must replay");
    let state = client.get_comment_v2(&comment.id).expect("comment state");
    assert_eq!(state.reactions.len(), 1);
    assert!(!state.read);
}

#[test]
fn recovered_upload_cache_keeps_original_content_identity() {
    use ion_of_notes::client::CommentSubmission;
    use ion_of_notes::server::{ApiRequest, ApiResponse, Method, RequestTransport};

    struct LoseSendThenComment {
        inner: WorkspaceServer,
        lose_send: bool,
        lose_comment: bool,
    }

    impl RequestTransport for LoseSendThenComment {
        fn handle(&mut self, request: &ApiRequest) -> ApiResponse {
            let mut response = self.inner.handle(request);
            if self.lose_send
                && request.method == Method::Post
                && request.path.ends_with("/send")
                && (200..300).contains(&response.status)
            {
                self.lose_send = false;
                response.body = response.body.chars().take(24).collect();
            }
            if self.lose_comment
                && request.method == Method::Post
                && request.path == "/api/v2/comments"
                && (200..300).contains(&response.status)
            {
                self.lose_comment = false;
                response.body = response.body.chars().take(24).collect();
            }
            response
        }
    }

    let directory = common::temp_dir("upload-content-identity");
    let attachment = directory.join("attachment.txt");
    let original = b"original upload A bytes".to_vec();
    let changed = b"changed local file B bytes!!".to_vec();
    assert_ne!(original.len(), changed.len());
    std::fs::write(&attachment, &original).unwrap();
    let uploads_path = directory.join("uploads");
    let mut server = WorkspaceServer::new(Workspace::seed("upload-content-identity"));
    server.use_uploads_dir(uploads_path.clone());
    let mut client = Client::new(LoseSendThenComment {
        inner: server,
        lose_send: true,
        lose_comment: true,
    });
    let input = CommentInput {
        parent: ParentDto::Page {
            page_id: "p-home".into(),
        },
        discussion_id: None,
        property_id: None,
        anchor: None,
        rich_text: vec![RichText::text("First attachment comment")],
        attachments: Vec::new(),
        display_name: None,
    };
    let mut first = CommentSubmission::new(input, Some(attachment.clone()));
    assert!(matches!(
        client.submit_comment_submission(&mut first),
        Err(ClientError::Decode(_))
    ));
    std::fs::write(&attachment, &changed).unwrap();
    assert!(matches!(
        client.submit_comment_submission(&mut first),
        Err(ClientError::Decode(_))
    ));
    let original_upload_id = first
        .confirmed_upload
        .as_ref()
        .expect("original upload recovered")
        .id
        .clone();

    let second_input = CommentInput {
        parent: ParentDto::Page {
            page_id: "p-home".into(),
        },
        discussion_id: None,
        property_id: None,
        anchor: None,
        rich_text: vec![RichText::text("Second attachment comment")],
        attachments: Vec::new(),
        display_name: None,
    };
    let mut second = CommentSubmission::new(second_input, Some(attachment.clone()));
    let (comment, upload) = client
        .submit_comment_submission(&mut second)
        .expect("second comment with changed file");
    let second_upload_id = upload.expect("second upload").id;
    assert_ne!(
        second_upload_id, original_upload_id,
        "changed file content must not reuse the original upload record"
    );
    assert!(matches!(
        &comment.attachments[0].file,
        ion_of_notes::model::FileObject::File { url, .. } if url.contains(&second_upload_id)
    ));
    assert_eq!(
        std::fs::read(uploads_path.join(&original_upload_id)).unwrap(),
        original
    );
    assert_eq!(
        std::fs::read(uploads_path.join(&second_upload_id)).unwrap(),
        changed
    );
    let comments = client
        .list_comments_v2(Some("p-home"), None)
        .expect("comments");
    assert_eq!(comments.len(), 2);
    let second_comment = comments
        .iter()
        .find(|candidate| candidate.rich_text[0].plain_text() == "Second attachment comment")
        .expect("second comment");
    assert_eq!(second_comment.attachments.len(), 1);
    let _ = std::fs::remove_dir_all(directory);
}

#[test]
fn replayed_comment_state_returns_current_projection_after_newer_update() {
    use ion_of_notes::server::{ApiRequest, ApiResponse, Method, RequestTransport};

    struct LoseFirstCompositeState {
        inner: WorkspaceServer,
        lose_next: bool,
    }

    impl RequestTransport for LoseFirstCompositeState {
        fn handle(&mut self, request: &ApiRequest) -> ApiResponse {
            let response = self.inner.handle(request);
            if self.lose_next
                && request.method == Method::Patch
                && request.path.ends_with("/state")
                && request.body.as_deref().is_some_and(|body| {
                    body.contains("\"read\":true") && body.contains("thumbs_up")
                })
                && (200..300).contains(&response.status)
            {
                self.lose_next = false;
                return ApiResponse {
                    status: 503,
                    body: "simulated lost composite state response".into(),
                    request_id: None,
                };
            }
            response
        }
    }

    let mut client = Client::new(LoseFirstCompositeState {
        inner: WorkspaceServer::new(Workspace::seed("replayed-current-projection")),
        lose_next: true,
    });
    let comment = client
        .create_comment_v2(&CommentInput {
            parent: ParentDto::Page {
                page_id: "p-home".into(),
            },
            discussion_id: None,
            property_id: None,
            anchor: None,
            rich_text: vec![RichText::text("Projection target")],
            attachments: Vec::new(),
            display_name: None,
        })
        .expect("comment");
    let composite = CommentStateInput {
        read: Some(true),
        reaction: Some(CommentReactionToggle {
            emoji: "thumbs_up".into(),
        }),
        ..CommentStateInput::default()
    };
    assert!(
        client
            .update_comment_state_v2(&comment.id, &composite)
            .is_err()
    );
    let newer = client
        .update_comment_state_v2(
            &comment.id,
            &CommentStateInput {
                read: Some(false),
                ..CommentStateInput::default()
            },
        )
        .expect("read false update");
    assert!(!newer.read);
    let replay = client
        .update_comment_state_v2(&comment.id, &composite)
        .expect("composite retry replays");
    assert!(
        !replay.read,
        "replay must not return the historical read=true projection"
    );
    assert_eq!(replay.reactions.len(), 1);
    let current = client.get_comment_v2(&comment.id).expect("current state");
    assert!(!current.read);
    assert_eq!(current.reactions.len(), 1);
}

#[test]
fn replay_projection_refresh_failure_keeps_pending_intent() {
    use ion_of_notes::server::{ApiRequest, ApiResponse, Method, RequestTransport};

    struct LoseCompositeThenGet {
        inner: WorkspaceServer,
        lose_composite: bool,
        fail_get: bool,
    }

    impl RequestTransport for LoseCompositeThenGet {
        fn handle(&mut self, request: &ApiRequest) -> ApiResponse {
            let is_composite = request.method == Method::Patch
                && request.path.ends_with("/state")
                && request.body.as_deref().is_some_and(|body| {
                    body.contains("\"read\":true") && body.contains("thumbs_up")
                });
            let is_comment_get = request.method == Method::Get
                && request.path.starts_with("/api/v2/comments/")
                && !request.path.ends_with("/state");
            if self.fail_get && is_comment_get {
                self.fail_get = false;
                return ApiResponse {
                    status: 503,
                    body: "simulated projection refresh outage".into(),
                    request_id: None,
                };
            }
            let response = self.inner.handle(request);
            if self.lose_composite && is_composite && (200..300).contains(&response.status) {
                self.lose_composite = false;
                self.fail_get = true;
                return ApiResponse {
                    status: 503,
                    body: "simulated lost composite response".into(),
                    request_id: None,
                };
            }
            response
        }
    }

    let mut client = Client::new(LoseCompositeThenGet {
        inner: WorkspaceServer::new(Workspace::seed("projection-pending-intent")),
        lose_composite: true,
        fail_get: false,
    });
    let comment = client
        .create_comment_v2(&CommentInput {
            parent: ParentDto::Page {
                page_id: "p-home".into(),
            },
            discussion_id: None,
            property_id: None,
            anchor: None,
            rich_text: vec![RichText::text("Projection pending")],
            attachments: Vec::new(),
            display_name: None,
        })
        .expect("comment");
    let composite = CommentStateInput {
        read: Some(true),
        reaction: Some(CommentReactionToggle {
            emoji: "thumbs_up".into(),
        }),
        ..CommentStateInput::default()
    };
    assert!(
        client
            .update_comment_state_v2(&comment.id, &composite)
            .is_err()
    );
    client
        .update_comment_state_v2(
            &comment.id,
            &CommentStateInput {
                read: Some(false),
                ..CommentStateInput::default()
            },
        )
        .expect("newer read update");
    assert!(
        client
            .update_comment_state_v2(&comment.id, &composite)
            .is_err(),
        "failed projection refresh must be an error"
    );
    assert!(
        client.pending_mutation_stats().entries >= 1,
        "the composite intent must stay pending while its projection is stale"
    );
    let replay = client
        .update_comment_state_v2(&comment.id, &composite)
        .expect("retry refreshes projection without repeating the mutation");
    assert!(!replay.read);
    assert_eq!(replay.reactions.len(), 1);
    let current = client.get_comment_v2(&comment.id).expect("current state");
    assert!(!current.read);
    assert_eq!(current.reactions.len(), 1);
    assert_eq!(client.pending_mutation_stats().entries, 0);
}

#[test]
fn replayed_comment_creation_never_returns_historical_projection() {
    use ion_of_notes::server::{ApiRequest, ApiResponse, Method, RequestTransport};

    struct LoseCreateThenGet {
        inner: WorkspaceServer,
        lose_create: bool,
        fail_get: bool,
    }

    impl RequestTransport for LoseCreateThenGet {
        fn handle(&mut self, request: &ApiRequest) -> ApiResponse {
            let is_comment_get = request.method == Method::Get
                && request.path.starts_with("/api/v2/comments/")
                && !request.path.ends_with("/state");
            if self.fail_get && is_comment_get {
                self.fail_get = false;
                return ApiResponse {
                    status: 503,
                    body: "simulated refresh outage".into(),
                    request_id: None,
                };
            }
            let mut response = self.inner.handle(request);
            if self.lose_create
                && request.method == Method::Post
                && request.path == "/api/v2/comments"
                && (200..300).contains(&response.status)
            {
                self.lose_create = false;
                self.fail_get = true;
                response.body = response.body.chars().take(24).collect();
            }
            response
        }
    }

    let mut client = Client::new(LoseCreateThenGet {
        inner: WorkspaceServer::new(Workspace::seed("historical-create")),
        lose_create: true,
        fail_get: false,
    });
    let input = CommentInput {
        parent: ParentDto::Page {
            page_id: "p-home".into(),
        },
        discussion_id: None,
        property_id: None,
        anchor: None,
        rich_text: vec![RichText::text("Historical create")],
        attachments: Vec::new(),
        display_name: None,
    };
    assert!(client.create_comment_v2(&input).is_err());
    let comment = client
        .list_comments_v2(Some("p-home"), None)
        .expect("comments")
        .into_iter()
        .find(|candidate| candidate.rich_text[0].plain_text() == "Historical create")
        .expect("committed comment");
    let resolved = client
        .update_comment_state_v2(
            &comment.id,
            &CommentStateInput {
                resolved: Some(true),
                ..CommentStateInput::default()
            },
        )
        .expect("resolve after lost response");
    assert!(resolved.resolved);
    assert!(
        client.create_comment_v2(&input).is_err(),
        "refresh outage must not return the historical unresolved DTO"
    );
    let current = client
        .create_comment_v2(&input)
        .expect("retry refreshes the current projection");
    assert_eq!(current.id, comment.id);
    assert!(current.resolved);
    assert_eq!(
        client
            .list_comments_v2(Some("p-home"), None)
            .expect("comments")
            .len(),
        1
    );
}

#[test]
fn protected_attachment_cache_entries_survive_capacity_pressure() {
    use ion_of_notes::server::{ApiRequest, ApiResponse, Method, RequestTransport};

    struct TruncateFirstProtectedComment {
        inner: WorkspaceServer,
        truncate_next: bool,
    }

    impl RequestTransport for TruncateFirstProtectedComment {
        fn handle(&mut self, request: &ApiRequest) -> ApiResponse {
            let mut response = self.inner.handle(request);
            if self.truncate_next
                && request.method == Method::Post
                && request.path == "/api/v2/comments"
                && (200..300).contains(&response.status)
            {
                self.truncate_next = false;
                response.body = response.body.chars().take(24).collect();
            }
            response
        }
    }

    let directory = common::temp_dir("protected-upload-cache");
    let protected_file = directory.join("protected.txt");
    std::fs::write(&protected_file, b"protected attachment").unwrap();
    let mut server = WorkspaceServer::new(Workspace::seed("protected-upload-cache"));
    server.use_uploads_dir(directory.join("uploads"));
    server.configure_rate_limits(100_000, 100_000, Duration::from_secs(60));
    let mut client = Client::new(TruncateFirstProtectedComment {
        inner: server,
        truncate_next: true,
    });
    let mut input = CommentInput {
        parent: ParentDto::Page {
            page_id: "p-home".into(),
        },
        discussion_id: None,
        property_id: None,
        anchor: None,
        rich_text: vec![RichText::text("Protected comment")],
        attachments: Vec::new(),
        display_name: None,
    };
    let (attachment, upload) = ion_of_notes::client::upload_comment_attachment(
        &mut client,
        &protected_file,
        Some("p-home"),
    )
    .expect("protected upload");
    input.attachments.push(attachment);
    assert!(client.create_comment_v2(&input).is_err());
    assert!(client.has_pending_reference(&upload.id));

    for index in 0..256 {
        let path = directory.join(format!("pressure-{index}.txt"));
        std::fs::write(&path, format!("pressure attachment {index}")).unwrap();
        ion_of_notes::client::upload_comment_attachment(&mut client, &path, Some("p-home"))
            .expect("pressure upload");
    }
    input.attachments.clear();
    let (attachment_retry, upload_retry) = ion_of_notes::client::upload_comment_attachment(
        &mut client,
        &protected_file,
        Some("p-home"),
    )
    .expect("protected upload still cached");
    assert_eq!(upload_retry.id, upload.id);
    input.attachments.push(attachment_retry);
    client
        .create_comment_v2(&input)
        .expect("protected comment retry");
    let comments = client
        .list_comments_v2(Some("p-home"), None)
        .expect("comments");
    assert_eq!(
        comments
            .iter()
            .filter(|comment| comment
                .rich_text
                .iter()
                .any(|text| text.plain_text() == "Protected comment"))
            .count(),
        1
    );
    let _ = std::fs::remove_dir_all(directory);
}

#[test]
fn reconstructed_client_resumes_submission_and_releases_intermediate_intents() {
    use ion_of_notes::client::CommentSubmission;
    use ion_of_notes::server::{ApiRequest, ApiResponse, Method, RequestTransport};
    use std::time::Duration;

    struct LoseFirstSend {
        inner: WorkspaceServer,
        lose_next: bool,
    }

    impl RequestTransport for LoseFirstSend {
        fn handle(&mut self, request: &ApiRequest) -> ApiResponse {
            let mut response = self.inner.handle(request);
            if self.lose_next
                && request.method == Method::Post
                && request.path.ends_with("/send")
                && (200..300).contains(&response.status)
            {
                self.lose_next = false;
                response.body = response.body.chars().take(24).collect();
            }
            response
        }
    }

    for limited in [false, true] {
        let directory = common::temp_dir(&format!("reconstructed-submission-{limited}"));
        let attachment = directory.join("attachment.txt");
        std::fs::write(&attachment, format!("reconstructed bytes {limited}")).unwrap();
        let mut server = WorkspaceServer::new(Workspace::seed("reconstructed-submission"));
        server.use_uploads_dir(directory.join("uploads"));
        let mut client = Client::new(LoseFirstSend {
            inner: server,
            lose_next: true,
        });
        if limited {
            client.configure_pending_mutations(1, 4096, Duration::from_secs(60));
        }
        let input = CommentInput {
            parent: ParentDto::Page {
                page_id: "p-home".into(),
            },
            discussion_id: None,
            property_id: None,
            anchor: None,
            rich_text: vec![RichText::text("Reconstructed comment")],
            attachments: Vec::new(),
            display_name: None,
        };
        let mut submission = CommentSubmission::new(input, Some(attachment));
        assert!(matches!(
            client.submit_comment_submission(&mut submission),
            Err(ClientError::Decode(_))
        ));
        assert!(
            submission.created_upload.is_some(),
            "intermediate upload id must survive the failed transition"
        );
        assert_ne!(
            submission.state,
            ion_of_notes::client::CommentSubmissionState::Prepared
        );
        if limited {
            assert_eq!(client.pending_mutation_stats().entries, 1);
        }
        let transport = client.into_inner();
        let mut reconstructed = Client::new(LoseFirstSend {
            inner: transport.inner,
            lose_next: false,
        });
        let (comment, upload) = reconstructed
            .submit_comment_submission(&mut submission)
            .expect("reconstructed client resumes submission");
        assert_eq!(comment.rich_text[0].plain_text(), "Reconstructed comment");
        assert_eq!(
            upload.expect("upload").id,
            submission.created_upload.unwrap().id
        );
        let uploads = reconstructed.list_file_uploads_v2().expect("uploads");
        assert_eq!(uploads.len(), 1, "reconstruction must not duplicate upload");
        assert_eq!(
            reconstructed.pending_mutation_stats().entries,
            0,
            "reconciled intermediate upload intent must be released"
        );
        let _ = std::fs::remove_dir_all(directory);
    }
}

#[test]
fn reconstructed_client_reuses_upload_creation_identity_after_lost_response() {
    use ion_of_notes::client::CommentSubmission;
    use ion_of_notes::server::{ApiRequest, ApiResponse, Method, RequestTransport};

    struct TruncateFirstUploadCreate {
        inner: WorkspaceServer,
        truncate_next: bool,
    }

    impl RequestTransport for TruncateFirstUploadCreate {
        fn handle(&mut self, request: &ApiRequest) -> ApiResponse {
            let mut response = self.inner.handle(request);
            if self.truncate_next
                && request.method == Method::Post
                && request.path == "/api/v2/file_uploads"
                && (200..300).contains(&response.status)
            {
                self.truncate_next = false;
                response.body = response.body.chars().take(24).collect();
            }
            response
        }
    }

    let directory = common::temp_dir("upload-create-identity");
    let attachment = directory.join("attachment.txt");
    std::fs::write(&attachment, b"upload create bytes").unwrap();
    let mut server = WorkspaceServer::new(Workspace::seed("upload-create-identity"));
    server.use_uploads_dir(directory.join("uploads"));
    let mut client = Client::new(TruncateFirstUploadCreate {
        inner: server,
        truncate_next: true,
    });
    let input = CommentInput {
        parent: ParentDto::Page {
            page_id: "p-home".into(),
        },
        discussion_id: None,
        property_id: None,
        anchor: None,
        rich_text: vec![RichText::text("Create identity comment")],
        attachments: Vec::new(),
        display_name: None,
    };
    let mut submission = CommentSubmission::new(input, Some(attachment));
    assert!(matches!(
        client.submit_comment_submission(&mut submission),
        Err(ClientError::Decode(_))
    ));
    assert!(
        submission.created_upload.is_none(),
        "the lost create response cannot expose the upload id yet"
    );
    let transport = client.into_inner();
    let mut reconstructed = Client::new(TruncateFirstUploadCreate {
        inner: transport.inner,
        truncate_next: false,
    });
    let (comment, upload) = reconstructed
        .submit_comment_submission(&mut submission)
        .expect("reconstructed client reuses the creation operation id");
    assert_eq!(comment.rich_text[0].plain_text(), "Create identity comment");
    assert!(upload.is_some());
    let uploads = reconstructed.list_file_uploads_v2().expect("uploads");
    assert_eq!(
        uploads.len(),
        1,
        "lost upload creation response must not create a second upload"
    );
    let comments = reconstructed
        .list_comments_v2(Some("p-home"), None)
        .expect("comments");
    assert_eq!(comments.len(), 1);
    let _ = std::fs::remove_dir_all(directory);
}

#[test]
fn attachment_change_after_accepted_send_reconciles_original_intent() {
    use ion_of_notes::client::CommentSubmission;
    use ion_of_notes::server::{ApiRequest, ApiResponse, Method, RequestTransport};

    struct TruncateFirstSend {
        inner: WorkspaceServer,
        truncate_next: bool,
    }

    impl RequestTransport for TruncateFirstSend {
        fn handle(&mut self, request: &ApiRequest) -> ApiResponse {
            let mut response = self.inner.handle(request);
            if self.truncate_next
                && request.method == Method::Post
                && request.path.ends_with("/send")
                && (200..300).contains(&response.status)
            {
                self.truncate_next = false;
                response.body = response.body.chars().take(24).collect();
            }
            response
        }
    }

    let directory = common::temp_dir("attachment-changed-after-send");
    let attachment = directory.join("attachment.txt");
    std::fs::write(&attachment, b"original attachment bytes").unwrap();
    let mut server = WorkspaceServer::new(Workspace::seed("attachment-changed-after-send"));
    server.use_uploads_dir(directory.join("uploads"));
    let mut client = Client::new(TruncateFirstSend {
        inner: server,
        truncate_next: true,
    });
    let input = CommentInput {
        parent: ParentDto::Page {
            page_id: "p-home".into(),
        },
        discussion_id: None,
        property_id: None,
        anchor: None,
        rich_text: vec![RichText::text("Original attachment comment")],
        attachments: Vec::new(),
        display_name: None,
    };
    let mut submission = CommentSubmission::new(input, Some(attachment.clone()));
    assert!(matches!(
        client.submit_comment_submission(&mut submission),
        Err(ClientError::Decode(_))
    ));
    std::fs::write(&attachment, b"changed attachment bytes after send").unwrap();
    client.configure_pending_mutations(1, 4096, std::time::Duration::from_secs(60));
    assert_eq!(client.pending_mutation_stats().entries, 1);
    let (comment, upload) = client
        .submit_comment_submission(&mut submission)
        .expect("changed local file must not block recovery of accepted bytes");
    assert_eq!(
        comment.rich_text[0].plain_text(),
        "Original attachment comment"
    );
    assert!(upload.is_some());
    assert_eq!(
        client.pending_mutation_stats().entries,
        0,
        "the original send intent must be reconciled by its stored identity"
    );
    let uploads = client.list_file_uploads_v2().expect("uploads");
    assert_eq!(uploads.len(), 1);
    let comments = client
        .list_comments_v2(Some("p-home"), None)
        .expect("comments");
    assert_eq!(comments.len(), 1);
    let _ = std::fs::remove_dir_all(directory);
}

#[test]
fn confirmed_comment_retry_does_not_complete_upload_again() {
    use ion_of_notes::client::CommentSubmission;
    use ion_of_notes::server::{ApiRequest, ApiResponse, Method, RequestTransport};

    struct TruncateFirstCommentOnly {
        inner: WorkspaceServer,
        truncate_next: bool,
    }

    impl RequestTransport for TruncateFirstCommentOnly {
        fn handle(&mut self, request: &ApiRequest) -> ApiResponse {
            let mut response = self.inner.handle(request);
            if self.truncate_next
                && request.method == Method::Post
                && request.path == "/api/v2/comments"
                && (200..300).contains(&response.status)
            {
                self.truncate_next = false;
                response.body = response.body.chars().take(24).collect();
            }
            response
        }
    }

    let directory = common::temp_dir("idempotent-upload-complete");
    let attachment = directory.join("attachment.txt");
    std::fs::write(&attachment, b"already completed upload").unwrap();
    let mut server = WorkspaceServer::new(Workspace::seed("idempotent-upload-complete"));
    server.use_uploads_dir(directory.join("uploads"));
    let mut client = Client::new(TruncateFirstCommentOnly {
        inner: server,
        truncate_next: true,
    });
    let input = CommentInput {
        parent: ParentDto::Page {
            page_id: "p-home".into(),
        },
        discussion_id: None,
        property_id: None,
        anchor: None,
        rich_text: vec![RichText::text("Completed upload retry")],
        attachments: Vec::new(),
        display_name: None,
    };
    let mut submission = CommentSubmission::new(input, Some(attachment));
    assert!(matches!(
        client.submit_comment_submission(&mut submission),
        Err(ClientError::Decode(_))
    ));
    let version_before = client.workspace_v2().expect("workspace").version;
    client
        .submit_comment_submission(&mut submission)
        .expect("comment retry");
    let version_after = client.workspace_v2().expect("workspace").version;
    assert_eq!(
        version_before, version_after,
        "confirmed comment retry must not complete the upload or bump the workspace revision"
    );
    let upload = submission.confirmed_upload.expect("confirmed upload");
    let upload_version_before = client.workspace_v2().expect("workspace").version;
    let repeated = client
        .complete_file_upload_v2(&upload.id)
        .expect("repeated complete is idempotent");
    assert!(repeated.completed);
    let upload_version_after = client.workspace_v2().expect("workspace").version;
    assert_eq!(
        upload_version_before, upload_version_after,
        "repeated upload completion must not produce a new revision"
    );
    let comments = client
        .list_comments_v2(Some("p-home"), None)
        .expect("comments");
    assert_eq!(comments.len(), 1);
    let uploads = client.list_file_uploads_v2().expect("uploads");
    assert_eq!(uploads.len(), 1);
    let _ = std::fs::remove_dir_all(directory);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn websocket_uses_the_shared_failover_endpoint_pool() {
    let workspace = Workspace::seed("failover-websocket");
    let (base_b, handle_b) = start_server(WorkspaceServer::new(workspace)).await;
    let dead = "http://127.0.0.1:1".to_string();
    let remote = RemoteApi::connect_endpoints(&[dead, base_b.clone()], "owner-token")
        .expect("multi-endpoint websocket connect");
    let client = Client::with_token(DesktopApi::Remote(remote.clone()), "owner-token");
    let mut realtime = client.subscribe_realtime().expect("realtime");
    let ready = tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            if let Ok(ServerMessage::Ready { .. }) = realtime.recv().await {
                break true;
            }
        }
    })
    .await
    .unwrap_or(false);
    assert!(
        ready,
        "websocket did not become ready through the failover pool"
    );
    assert_eq!(remote.base_url(), base_b);
    handle_b.abort();
}

#[test]
fn checked_session_restore_distinguishes_absence_from_corruption() {
    use ion_of_notes::remote::read_session_at;

    let path = common::temp_path("malformed-session", "json");
    let url = "http://127.0.0.1:8787";
    assert_eq!(read_session_at(&path, url).unwrap(), None);
    std::fs::write(&path, b"invalid session document").unwrap();
    let result = read_session_at(&path, url);
    common::remove(&path);
    assert_eq!(result.unwrap_err().kind(), std::io::ErrorKind::InvalidData);
}

#[test]
fn remembered_session_debug_redacts_the_credential() {
    let session = RemoteSession {
        base_url: "http://127.0.0.1:8787".into(),
        email: "person@example.com".into(),
        token: "test-value-that-must-not-appear-in-debug".into(),
        failover_urls: Vec::new(),
        last_good_url: None,
    };
    assert!(!format!("{session:?}").contains(&session.token));
}

#[cfg(feature = "desktop")]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn desktop_server_settings_show_failover_guidance_and_active_node() {
    fn visible(output: &egui::FullOutput, label: &str) -> bool {
        fn shows(shape: &egui::Shape, label: &str) -> bool {
            match shape {
                egui::Shape::Vec(shapes) => shapes.iter().any(|shape| shows(shape, label)),
                egui::Shape::Text(text) => text.galley.text() == label,
                _ => false,
            }
        }
        output.shapes.iter().any(|shape| shows(&shape.shape, label))
    }

    let workspace = Workspace::seed("failover-settings");
    let (base, server) = start_server(WorkspaceServer::new(workspace.clone())).await;
    let dead = "http://127.0.0.1:1".to_string();
    let endpoints = format!("{dead}, {base}");
    let expected_active = format!("{}: {base}", ion_of_notes::i18n::ui_text("Active node"));
    let expected_status =
        ion_of_notes::i18n::t_arg("server_status_connected_failover", "endpoint", &base)
            .replace("%{count}", "2");
    let result = tokio::task::spawn_blocking(move || {
        let ctx = egui::Context::default();
        let creation = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut frame = eframe::Frame::_new_kittest();
        let client = Client::new(DesktopApi::Local(Box::new(WorkspaceServer::new(
            workspace.clone(),
        ))));
        let mut desktop = ion_of_notes::ui::IonOfNotesApp::with_client(
            &creation,
            None,
            client,
            workspace,
        );
        desktop.open_server_login(endpoints.clone());
        desktop.connect_server_with_token(endpoints, "owner-token".into());
        let deadline = std::time::Instant::now() + Duration::from_secs(4);
        while std::time::Instant::now() < deadline {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1120.0, 900.0),
                    )),
                    ..Default::default()
                },
                |ui| eframe::App::ui(&mut desktop, ui, &mut frame),
            );
            output.textures_delta.clear();
            if visible(&output, &expected_active)
                && visible(&output, "Failover ready: multiple endpoints configured.")
                && visible(
                    &output,
                    "Add comma-separated URLs for failover. The client tries them in order and remembers the last reachable node.",
                )
            {
                return visible(&output, &expected_status);
            }
            std::thread::yield_now();
        }
        false
    })
    .await;
    server.abort();
    assert!(
        result.unwrap_or(false),
        "server settings did not show active node, failover guidance and status"
    );
}

#[cfg(feature = "desktop")]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn opening_desktop_search_does_not_wait_for_the_remote_member_directory() {
    use axum::{extract::Request, middleware::Next};
    use std::sync::Arc;
    use tokio::sync::{Notify, oneshot};

    let started = Arc::new(Notify::new());
    let release = Arc::new(Notify::new());
    let middleware_started = Arc::clone(&started);
    let middleware_release = Arc::clone(&release);
    let workspace = Workspace::seed("Delayed roster");
    let app = router(WorkspaceServer::new(workspace.clone())).layer(axum::middleware::from_fn(
        move |request: Request, next: Next| {
            let started = Arc::clone(&middleware_started);
            let release = Arc::clone(&middleware_release);
            async move {
                if request.uri().path() == "/api/members" {
                    started.notify_one();
                    release.notified().await;
                }
                next.run(request).await
            }
        },
    ));
    let (base, server) = start_router(app).await;
    let (returned, frame_complete) = oneshot::channel();
    let desktop = tokio::task::spawn_blocking(move || {
        let ctx = egui::Context::default();
        let creation = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut frame = eframe::Frame::_new_kittest();
        let mut desktop = ion_of_notes::ui::IonOfNotesApp::with_client(
            &creation,
            None,
            remote_client(&base),
            workspace,
        );
        let shortcut = egui::Modifiers {
            ctrl: true,
            command: true,
            ..Default::default()
        };
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(960.0, 640.0),
                )),
                events: vec![
                    egui::Event::PointerMoved(egui::pos2(400.0, 40.0)),
                    egui::Event::ModifiersChanged(shortcut),
                    egui::Event::Key {
                        key: egui::Key::K,
                        physical_key: None,
                        pressed: true,
                        repeat: false,
                        modifiers: shortcut,
                    },
                ],
                ..Default::default()
            },
            |ui| eframe::App::ui(&mut desktop, ui, &mut frame),
        );
        output.textures_delta.clear();
        let _ = returned.send(());
    });

    let requested = tokio::time::timeout(Duration::from_secs(5), started.notified()).await;
    let completed = tokio::time::timeout(Duration::from_millis(750), frame_complete).await;
    release.notify_one();
    desktop.await.unwrap();
    server.abort();
    assert!(
        requested.is_ok(),
        "opening search did not fetch the directory"
    );
    assert!(
        completed.is_ok(),
        "opening search blocked on the server response"
    );
}

#[cfg(feature = "desktop")]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_explicit_connection_supersedes_a_connection_still_in_flight() {
    use axum::{extract::Request, middleware::Next};
    use std::sync::{Arc, mpsc};
    use std::time::Instant;
    use tokio::sync::Notify;

    fn shows(shape: &egui::Shape, label: &str) -> bool {
        match shape {
            egui::Shape::Vec(shapes) => shapes.iter().any(|shape| shows(shape, label)),
            egui::Shape::Text(text) => text.galley.text() == label,
            _ => false,
        }
    }

    let (started, waiting) = mpsc::channel();
    let release = Arc::new(Notify::new());
    let old_release = Arc::clone(&release);
    let mut old = Workspace::seed("Old endpoint");
    old.page_mut("p-home").unwrap().title = "Old endpoint page".into();
    let old_router = router(WorkspaceServer::new(old)).layer(axum::middleware::from_fn(
        move |request: Request, next: Next| {
            let started = started.clone();
            let release = Arc::clone(&old_release);
            async move {
                if request.uri().path() == "/api/workspace" {
                    let _ = started.send(());
                    release.notified().await;
                }
                next.run(request).await
            }
        },
    ));
    let (old_url, old_server) = start_router(old_router).await;
    let mut new = Workspace::seed("New endpoint");
    new.page_mut("p-home").unwrap().title = "New endpoint page".into();
    new.settings.landing_page = Some("p-home".into());
    let (new_url, new_server) = start_server(WorkspaceServer::new(new)).await;

    let desktop = tokio::task::spawn_blocking(move || {
        let ctx = egui::Context::default();
        let creation = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut frame = eframe::Frame::_new_kittest();
        let workspace = Workspace::seed("Local");
        let client = Client::new(DesktopApi::Local(Box::new(WorkspaceServer::new(
            workspace.clone(),
        ))));
        let mut desktop = ion_of_notes::ui::IonOfNotesApp::with_client(
            &creation,
            Some(Default::default()),
            client,
            workspace,
        );
        desktop.connect_server_with_token(old_url, "owner-token".into());
        waiting.recv_timeout(Duration::from_secs(5)).unwrap();
        desktop.connect_server_with_token(new_url, "owner-token".into());

        let deadline = Instant::now() + Duration::from_secs(3);
        while Instant::now() < deadline {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(960.0, 640.0),
                    )),
                    ..Default::default()
                },
                |ui| eframe::App::ui(&mut desktop, ui, &mut frame),
            );
            output.textures_delta.clear();
            if output
                .shapes
                .iter()
                .any(|shape| shows(&shape.shape, "New endpoint page"))
            {
                return true;
            }
            std::thread::yield_now();
        }
        false
    });
    let result = desktop.await;
    release.notify_waiters();
    old_server.abort();
    new_server.abort();
    assert!(
        result.unwrap(),
        "the earlier request blocked the newer connection"
    );
}

#[cfg(feature = "desktop")]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn directory_failure_is_distinct_from_an_empty_successful_retry() {
    use axum::{extract::Request, http::StatusCode, middleware::Next, response::IntoResponse};
    use egui::accesskit::{Action, ActionRequest, TreeId};
    use ion_of_notes::server::Envelope;
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };
    use std::time::Instant;

    let requests = Arc::new(AtomicUsize::new(0));
    let workspace = Workspace::seed("Directory retry");
    let app = router(WorkspaceServer::new(workspace.clone())).layer(axum::middleware::from_fn(
        move |request: Request, next: Next| {
            let requests = Arc::clone(&requests);
            async move {
                if request.uri().path() != "/api/members" {
                    return next.run(request).await;
                }
                if requests.fetch_add(1, Ordering::SeqCst) == 0 {
                    return (StatusCode::SERVICE_UNAVAILABLE, "directory unavailable")
                        .into_response();
                }
                axum::Json(Envelope::ok(Vec::<ion_of_notes::collab::Member>::new())).into_response()
            }
        },
    ));
    let (base, server) = start_router(app).await;
    let result = tokio::task::spawn_blocking(move || {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let creation = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut frame = eframe::Frame::_new_kittest();
        let mut desktop = ion_of_notes::ui::IonOfNotesApp::with_client(
            &creation,
            None,
            remote_client(&base),
            workspace,
        );
        let mut render = |events| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(960.0, 640.0),
                    )),
                    events,
                    ..Default::default()
                },
                |ui| eframe::App::ui(&mut desktop, ui, &mut frame),
            );
            output.textures_delta.clear();
            output.platform_output.accesskit_update
        };
        let shortcut = egui::Modifiers {
            ctrl: true,
            command: true,
            ..Default::default()
        };
        render(vec![
            egui::Event::PointerMoved(egui::pos2(400.0, 40.0)),
            egui::Event::ModifiersChanged(shortcut),
            egui::Event::Key {
                key: egui::Key::K,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: shortcut,
            },
        ]);
        let deadline = Instant::now() + Duration::from_secs(3);
        let retry = loop {
            if let Some(update) = render(vec![])
                && let Some((id, _)) = update
                    .nodes
                    .iter()
                    .find(|(_, node)| node.label() == Some("Retry directory"))
            {
                break *id;
            }
            assert!(
                Instant::now() < deadline,
                "failed directory had no retry action"
            );
            std::thread::yield_now();
        };
        render(vec![egui::Event::AccessKitActionRequest(ActionRequest {
            action: Action::Click,
            target_tree: TreeId::ROOT,
            target_node: retry,
            data: None,
        })]);
        let deadline = Instant::now() + Duration::from_secs(3);
        loop {
            if render(vec![]).is_some_and(|update| {
                update.nodes.iter().any(|(_, node)| {
                    node.label() == Some("No workspace members.")
                        || node.value() == Some("No workspace members.")
                })
            }) {
                return;
            }
            assert!(
                Instant::now() < deadline,
                "retry did not show the successful empty directory"
            );
            std::thread::yield_now();
        }
    })
    .await;
    server.abort();
    result.unwrap();
}

#[cfg(feature = "desktop")]
#[derive(Clone, Copy, PartialEq, Eq)]
enum DepartureClockCase {
    Normal,
    NearDeadline,
    PastDeadline,
}

#[cfg(feature = "desktop")]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn closing_during_a_remote_write_saves_the_newer_edit() {
    departing_during_a_remote_write(false, DepartureClockCase::Normal).await;
}

#[cfg(feature = "desktop")]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn disconnecting_during_a_remote_write_saves_the_newer_edit() {
    departing_during_a_remote_write(true, DepartureClockCase::Normal).await;
}

#[cfg(feature = "desktop")]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn remote_close_acknowledged_just_before_deadline_completes() {
    departing_during_a_remote_write(false, DepartureClockCase::NearDeadline).await;
}

#[cfg(feature = "desktop")]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn remote_close_acknowledged_after_deadline_reports_pending_reason() {
    departing_during_a_remote_write(false, DepartureClockCase::PastDeadline).await;
}

#[cfg(feature = "desktop")]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn closing_during_a_remote_write_saves_the_newer_edit_repeatedly() {
    for _ in 0..5 {
        departing_during_a_remote_write(false, DepartureClockCase::Normal).await;
    }
}

#[cfg(feature = "desktop")]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn disconnecting_during_a_remote_write_saves_the_newer_edit_repeatedly() {
    for _ in 0..5 {
        departing_during_a_remote_write(true, DepartureClockCase::Normal).await;
    }
}

#[cfg(feature = "desktop")]
async fn departing_during_a_remote_write(disconnect: bool, clock_case: DepartureClockCase) {
    use axum::{extract::Request, http::Method, middleware::Next, response::IntoResponse};
    use std::sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    };
    use std::time::Instant;
    use tokio::sync::Notify;

    let entered = Arc::new(AtomicBool::new(false));
    let release = Arc::new(Notify::new());
    let gate_entered = Arc::clone(&entered);
    let gate_release = Arc::clone(&release);
    let mut workspace = Workspace::seed("Remote close");
    workspace.settings.landing_page = Some("p-home".into());
    workspace.page_mut("p-home").unwrap().title = "Remote close title".into();
    // The initial REST snapshot has a different title from the synchronized
    // document. Waiting for the displayed title makes the write test start
    // after CRDT bootstrap, even when the HTTP and WebSocket workers race.
    let mut initial = workspace.clone();
    initial.page_mut("p-home").unwrap().title = "Preparing remote page".into();
    let initial = Arc::new(initial);
    let app = router(WorkspaceServer::new(workspace.clone())).layer(axum::middleware::from_fn(
        move |request: Request, next: Next| {
            let entered = Arc::clone(&gate_entered);
            let release = Arc::clone(&gate_release);
            let initial = Arc::clone(&initial);
            async move {
                let path = request.uri().path();
                if path == "/api/workspace" && request.method() == Method::GET {
                    return axum::Json(ion_of_notes::server::Envelope::ok(initial)).into_response();
                }
                let is_edit = path == "/api/v2/crdt/update"
                    || (path == "/api/pages/p-home" || path == "/api/v2/pages/p-home")
                        && request.method() == Method::PATCH;
                if is_edit && !entered.swap(true, Ordering::SeqCst) {
                    release.notified().await;
                }
                next.run(request).await
            }
        },
    ));
    let (base, server) = start_router(app).await;
    let finished_base = base.clone();
    let profile = common::temp_dir("remote-departure");
    let workspace_path = profile.join("workspace.json");
    let collab_path = profile.join("collab.json");
    let test_release = Arc::clone(&release);
    let desktop = tokio::task::spawn_blocking(move || {
        let ctx = egui::Context::default();
        let creation = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut frame = eframe::Frame::_new_kittest();
        let mut desktop = ion_of_notes::ui::IonOfNotesApp::with_desktop_session(
            &creation,
            None,
            ion_of_notes::app::desktop_session::DesktopSession::new(workspace_path, collab_path),
        );
        desktop.connect_server_with_token(base, "owner-token".into());
        let time = std::cell::Cell::new(0.0);
        {
            let mut render = render_remote_frame(&ctx, &mut frame, &time);
            let deadline = Instant::now() + Duration::from_secs(5);
            while !frame_shows(&render(&mut desktop, vec![], false), "Remote close title") {
                assert!(
                    Instant::now() < deadline,
                    "the remote workspace did not open"
                );
                std::thread::yield_now();
            }
            let initial = render(&mut desktop, vec![], false);
            let (_, position) = initial
                .shapes
                .iter()
                .filter_map(|shape| title_center(&shape.shape, "Remote close title"))
                .max_by(|a, b| a.0.total_cmp(&b.0))
                .expect("visible title");
            for pressed in [true, false] {
                render(
                    &mut desktop,
                    vec![
                        egui::Event::PointerMoved(position),
                        egui::Event::PointerButton {
                            pos: position,
                            button: egui::PointerButton::Primary,
                            pressed,
                            modifiers: egui::Modifiers::NONE,
                        },
                    ],
                    false,
                );
            }
            render(
                &mut desktop,
                vec![
                    egui::Event::Key {
                        key: egui::Key::End,
                        physical_key: None,
                        pressed: true,
                        repeat: false,
                        modifiers: egui::Modifiers::NONE,
                    },
                    egui::Event::Text(" first".into()),
                ],
                false,
            );
            // Advance simulated application time explicitly to pass the typing
            // debounce, then stop advancing it while waiting on real network
            // work so frame speed cannot trip the departure deadline.
            time.set(time.get() + 5.0);
            let deadline = Instant::now() + Duration::from_secs(4);
            while !entered.load(Ordering::SeqCst) {
                render(&mut desktop, vec![], false);
                assert!(Instant::now() < deadline, "the first edit was never sent");
                std::thread::yield_now();
            }

            let changed = render(
                &mut desktop,
                vec![egui::Event::Text(" second".into())],
                false,
            );
            assert!(changed.shapes.iter().any(|shape| {
                title_center(&shape.shape, "Remote close title first second").is_some()
            }));
        }
        if disconnect {
            desktop.request_server_disconnect();
            let mut render = render_remote_frame(&ctx, &mut frame, &time);
            let before = render(&mut desktop, vec![], false);
            assert!(frame_shows(&before, "Saving before changing connection…"));
            assert!(
                !before.viewport_output[&egui::ViewportId::ROOT]
                    .commands
                    .contains(&egui::ViewportCommand::Close)
            );
            assert!(
                desktop.pending_departure_reason().is_some(),
                "disconnect while a write is pending must expose its pending reason"
            );
            test_release.notify_one();
            let deadline = Instant::now() + Duration::from_secs(5);
            loop {
                let output = render(&mut desktop, vec![], false);
                if frame_shows(&output, "Home") {
                    assert_eq!(desktop.pending_departure_reason(), None);
                    return;
                }
                assert!(
                    Instant::now() < deadline,
                    "disconnect did not install the local workspace; pending reason: {:?}",
                    desktop.pending_departure_reason()
                );
                std::thread::yield_now();
            }
        }

        let mut render = render_remote_frame(&ctx, &mut frame, &time);
        let closing = render(&mut desktop, vec![], true);
        let commands = &closing.viewport_output[&egui::ViewportId::ROOT].commands;
        assert!(commands.contains(&egui::ViewportCommand::CancelClose));
        assert!(!commands.contains(&egui::ViewportCommand::Close));
        match clock_case {
            DepartureClockCase::PastDeadline => {
                assert!(
                    desktop.pending_departure_reason().is_some(),
                    "close while a write is pending must expose its pending reason"
                );
                // Time is controlled by the test: advance only the simulated
                // application clock while the network gate stays closed.
                time.set(time.get() + 31.0);
                let failed = render(&mut desktop, vec![], false);
                let labels = frame_texts(&failed);
                assert!(
                    frame_shows(&failed, "Could not finish saving."),
                    "acknowledgement after the departure deadline must enter failure state; \
                     pending reason: {:?}, labels: {labels:?}",
                    desktop.pending_departure_reason()
                );
                let reason = desktop.pending_departure_reason();
                assert!(
                    reason.is_some(),
                    "failed departure must retain the last pending reason for diagnostics"
                );
                // Release the real request so content still reaches the server;
                // the departure remains failed and does not silently close.
                test_release.notify_one();
                return;
            }
            DepartureClockCase::NearDeadline => {
                assert!(
                    desktop.pending_departure_reason().is_some(),
                    "close while a write is pending must expose its pending reason"
                );
                time.set(time.get() + 29.0);
                let pending = render(&mut desktop, vec![], false);
                assert!(!frame_shows(&pending, "Could not finish saving."));
                assert!(
                    desktop.pending_departure_reason().is_some(),
                    "acknowledgement just before the deadline must still be pending"
                );
            }
            DepartureClockCase::Normal => {}
        }
        test_release.notify_one();

        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let output = render(&mut desktop, vec![], false);
            if output.viewport_output[&egui::ViewportId::ROOT]
                .commands
                .contains(&egui::ViewportCommand::Close)
            {
                return;
            }
            assert!(
                Instant::now() < deadline,
                "close never received both acknowledgments; pending reason: {:?}",
                desktop.pending_departure_reason()
            );
            std::thread::yield_now();
        }
    })
    .await;
    release.notify_waiters();
    let expected = if clock_case == DepartureClockCase::PastDeadline {
        "Remote close title first"
    } else {
        "Remote close title first second"
    };
    let observed = tokio::task::spawn_blocking(move || {
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        loop {
            if let Ok(page) = remote_client(&finished_base).get_page("p-home")
                && page.title == expected
            {
                return page.title.clone();
            }
            assert!(
                std::time::Instant::now() < deadline,
                "expected server title {expected:?} was not persisted"
            );
            std::thread::sleep(Duration::from_millis(10));
        }
    })
    .await;
    server.abort();
    for name in ["workspace.json", "collab.json", "workspaces.json"] {
        common::remove(&profile.join(name));
    }
    let _ = std::fs::remove_dir_all(&profile);
    desktop.unwrap();
    assert_eq!(observed.unwrap(), expected);
}

#[cfg(feature = "desktop")]
fn render_remote_frame<'a>(
    ctx: &'a egui::Context,
    frame: &'a mut eframe::Frame,
    time: &'a std::cell::Cell<f64>,
) -> impl FnMut(&mut ion_of_notes::ui::IonOfNotesApp, Vec<egui::Event>, bool) -> egui::FullOutput + 'a
{
    render_remote_frame_sized(ctx, frame, time, egui::vec2(1060.0, 700.0))
}

#[cfg(feature = "desktop")]
fn render_remote_frame_sized<'a>(
    ctx: &'a egui::Context,
    frame: &'a mut eframe::Frame,
    time: &'a std::cell::Cell<f64>,
    size: egui::Vec2,
) -> impl FnMut(&mut ion_of_notes::ui::IonOfNotesApp, Vec<egui::Event>, bool) -> egui::FullOutput + 'a
{
    move |desktop, events, close| {
        // Simulated application time is controlled explicitly by the test;
        // rendering a frame must not advance timers while real network work
        // is still pending (spec 491).
        let mut input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
            time: Some(time.get()),
            events,
            ..Default::default()
        };
        if close {
            input
                .viewports
                .get_mut(&egui::ViewportId::ROOT)
                .unwrap()
                .events
                .push(egui::ViewportEvent::Close);
        }
        let mut output = ctx.run_ui(input, |ui| eframe::App::ui(desktop, ui, frame));
        output.textures_delta.clear();
        output
    }
}

#[cfg(feature = "desktop")]
type RemoteRender<'a> = dyn FnMut(&mut ion_of_notes::ui::IonOfNotesApp, Vec<egui::Event>, bool) -> egui::FullOutput
    + 'a;

#[cfg(feature = "desktop")]
fn click_desktop(
    render: &mut RemoteRender<'_>,
    desktop: &mut ion_of_notes::ui::IonOfNotesApp,
    label: &str,
) {
    let screen = render(desktop, vec![], false);
    let (_, target) = screen
        .shapes
        .iter()
        .find_map(|shape| title_center(&shape.shape, label))
        .unwrap_or_else(|| panic!("missing {label}: {:?}", frame_texts(&screen)));
    for pressed in [true, false] {
        render(
            desktop,
            vec![
                egui::Event::PointerMoved(target),
                egui::Event::PointerButton {
                    pos: target,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            false,
        );
    }
}

#[cfg(feature = "desktop")]
fn type_at_end(
    render: &mut RemoteRender<'_>,
    desktop: &mut ion_of_notes::ui::IonOfNotesApp,
    heading: &str,
    text: &str,
) {
    fn title_end(shape: &egui::Shape, label: &str) -> Option<(f32, egui::Pos2)> {
        match shape {
            egui::Shape::Vec(shapes) => shapes
                .iter()
                .filter_map(|child| title_end(child, label))
                .max_by(|a, b| a.0.total_cmp(&b.0)),
            egui::Shape::Text(text) if text.galley.text() == label => Some((
                text.galley.size().y,
                text.pos
                    + egui::vec2(
                        text.galley.size().x.max(1.0) - 1.0,
                        text.galley.size().y / 2.0,
                    ),
            )),
            _ => None,
        }
    }
    let screen = render(desktop, vec![], false);
    let (_, target) = screen
        .shapes
        .iter()
        .filter_map(|shape| title_end(&shape.shape, heading))
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .unwrap_or_else(|| panic!("missing field {heading}: {:?}", frame_texts(&screen)));
    for pressed in [true, false] {
        render(
            desktop,
            vec![
                egui::Event::PointerMoved(target),
                egui::Event::PointerButton {
                    pos: target,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            false,
        );
    }
    render(
        desktop,
        vec![
            egui::Event::Key {
                key: egui::Key::End,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            },
            egui::Event::Key {
                key: egui::Key::End,
                physical_key: None,
                pressed: false,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            },
        ],
        false,
    );
    render(desktop, vec![egui::Event::Text(text.into())], false);
}

#[cfg(feature = "desktop")]
fn title_center(shape: &egui::Shape, label: &str) -> Option<(f32, egui::Pos2)> {
    match shape {
        egui::Shape::Vec(shapes) => shapes
            .iter()
            .filter_map(|child| title_center(child, label))
            .max_by(|a, b| a.0.total_cmp(&b.0)),
        egui::Shape::Text(text) if text.galley.text() == label => Some((
            text.galley.size().y,
            text.pos + text.galley.rect.center().to_vec2(),
        )),
        _ => None,
    }
}

#[cfg(feature = "desktop")]
fn frame_shows(output: &egui::FullOutput, label: &str) -> bool {
    output
        .shapes
        .iter()
        .any(|shape| title_center(&shape.shape, label).is_some())
}

#[cfg(feature = "desktop")]
fn frame_texts(output: &egui::FullOutput) -> Vec<String> {
    fn collect(shape: &egui::Shape, out: &mut Vec<String>) {
        match shape {
            egui::Shape::Vec(shapes) => {
                for shape in shapes {
                    collect(shape, out);
                }
            }
            egui::Shape::Text(text) => out.push(text.galley.text().to_owned()),
            _ => {}
        }
    }
    let mut texts = Vec::new();
    for shape in &output.shapes {
        collect(&shape.shape, &mut texts);
    }
    texts
}

#[cfg(feature = "desktop")]
#[allow(clippy::type_complexity)]
fn gated_account_router_with_capture(
    gated_path: &'static str,
) -> (
    axum::Router,
    std::sync::Arc<std::sync::atomic::AtomicBool>,
    std::sync::Arc<tokio::sync::Notify>,
    std::sync::Arc<std::sync::atomic::AtomicBool>,
    std::sync::Arc<std::sync::Mutex<Option<String>>>,
) {
    use axum::{extract::Request, middleware::Next, response::IntoResponse};
    use std::sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    };
    use tokio::sync::Notify;

    let entered = Arc::new(AtomicBool::new(false));
    let finished = Arc::new(AtomicBool::new(false));
    let release = Arc::new(Notify::new());
    let login_body = Arc::new(Mutex::new(None));
    let capture_login = Arc::clone(&login_body);
    let mut workspace = Workspace::seed("Remote account operations");
    workspace.settings.landing_page = Some("p-home".into());
    workspace.page_mut("p-home").unwrap().title = "Account operation foreground".into();
    let gate_entered = Arc::clone(&entered);
    let gate_finished = Arc::clone(&finished);
    let gate_release = Arc::clone(&release);
    let app = router(WorkspaceServer::new(workspace)).layer(axum::middleware::from_fn(
        move |request: Request, next: Next| {
            let entered = Arc::clone(&gate_entered);
            let finished = Arc::clone(&gate_finished);
            let release = Arc::clone(&gate_release);
            let capture_login = Arc::clone(&capture_login);
            async move {
                let path = request.uri().path().to_string();
                let session = ion_of_notes::auth::SessionResponse {
                    token: "owner-token".into(),
                    expires_at: "2099-01-01T00:00:00Z".into(),
                    member_id: "m-owner".into(),
                    email: "owner@workspace.local".into(),
                    name: "Owner".into(),
                };
                if path == "/api/v2/auth/login" {
                    let bytes = axum::body::to_bytes(request.into_body(), 1024 * 1024)
                        .await
                        .expect("login body");
                    *capture_login.lock().expect("login capture") =
                        Some(String::from_utf8_lossy(&bytes).to_string());
                    return axum::Json(ion_of_notes::server::Envelope::ok(session)).into_response();
                }
                let auth_path = matches!(
                    path.as_str(),
                    "/api/v2/auth/register" | "/api/v2/auth/password" | "/api/v2/auth/reset"
                );
                if !auth_path {
                    return next.run(request).await.into_response();
                }
                let gated = path == gated_path;
                if gated && !entered.swap(true, Ordering::SeqCst) {
                    release.notified().await;
                }
                let response = match path.as_str() {
                    "/api/v2/auth/register" | "/api/v2/auth/password" => {
                        axum::Json(ion_of_notes::server::Envelope::ok(session)).into_response()
                    }
                    "/api/v2/auth/reset" => axum::Json(ion_of_notes::server::Envelope::ok(
                        serde_json::json!({ "status": "password_reset" }),
                    ))
                    .into_response(),
                    _ => unreachable!(),
                };
                if gated {
                    finished.store(true, Ordering::SeqCst);
                }
                response
            }
        },
    ));
    (app, entered, release, finished, login_body)
}

#[cfg(feature = "desktop")]
fn gated_account_router(
    gated_path: &'static str,
) -> (
    axum::Router,
    std::sync::Arc<std::sync::atomic::AtomicBool>,
    std::sync::Arc<tokio::sync::Notify>,
    std::sync::Arc<std::sync::atomic::AtomicBool>,
) {
    let (app, entered, release, finished, _) = gated_account_router_with_capture(gated_path);
    (app, entered, release, finished)
}

#[cfg(feature = "desktop")]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn remote_password_change_keeps_frames_interactive_and_rejects_duplicates() {
    use std::sync::atomic::Ordering;
    use std::time::Instant;

    let (app, entered, release, _) = gated_account_router("/api/v2/auth/password");
    let (base, server) = start_router(app).await;
    let profile = common::temp_dir("remote-password-change");
    let workspace_path = profile.join("workspace.json");
    let collab_path = profile.join("collab.json");
    let test_base = base.clone();
    let desktop = tokio::task::spawn_blocking(move || {
        let ctx = egui::Context::default();
        let creation = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut frame = eframe::Frame::_new_kittest();
        let mut desktop = ion_of_notes::ui::IonOfNotesApp::with_desktop_session(
            &creation,
            None,
            ion_of_notes::app::desktop_session::DesktopSession::new(workspace_path, collab_path),
        );
        desktop.connect_server_with_token(test_base.clone(), "owner-token".into());
        let time = std::cell::Cell::new(0.0);
        {
            let mut render = render_remote_frame(&ctx, &mut frame, &time);
            let deadline = Instant::now() + Duration::from_secs(5);
            while !frame_shows(
                &render(&mut desktop, vec![], false),
                "Account operation foreground",
            ) {
                assert!(Instant::now() < deadline, "remote workspace did not open");
                std::thread::yield_now();
            }
        }
        desktop.open_server_login(test_base.clone());
        assert!(desktop.request_password_change("old-password", "new-password", "new-password"));
        assert!(
            !desktop.request_password_change("old-password", "other-password", "other-password"),
            "a second password change must be rejected while one is in flight"
        );
        {
            let mut render = render_remote_frame(&ctx, &mut frame, &time);
            let deadline = Instant::now() + Duration::from_secs(5);
            while !entered.load(Ordering::SeqCst) {
                let output = render(&mut desktop, vec![], false);
                assert!(
                    frame_shows(&output, "Account operation foreground"),
                    "the UI stayed interactive while the password request waited"
                );
                assert!(Instant::now() < deadline, "password request never started");
                std::thread::yield_now();
            }
        }
        release.notify_one();
        let deadline = Instant::now() + Duration::from_secs(6);
        loop {
            {
                let mut render = render_remote_frame(&ctx, &mut frame, &time);
                let _ = render(&mut desktop, vec![], false);
            }
            if !desktop.has_pending_server_operation() {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "password change did not finish and reconnect"
            );
            std::thread::yield_now();
        }
        for _ in 0..4 {
            let output = {
                let mut render = render_remote_frame(&ctx, &mut frame, &time);
                render(&mut desktop, vec![], false)
            };
            assert!(
                frame_shows(&output, "Account operation foreground"),
                "the reconnected workspace did not remain open"
            );
        }
    })
    .await;
    server.abort();
    desktop.unwrap();
    let _ = std::fs::remove_dir_all(profile);
}

#[cfg(feature = "desktop")]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn remote_password_change_uses_submitted_value_not_later_draft() {
    use std::sync::atomic::Ordering;
    use std::time::Instant;

    let (app, entered, release, _, login_body) =
        gated_account_router_with_capture("/api/v2/auth/password");
    let (base, server) = start_router(app).await;
    let profile = common::temp_dir("remote-password-draft");
    let workspace_path = profile.join("workspace.json");
    let collab_path = profile.join("collab.json");
    let test_base = base.clone();
    let desktop = tokio::task::spawn_blocking(move || {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let creation = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut frame = eframe::Frame::_new_kittest();
        let mut desktop = ion_of_notes::ui::IonOfNotesApp::with_desktop_session(
            &creation,
            None,
            ion_of_notes::app::desktop_session::DesktopSession::new(workspace_path, collab_path),
        );
        desktop.connect_server_with_token(test_base.clone(), "owner-token".into());
        let time = std::cell::Cell::new(0.0);
        {
            let mut render = render_remote_frame(&ctx, &mut frame, &time);
            let deadline = Instant::now() + Duration::from_secs(5);
            while !frame_shows(
                &render(&mut desktop, vec![], false),
                "Account operation foreground",
            ) {
                assert!(Instant::now() < deadline, "remote workspace did not open");
                std::thread::yield_now();
            }
        }
        desktop.open_server_login(test_base);
        desktop.set_password_change_draft("old-password", "new-password", "new-password");
        assert!(desktop.request_password_change("old-password", "new-password", "new-password"));
        assert!(!desktop.request_password_change(
            "old-password",
            "other-password",
            "other-password"
        ));
        desktop.set_password_change_draft("", "later-draft", "later-draft");
        {
            let mut render = render_remote_frame(&ctx, &mut frame, &time);
            let deadline = Instant::now() + Duration::from_secs(5);
            let mut accessible = std::collections::BTreeSet::new();
            let mut disabled_action = false;
            let mut collect = |output: &egui::FullOutput| {
                if let Some(update) = output.platform_output.accesskit_update.as_ref() {
                    for (_, node) in &update.nodes {
                        if let Some(label) = node.label() {
                            accessible.insert(label.to_owned());
                        }
                        if let Some(value) = node.value() {
                            accessible.insert(value.to_owned());
                        }
                        if node.role() == egui::accesskit::Role::Button
                            && node.label() == Some("Change password")
                            && node.is_disabled()
                        {
                            disabled_action = true;
                        }
                    }
                }
            };
            while !entered.load(Ordering::SeqCst) {
                let output = render(&mut desktop, vec![], false);
                collect(&output);
                assert!(frame_shows(&output, "Account operation foreground"));
                assert!(Instant::now() < deadline, "password request never started");
                std::thread::yield_now();
            }
            let output = render(&mut desktop, vec![], false);
            collect(&output);
            assert!(
                frame_shows(&output, "Changing password..."),
                "pending account operation status must be visible"
            );
            assert!(
                disabled_action,
                "credential action must be disabled while the account operation is pending"
            );
            assert!(
                accessible.contains("Changing password..."),
                "pending operation status must be exposed to assistive technology: {accessible:?}"
            );
        }
        release.notify_one();
        let deadline = Instant::now() + Duration::from_secs(6);
        loop {
            {
                let mut render = render_remote_frame(&ctx, &mut frame, &time);
                let _ = render(&mut desktop, vec![], false);
            }
            if !desktop.has_pending_server_operation() {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "password change did not finish and reconnect"
            );
            std::thread::yield_now();
        }
        assert_eq!(
            desktop.password_change_draft(),
            (String::new(), String::new(), String::new()),
            "completed password operations clear sensitive drafts"
        );
    })
    .await;
    server.abort();
    desktop.unwrap();
    let captured = login_body
        .lock()
        .expect("login capture")
        .clone()
        .expect("reconnect login request");
    assert!(
        captured.contains("new-password"),
        "reconnection must use the submitted password, got {captured}"
    );
    assert!(
        !captured.contains("later-draft"),
        "a later form draft must not affect the submitted operation: {captured}"
    );
    let _ = std::fs::remove_dir_all(profile);
}

#[cfg(feature = "desktop")]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn closing_waits_for_a_pending_account_operation() {
    use std::sync::atomic::Ordering;
    use std::time::Instant;

    let (app, entered, release, _) = gated_account_router("/api/v2/auth/password");
    let (base, server) = start_router(app).await;
    let profile = common::temp_dir("remote-password-close");
    let workspace_path = profile.join("workspace.json");
    let collab_path = profile.join("collab.json");
    let test_base = base.clone();
    let desktop = tokio::task::spawn_blocking(move || {
        let ctx = egui::Context::default();
        let creation = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut frame = eframe::Frame::_new_kittest();
        let mut desktop = ion_of_notes::ui::IonOfNotesApp::with_desktop_session(
            &creation,
            None,
            ion_of_notes::app::desktop_session::DesktopSession::new(workspace_path, collab_path),
        );
        desktop.connect_server_with_token(test_base, "owner-token".into());
        let time = std::cell::Cell::new(0.0);
        {
            let mut render = render_remote_frame(&ctx, &mut frame, &time);
            let deadline = Instant::now() + Duration::from_secs(5);
            while !frame_shows(
                &render(&mut desktop, vec![], false),
                "Account operation foreground",
            ) {
                assert!(Instant::now() < deadline, "remote workspace did not open");
                std::thread::yield_now();
            }
        }
        assert!(desktop.request_password_change("old-password", "new-password", "new-password"));
        {
            let mut render = render_remote_frame(&ctx, &mut frame, &time);
            let deadline = Instant::now() + Duration::from_secs(5);
            while !entered.load(Ordering::SeqCst) {
                let _ = render(&mut desktop, vec![], false);
                assert!(Instant::now() < deadline, "password request never started");
                std::thread::yield_now();
            }
        }
        {
            let mut render = render_remote_frame(&ctx, &mut frame, &time);
            let closing = render(&mut desktop, vec![], true);
            let commands = &closing.viewport_output[&egui::ViewportId::ROOT].commands;
            assert!(commands.contains(&egui::ViewportCommand::CancelClose));
            assert!(
                !commands.contains(&egui::ViewportCommand::Close),
                "close must wait for the account operation result"
            );
            for _ in 0..3 {
                let output = render(&mut desktop, vec![], false);
                assert!(
                    !output.viewport_output[&egui::ViewportId::ROOT]
                        .commands
                        .contains(&egui::ViewportCommand::Close),
                    "close completed while the account operation was still pending"
                );
            }
        }
        assert!(
            desktop.has_pending_server_operation(),
            "the account operation remains owned while closing"
        );
        release.notify_one();
        let mut render = render_remote_frame(&ctx, &mut frame, &time);
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let output = render(&mut desktop, vec![], false);
            if output.viewport_output[&egui::ViewportId::ROOT]
                .commands
                .contains(&egui::ViewportCommand::Close)
            {
                return;
            }
            assert!(
                Instant::now() < deadline,
                "close did not finish after the account operation completed"
            );
            std::thread::yield_now();
        }
    })
    .await;
    server.abort();
    desktop.unwrap();
    let _ = std::fs::remove_dir_all(profile);
}

#[cfg(feature = "desktop")]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn remote_password_reset_result_after_session_replacement_is_ignored() {
    use std::sync::atomic::Ordering;
    use std::time::Instant;

    let (app, entered, release, finished) = gated_account_router("/api/v2/auth/reset");
    let (base, server) = start_router(app).await;
    let profile = common::temp_dir("remote-password-reset");
    let workspace_path = profile.join("workspace.json");
    let collab_path = profile.join("collab.json");
    let test_base = base.clone();
    let desktop = tokio::task::spawn_blocking(move || {
        let ctx = egui::Context::default();
        let creation = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut frame = eframe::Frame::_new_kittest();
        let mut desktop = ion_of_notes::ui::IonOfNotesApp::with_desktop_session(
            &creation,
            None,
            ion_of_notes::app::desktop_session::DesktopSession::new(workspace_path, collab_path),
        );
        desktop.connect_server_with_token(test_base.clone(), "owner-token".into());
        let time = std::cell::Cell::new(0.0);
        {
            let mut render = render_remote_frame(&ctx, &mut frame, &time);
            let deadline = Instant::now() + Duration::from_secs(5);
            while !frame_shows(
                &render(&mut desktop, vec![], false),
                "Account operation foreground",
            ) {
                assert!(Instant::now() < deadline, "remote workspace did not open");
                std::thread::yield_now();
            }
        }
        desktop.open_server_login(test_base.clone());
        assert!(desktop.request_password_reset("member@workspace.local", "new-password"));
        assert!(
            !desktop.request_password_reset("member@workspace.local", "other-password"),
            "duplicate password reset must be rejected"
        );
        {
            let mut render = render_remote_frame(&ctx, &mut frame, &time);
            let deadline = Instant::now() + Duration::from_secs(5);
            while !entered.load(Ordering::SeqCst) {
                let output = render(&mut desktop, vec![], false);
                assert!(
                    frame_shows(&output, "Account operation foreground"),
                    "the UI stayed interactive while the reset waited"
                );
                assert!(Instant::now() < deadline, "reset request never started");
                std::thread::yield_now();
            }
        }
        desktop.request_server_disconnect();
        {
            let mut render = render_remote_frame(&ctx, &mut frame, &time);
            let deadline = Instant::now() + Duration::from_secs(5);
            loop {
                let output = render(&mut desktop, vec![], false);
                if frame_shows(&output, "Home") {
                    break;
                }
                assert!(
                    Instant::now() < deadline,
                    "disconnect did not install the local workspace"
                );
                std::thread::yield_now();
            }
        }
        release.notify_one();
        let mut render = render_remote_frame(&ctx, &mut frame, &time);
        let deadline = Instant::now() + Duration::from_secs(5);
        while !finished.load(Ordering::SeqCst) {
            let output = render(&mut desktop, vec![], false);
            assert!(frame_shows(&output, "Home"));
            assert!(Instant::now() < deadline, "reset request never completed");
            std::thread::yield_now();
        }
        for _ in 0..8 {
            let output = render(&mut desktop, vec![], false);
            assert!(frame_shows(&output, "Home"));
            assert!(
                !frame_shows(&output, "Member password reset."),
                "a departed reset result reached the replacement session"
            );
        }
    })
    .await;
    server.abort();
    desktop.unwrap();
    let _ = std::fs::remove_dir_all(profile);
}

#[cfg(feature = "desktop")]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn remote_registration_keeps_frames_interactive_and_rejects_duplicates() {
    use std::sync::atomic::Ordering;
    use std::time::Instant;

    let (app, entered, release, _) = gated_account_router("/api/v2/auth/register");
    let (base, server) = start_router(app).await;
    let profile = common::temp_dir("remote-registration");
    let workspace_path = profile.join("workspace.json");
    let collab_path = profile.join("collab.json");
    let test_base = base.clone();
    let desktop = tokio::task::spawn_blocking(move || {
        let ctx = egui::Context::default();
        let creation = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut frame = eframe::Frame::_new_kittest();
        let mut desktop = ion_of_notes::ui::IonOfNotesApp::with_desktop_session(
            &creation,
            None,
            ion_of_notes::app::desktop_session::DesktopSession::new(workspace_path, collab_path),
        );
        let time = std::cell::Cell::new(0.0);
        {
            let mut render = render_remote_frame(&ctx, &mut frame, &time);
            let _ = render(&mut desktop, vec![], false);
        }
        assert!(desktop.request_registration(
            &test_base,
            "invitee@workspace.local",
            "secret-password",
            "invite-token"
        ));
        assert!(
            !desktop.request_registration(
                &test_base,
                "invitee@workspace.local",
                "secret-password",
                "invite-token"
            ),
            "a second registration must be rejected while one is in flight"
        );
        let mut render = render_remote_frame(&ctx, &mut frame, &time);
        let deadline = Instant::now() + Duration::from_secs(5);
        while !entered.load(Ordering::SeqCst) {
            let output = render(&mut desktop, vec![], false);
            assert!(
                frame_shows(&output, "Home"),
                "the UI stayed interactive while registration waited"
            );
            assert!(Instant::now() < deadline, "registration never started");
            std::thread::yield_now();
        }
        release.notify_one();
        let deadline = Instant::now() + Duration::from_secs(6);
        loop {
            let output = render(&mut desktop, vec![], false);
            if frame_shows(&output, "Account operation foreground") {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "registration did not sign in to the remote workspace"
            );
            std::thread::yield_now();
        }
    })
    .await;
    server.abort();
    desktop.unwrap();
    let _ = std::fs::remove_dir_all(profile);
}

#[cfg(feature = "desktop")]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn remote_video_transfer_keeps_frames_available_and_close_waits() {
    use std::time::Instant;

    let folder = common::temp_dir("remote-video-transfer");
    let source = folder.join("recording.mp4");
    std::fs::write(&source, b"\x00\x00\x00\x18ftypisom\x00\x00\x02\x00isomiso2").unwrap();
    let mut workspace = Workspace::seed("Video operation fixture");
    workspace.settings.landing_page = Some("p-home".into());
    workspace.page_mut("p-home").unwrap().title = "Video transfer foreground".into();
    let (store, writing, release) = common::controlled_workspace_store();
    let mut server = WorkspaceServer::with_store(workspace.clone(), store);
    server.use_uploads_dir(folder.join("uploads"));
    let (url, server) = start_server(server).await;
    let desktop = tokio::task::spawn_blocking(move || {
        let client = remote_client(&url);
        let ctx = egui::Context::default();
        let creation = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut frame = eframe::Frame::_new_kittest();
        let mut desktop =
            ion_of_notes::ui::IonOfNotesApp::with_client(&creation, None, client, workspace);
        assert!(desktop.upload_video_from_path(source.clone()));
        assert!(!desktop.upload_video_from_path(source));
        let published = writing
            .recv_timeout(Duration::from_secs(5))
            .expect("upload reached persistence");
        assert_eq!(published.file_uploads.len(), 1);
        assert_eq!(published.file_uploads[0].page_id.as_deref(), Some("p-home"));

        let time = std::cell::Cell::new(0.0);
        let mut render = render_remote_frame(&ctx, &mut frame, &time);
        let active = render(&mut desktop, vec![], false);
        assert!(frame_shows(&active, "Video transfer foreground"));
        let closing = render(&mut desktop, vec![], true);
        let commands = &closing.viewport_output[&egui::ViewportId::ROOT].commands;
        assert!(commands.contains(&egui::ViewportCommand::CancelClose));
        assert!(!commands.contains(&egui::ViewportCommand::Close));

        release.send(Ok(())).unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let output = render(&mut desktop, vec![], false);
            if output.viewport_output[&egui::ViewportId::ROOT]
                .commands
                .contains(&egui::ViewportCommand::Close)
            {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "close did not finish after the upload"
            );
            std::thread::sleep(Duration::from_millis(1));
        }
    })
    .await;
    server.abort();
    desktop.unwrap();
    std::fs::remove_dir_all(folder).unwrap();
}

#[cfg(feature = "desktop")]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn remote_video_completion_after_session_replacement_is_ignored() {
    use axum::{extract::Request, middleware::Next, response::IntoResponse};
    use std::sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    };
    use std::time::Instant;
    use tokio::sync::Notify;

    let entered = Arc::new(AtomicBool::new(false));
    let finished = Arc::new(AtomicBool::new(false));
    let release = Arc::new(Notify::new());
    let gate_entered = Arc::clone(&entered);
    let gate_finished = Arc::clone(&finished);
    let gate_release = Arc::clone(&release);
    let mut workspace = Workspace::seed("Remote video replacement");
    workspace.settings.landing_page = Some("p-home".into());
    workspace.page_mut("p-home").unwrap().title = "Video transition source".into();
    let app = router(WorkspaceServer::new(workspace.clone())).layer(axum::middleware::from_fn(
        move |request: Request, next: Next| {
            let entered = Arc::clone(&gate_entered);
            let finished = Arc::clone(&gate_finished);
            let release = Arc::clone(&gate_release);
            async move {
                let path = request.uri().path();
                let gated =
                    path == "/api/v2/media/video" && request.method() == axum::http::Method::POST;
                if gated && !entered.swap(true, Ordering::SeqCst) {
                    release.notified().await;
                }
                let response = next.run(request).await.into_response();
                if gated {
                    finished.store(true, Ordering::SeqCst);
                }
                response
            }
        },
    ));
    let (base, server) = start_router(app).await;
    let profile = common::temp_dir("remote-video-replacement");
    let workspace_path = profile.join("workspace.json");
    let collab_path = profile.join("collab.json");
    let source_dir = common::temp_dir("remote-video-source");
    let source = source_dir.join("recording.mp4");
    std::fs::write(&source, b"\x00\x00\x00\x18ftypisom\x00\x00\x02\x00isomiso2").unwrap();
    let test_release = Arc::clone(&release);
    let test_finished = Arc::clone(&finished);
    let test_base = base.clone();
    let desktop = tokio::task::spawn_blocking(move || {
        let ctx = egui::Context::default();
        let creation = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut frame = eframe::Frame::_new_kittest();
        let mut desktop = ion_of_notes::ui::IonOfNotesApp::with_desktop_session(
            &creation,
            None,
            ion_of_notes::app::desktop_session::DesktopSession::new(workspace_path, collab_path),
        );
        desktop.connect_server_with_token(test_base, "owner-token".into());
        let time = std::cell::Cell::new(0.0);
        {
            let mut render = render_remote_frame(&ctx, &mut frame, &time);
            let deadline = Instant::now() + Duration::from_secs(5);
            while !frame_shows(
                &render(&mut desktop, vec![], false),
                "Video transition source",
            ) {
                assert!(
                    Instant::now() < deadline,
                    "the remote workspace did not open"
                );
                std::thread::yield_now();
            }
        }

        assert!(desktop.upload_video_from_path(source.clone()));
        assert!(!desktop.upload_video_from_path(source));
        {
            let mut render = render_remote_frame(&ctx, &mut frame, &time);
            let deadline = Instant::now() + Duration::from_secs(5);
            while !entered.load(Ordering::SeqCst) {
                let active = render(&mut desktop, vec![], false);
                assert!(
                    frame_shows(&active, "Video transition source"),
                    "the application stayed interactive while the upload waited"
                );
                assert!(
                    Instant::now() < deadline,
                    "the upload never reached the gated endpoint"
                );
                std::thread::yield_now();
            }
        }

        desktop.request_server_disconnect();
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut render = render_remote_frame(&ctx, &mut frame, &time);
        loop {
            let output = render(&mut desktop, vec![], false);
            if frame_shows(&output, "Home") {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "disconnect did not install the local workspace"
            );
            std::thread::yield_now();
        }
        test_release.notify_one();
        let deadline = Instant::now() + Duration::from_secs(5);
        while !test_finished.load(Ordering::SeqCst) {
            let output = render(&mut desktop, vec![], false);
            assert!(frame_shows(&output, "Home"));
            assert!(
                Instant::now() < deadline,
                "the departed upload never completed"
            );
            std::thread::yield_now();
        }
        for _ in 0..8 {
            let output = render(&mut desktop, vec![], false);
            assert!(frame_shows(&output, "Home"));
            assert!(
                !frame_shows(&output, "Video uploaded as recording.mp4."),
                "a departed video completion reached the replacement session"
            );
            assert!(
                !frame_shows(&output, "recording.mp4"),
                "a departed upload leaked into the replacement session"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
    })
    .await;
    let uploads = tokio::task::spawn_blocking(move || {
        remote_client(&base).workspace().unwrap().file_uploads.len()
    })
    .await;
    server.abort();
    desktop.unwrap();
    assert_eq!(uploads.unwrap(), 1);
    let _ = std::fs::remove_dir_all(profile);
    let _ = std::fs::remove_dir_all(source_dir);
}

#[cfg(feature = "desktop")]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn connecting_waits_for_a_queued_local_write() {
    connecting_during_local_write(false).await;
}

#[cfg(feature = "desktop")]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn closing_supersedes_a_connection_waiting_for_local_storage() {
    connecting_during_local_write(true).await;
}

#[cfg(feature = "desktop")]
async fn connecting_during_local_write(close: bool) {
    use std::time::Instant;

    let mut remote = Workspace::seed("Incoming server");
    remote.settings.landing_page = Some("p-home".into());
    remote.page_mut("p-home").unwrap().title = "Incoming server title".into();
    let (url, server) = start_server(WorkspaceServer::new(remote)).await;
    let desktop = tokio::task::spawn_blocking(move || {
        let (store, release) = common::paused_workspace_store();
        let mut local = WorkspaceServer::with_store(Workspace::seed("Local profile"), store);
        local.enable_async_persistence();
        let mut client = Client::new(DesktopApi::Local(Box::new(local)));
        let mut page = client.get_page("p-home").unwrap();
        page.title = "Pending local title".into();
        client.update_page(&page).unwrap();
        let workspace = client.workspace().unwrap();

        let ctx = egui::Context::default();
        let creation = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut frame = eframe::Frame::_new_kittest();
        let mut desktop =
            ion_of_notes::ui::IonOfNotesApp::with_client(&creation, None, client, workspace);
        desktop.connect_server_with_token(url, "owner-token".into());
        let time = std::cell::Cell::new(0.0);
        let mut render = render_remote_frame(&ctx, &mut frame, &time);
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let output = render(&mut desktop, vec![], false);
            assert!(!frame_shows(&output, "Incoming server title"));
            if frame_shows(&output, "Saving before changing connection…") {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "connection did not wait for the local write"
            );
            std::thread::yield_now();
        }

        if close {
            let closing = render(&mut desktop, vec![], true);
            assert!(
                closing.viewport_output[&egui::ViewportId::ROOT]
                    .commands
                    .contains(&egui::ViewportCommand::CancelClose)
            );
        }
        release.send(()).unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let output = render(&mut desktop, vec![], false);
            let connected = frame_shows(&output, "Incoming server title");
            let closed = output.viewport_output[&egui::ViewportId::ROOT]
                .commands
                .contains(&egui::ViewportCommand::Close);
            if close {
                assert!(
                    !connected,
                    "the connection was installed after requesting close"
                );
                if closed {
                    break;
                }
            } else if connected {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "the acknowledged transition did not complete"
            );
            std::thread::yield_now();
        }
    })
    .await;
    server.abort();
    desktop.unwrap();
}

#[cfg(feature = "desktop")]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn encrypted_directory_does_not_block_desktop() {
    use axum::{extract::Request, middleware::Next};
    use std::sync::Arc;
    use tokio::sync::{Notify, oneshot};
    let mut w = Workspace::default();
    w.settings.id = "remote-encrypted".into();
    w.settings.content_mode = ion_of_notes::model::WorkspaceContentMode::E2ee;
    let entered = Arc::new(Notify::new());
    let release = Arc::new(Notify::new());
    let (start, gate) = (entered.clone(), release.clone());
    let app = router(WorkspaceServer::new(w.clone())).layer(axum::middleware::from_fn(
        move |req: Request, next: Next| {
            let (start, gate) = (start.clone(), gate.clone());
            async move {
                if req.uri().path() == "/api/v2/e2ee/devices" {
                    start.notify_one();
                    gate.notified().await;
                }
                next.run(req).await
            }
        },
    ));
    let (base, server) = start_router(app).await;
    let (send, recv) = oneshot::channel();
    let (finish, wait) = std::sync::mpsc::channel();
    let desktop = tokio::task::spawn_blocking(move || {
        let ctx = egui::Context::default();
        let creation = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut desktop =
            ion_of_notes::ui::IonOfNotesApp::with_client(&creation, None, remote_client(&base), w);
        desktop.open_encryption_settings();
        let mut frame = eframe::Frame::_new_kittest();
        let time = std::cell::Cell::new(1.);
        let mut render = render_remote_frame(&ctx, &mut frame, &time);
        render(&mut desktop, vec![], false);
        let _ = send.send(());
        let _ = wait.recv_timeout(Duration::from_secs(5));
    });
    tokio::time::timeout(Duration::from_secs(10), entered.notified())
        .await
        .unwrap();
    let returned = tokio::time::timeout(Duration::from_secs(2), recv).await;
    release.notify_one();
    let _ = finish.send(());
    desktop.await.unwrap();
    server.abort();
    returned
        .expect("frame blocked on device directory")
        .unwrap();
}

#[cfg(feature = "desktop")]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn encrypted_editor_close_waits_for_the_newest_remote_edit() {
    use axum::{extract::Request, http::Method, middleware::Next};
    use ion_of_notes::credential_store::{CredentialStore, MemoryCredentialStore};
    use ion_of_notes::e2ee::{initialize_e2ee_workspace, store_workspace_key};
    use ion_of_notes::model::{
        EncryptedE2eePageInput, Page, decrypt_page_content, derive_page_key, encrypt_page_content,
    };
    use ion_of_notes::ui::DeparturePendingReason;
    use std::sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    };
    use std::time::Instant;
    use tokio::sync::Notify;

    const WORKSPACE: &str = "remote-encrypted-editor";
    const PAGE: &str = "encrypted-page";
    let mut workspace = Workspace::default();
    workspace.settings.id = WORKSPACE.into();
    workspace.settings.onboarding_completed = true;
    let mut local = Client::new(DesktopApi::Local(Box::new(WorkspaceServer::new(workspace))));
    let setup = initialize_e2ee_workspace(
        &mut local,
        WORKSPACE,
        "m-owner",
        &MemoryCredentialStore::default(),
    )
    .unwrap();
    let key = derive_page_key(&setup.content_key, WORKSPACE, PAGE).unwrap();
    let page = Page::new(PAGE, "Private remote title", "");
    local
        .put_e2ee_page_v2(
            PAGE,
            &EncryptedE2eePageInput {
                blob: encrypt_page_content(&page, &key, WORKSPACE).unwrap(),
                expected_revision: Some(0),
            },
        )
        .unwrap();
    let credentials: Arc<dyn CredentialStore> = Arc::new(MemoryCredentialStore::default());
    store_workspace_key(credentials.as_ref(), WORKSPACE, &setup.content_key).unwrap();
    let workspace = local.workspace().unwrap();
    let DesktopApi::Local(local) = local.into_inner() else {
        unreachable!()
    };
    let entered = Arc::new(AtomicBool::new(false));
    let release = Arc::new(Notify::new());
    let (entered_gate, release_gate) = (entered.clone(), release.clone());
    let router = router(*local).layer(axum::middleware::from_fn(
        move |req: Request, next: Next| {
            let (entered, release) = (entered_gate.clone(), release_gate.clone());
            async move {
                if req.method() == Method::PUT
                    && req.uri().path() == "/api/v2/e2ee/pages/encrypted-page"
                    && !entered.swap(true, Ordering::SeqCst)
                {
                    release.notified().await;
                }
                next.run(req).await
            }
        },
    ));
    let (base, server) = start_router(router).await;
    let desktop = tokio::task::spawn_blocking(move || {
        let ctx = egui::Context::default();
        let creation = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut desktop = ion_of_notes::ui::IonOfNotesApp::with_client(
            &creation,
            None,
            remote_client(&base),
            workspace,
        );
        desktop.set_e2ee_credential_store(credentials);
        let mut frame = eframe::Frame::_new_kittest();
        let time = std::cell::Cell::new(1.);
        let mut render = render_remote_frame(&ctx, &mut frame, &time);
        let deadline = Instant::now() + Duration::from_secs(8);
        let position = loop {
            let screen = render(&mut desktop, vec![], false);
            if let Some((_, position)) = screen
                .shapes
                .iter()
                .filter_map(|shape| title_center(&shape.shape, "Private remote title"))
                .max_by(|a, b| a.0.total_cmp(&b.0))
            {
                break position;
            }
            assert!(
                Instant::now() < deadline,
                "encrypted page did not open: {:?}",
                frame_texts(&screen)
            );
            std::thread::yield_now();
        };
        for pressed in [true, false] {
            render(
                &mut desktop,
                vec![
                    egui::Event::PointerMoved(position),
                    egui::Event::PointerButton {
                        pos: position,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
                false,
            );
        }
        render(
            &mut desktop,
            vec![
                egui::Event::Key {
                    key: egui::Key::End,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                },
                egui::Event::Text(" first".into()),
            ],
            false,
        );
        time.set(2.);
        while !entered.load(Ordering::SeqCst) {
            render(&mut desktop, vec![], false);
            assert!(Instant::now() < deadline, "encrypted write did not start");
            std::thread::yield_now();
        }
        let screen = render(
            &mut desktop,
            vec![egui::Event::Text(" second".into())],
            false,
        );
        assert!(frame_shows(&screen, "Private remote title first second"));
        render(&mut desktop, vec![], true);
        assert_eq!(
            desktop.pending_departure_reason(),
            Some(DeparturePendingReason::RemoteCommit)
        );
        release.notify_one();
        loop {
            let screen = render(&mut desktop, vec![], false);
            if screen.viewport_output[&egui::ViewportId::ROOT]
                .commands
                .contains(&egui::ViewportCommand::Close)
            {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "desktop did not finish encrypted saves"
            );
            std::thread::yield_now();
        }
        let mut verification = remote_client(&base);
        let pages = verification.list_e2ee_pages_v2().unwrap();
        assert_eq!(pages.len(), 1);
        assert_eq!(pages[0].revision, 3);
        let saved = decrypt_page_content(&pages[0].blob, &key, WORKSPACE, PAGE).unwrap();
        assert_eq!(saved.title, "Private remote title first second");
        assert!(verification.workspace().unwrap().pages.is_empty());
    })
    .await;
    server.abort();
    desktop.unwrap();
}

#[cfg(feature = "desktop")]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn encrypted_editor_refresh_preserves_typing_during_manual_refresh() {
    use axum::{extract::Request, http::Method, middleware::Next};
    use ion_of_notes::credential_store::{CredentialStore, MemoryCredentialStore};
    use ion_of_notes::e2ee::{initialize_e2ee_workspace, store_workspace_key};
    use ion_of_notes::model::{
        EncryptedE2eePageInput, Page, decrypt_page_content, derive_page_key, encrypt_page_content,
    };
    use std::sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    };
    use std::time::Instant;
    use tokio::sync::Notify;

    const WORKSPACE: &str = "remote-encrypted-refresh";
    const PAGE: &str = "encrypted-page";
    let mut workspace = Workspace::default();
    workspace.settings.id = WORKSPACE.into();
    workspace.settings.onboarding_completed = true;
    let mut local = Client::new(DesktopApi::Local(Box::new(WorkspaceServer::new(workspace))));
    let setup = initialize_e2ee_workspace(
        &mut local,
        WORKSPACE,
        "m-owner",
        &MemoryCredentialStore::default(),
    )
    .unwrap();
    let key = derive_page_key(&setup.content_key, WORKSPACE, PAGE).unwrap();
    let page = Page::new(PAGE, "Private remote title", "");
    local
        .put_e2ee_page_v2(
            PAGE,
            &EncryptedE2eePageInput {
                blob: encrypt_page_content(&page, &key, WORKSPACE).unwrap(),
                expected_revision: Some(0),
            },
        )
        .unwrap();
    let credentials: Arc<dyn CredentialStore> = Arc::new(MemoryCredentialStore::default());
    store_workspace_key(credentials.as_ref(), WORKSPACE, &setup.content_key).unwrap();
    let workspace = local.workspace().unwrap();
    let DesktopApi::Local(local) = local.into_inner() else {
        unreachable!()
    };
    let armed = Arc::new(AtomicBool::new(false));
    let entered = Arc::new(AtomicBool::new(false));
    let release = Arc::new(Notify::new());
    let (armed_gate, entered_gate, release_gate) =
        (armed.clone(), entered.clone(), release.clone());
    let router = router(*local).layer(axum::middleware::from_fn(
        move |req: Request, next: Next| {
            let (armed, entered, release) = (
                armed_gate.clone(),
                entered_gate.clone(),
                release_gate.clone(),
            );
            async move {
                if req.method() == Method::GET
                    && req.uri().path() == "/api/v2/e2ee/catalog/snapshot"
                    && armed.load(Ordering::SeqCst)
                    && !entered.swap(true, Ordering::SeqCst)
                {
                    release.notified().await;
                }
                next.run(req).await
            }
        },
    ));
    let (base, server) = start_router(router).await;
    let desktop = tokio::task::spawn_blocking(move || {
        let ctx = egui::Context::default();
        let creation = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut desktop = ion_of_notes::ui::IonOfNotesApp::with_client(
            &creation,
            None,
            remote_client(&base),
            workspace,
        );
        desktop.set_e2ee_credential_store(credentials);
        let mut frame = eframe::Frame::_new_kittest();
        let time = std::cell::Cell::new(1.);
        let mut render = render_remote_frame(&ctx, &mut frame, &time);
        let deadline = Instant::now() + Duration::from_secs(8);
        let mut position = loop {
            let screen = render(&mut desktop, vec![], false);
            if let Some((_, position)) = screen
                .shapes
                .iter()
                .filter_map(|shape| title_center(&shape.shape, "Private remote title"))
                .max_by(|a, b| a.0.total_cmp(&b.0))
            {
                break position;
            }
            assert!(
                Instant::now() < deadline,
                "encrypted page did not open: {:?}",
                frame_texts(&screen)
            );
            std::thread::yield_now();
        };
        // Wait for the initial load job to finish before starting a refresh.
        loop {
            let screen = render(&mut desktop, vec![], false);
            if frame_shows(&screen, "Refresh encrypted pages") {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "refresh control missing: {:?}",
                frame_texts(&screen)
            );
            std::thread::yield_now();
        }
        armed.store(true, Ordering::SeqCst);
        let screen = render(&mut desktop, vec![], false);
        let (_, refresh) = screen
            .shapes
            .iter()
            .find_map(|shape| title_center(&shape.shape, "Refresh encrypted pages"))
            .unwrap_or_else(|| panic!("missing refresh control: {:?}", frame_texts(&screen)));
        for pressed in [true, false] {
            render(
                &mut desktop,
                vec![
                    egui::Event::PointerMoved(refresh),
                    egui::Event::PointerButton {
                        pos: refresh,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
                false,
            );
        }
        while !entered.load(Ordering::SeqCst) {
            render(&mut desktop, vec![], false);
            assert!(Instant::now() < deadline, "refresh request did not start");
            std::thread::yield_now();
        }
        // Re-focus the title because the refresh button click moved focus.
        let screen = render(&mut desktop, vec![], false);
        position = screen
            .shapes
            .iter()
            .filter_map(|shape| title_center(&shape.shape, "Private remote title"))
            .max_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, position)| position)
            .unwrap_or(position);
        render(
            &mut desktop,
            vec![egui::Event::PointerMoved(position)],
            false,
        );
        for pressed in [true, false] {
            render(
                &mut desktop,
                vec![egui::Event::PointerButton {
                    pos: position,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                }],
                false,
            );
        }
        render(
            &mut desktop,
            vec![
                egui::Event::Key {
                    key: egui::Key::End,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                },
                egui::Event::Text(" first".into()),
            ],
            false,
        );
        let typed = render(&mut desktop, vec![], false);
        assert!(
            frame_shows(&typed, "Private remote title first"),
            "typing did not reach title before refresh completed: {:?}",
            frame_texts(&typed)
        );
        time.set(2.);
        release.notify_one();
        let screen = loop {
            let screen = render(&mut desktop, vec![], false);
            if frame_shows(&screen, "Private remote title first")
                && !frame_shows(&screen, "Encrypted page operation stopped.")
            {
                break screen;
            }
            assert!(
                Instant::now() < deadline,
                "edited title vanished after refresh: {:?}",
                frame_texts(&screen)
            );
            std::thread::yield_now();
        };
        assert!(frame_shows(&screen, "Private remote title first"));
        render(&mut desktop, vec![], true);
        loop {
            let screen = render(&mut desktop, vec![], false);
            if screen.viewport_output[&egui::ViewportId::ROOT]
                .commands
                .contains(&egui::ViewportCommand::Close)
            {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "desktop did not finish encrypted saves"
            );
            std::thread::yield_now();
        }
        let mut verification = remote_client(&base);
        let pages = verification.list_e2ee_pages_v2().unwrap();
        assert_eq!(pages.len(), 1);
        let saved = decrypt_page_content(&pages[0].blob, &key, WORKSPACE, PAGE).unwrap();
        assert_eq!(saved.title, "Private remote title first");
        assert_eq!(pages[0].revision, 2);
    })
    .await;
    server.abort();
    desktop.unwrap();
}

#[cfg(feature = "desktop")]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn encrypted_editor_scheduled_refresh_uses_incremental_catalog() {
    use axum::{extract::Request, middleware::Next};
    use ion_of_notes::credential_store::{CredentialStore, MemoryCredentialStore};
    use ion_of_notes::e2ee::initialize_e2ee_workspace;
    use ion_of_notes::model::{
        EncryptedE2eePageInput, Page, decrypt_page_content, derive_page_key, encrypt_page_content,
    };
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };
    use std::time::Instant;

    const WORKSPACE: &str = "remote-encrypted-incremental";
    const PAGE: &str = "encrypted-page";
    let mut workspace = Workspace::default();
    workspace.settings.id = WORKSPACE.into();
    workspace.settings.onboarding_completed = true;
    let mut local = Client::new(DesktopApi::Local(Box::new(WorkspaceServer::new(workspace))));
    let backing_store = Arc::new(MemoryCredentialStore::default());
    let setup = initialize_e2ee_workspace(&mut local, WORKSPACE, "m-owner", backing_store.as_ref())
        .unwrap();
    let key = setup.content_key.clone();
    let page_key = derive_page_key(&key, WORKSPACE, PAGE).unwrap();
    let page = Page::new(PAGE, "Initial encrypted title", "");
    local
        .put_e2ee_page_v2(
            PAGE,
            &EncryptedE2eePageInput {
                blob: encrypt_page_content(&page, &page_key, WORKSPACE).unwrap(),
                expected_revision: Some(0),
            },
        )
        .unwrap();
    let credentials: Arc<dyn CredentialStore> = backing_store;
    let workspace = local.workspace().unwrap();
    let DesktopApi::Local(local) = local.into_inner() else {
        unreachable!()
    };
    let catalog_calls = Arc::new(AtomicUsize::new(0));
    let full_page_calls = Arc::new(AtomicUsize::new(0));
    let full_mls_calls = Arc::new(AtomicUsize::new(0));
    let device_calls = Arc::new(AtomicUsize::new(0));
    let (cat, pages, mls, devices) = (
        catalog_calls.clone(),
        full_page_calls.clone(),
        full_mls_calls.clone(),
        device_calls.clone(),
    );
    let router = router(*local).layer(axum::middleware::from_fn(
        move |req: Request, next: Next| {
            let (cat, pages, mls, devices) =
                (cat.clone(), pages.clone(), mls.clone(), devices.clone());
            async move {
                if req.method() == axum::http::Method::GET {
                    match req.uri().path() {
                        "/api/v2/e2ee/catalog" => {
                            cat.fetch_add(1, Ordering::SeqCst);
                        }
                        "/api/v2/e2ee/pages" => {
                            pages.fetch_add(1, Ordering::SeqCst);
                        }
                        "/api/v2/e2ee/mls/pages" => {
                            mls.fetch_add(1, Ordering::SeqCst);
                        }
                        "/api/v2/e2ee/devices" => {
                            devices.fetch_add(1, Ordering::SeqCst);
                        }
                        _ => {}
                    }
                }
                next.run(req).await
            }
        },
    ));
    let (base, server) = start_router(router).await;
    let desktop = tokio::task::spawn_blocking(move || {
        let ctx = egui::Context::default();
        let creation = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut desktop = ion_of_notes::ui::IonOfNotesApp::with_client(
            &creation,
            None,
            remote_client(&base),
            workspace,
        );
        desktop.set_e2ee_credential_store(credentials);
        let mut frame = eframe::Frame::_new_kittest();
        let time = std::cell::Cell::new(1.);
        let mut render = render_remote_frame(&ctx, &mut frame, &time);
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            let screen = render(&mut desktop, vec![], false);
            if frame_shows(&screen, "Initial encrypted title")
                && frame_shows(&screen, "Refresh encrypted pages")
            {
                break;
            }
            assert!(Instant::now() < deadline, "initial encrypted page missing");
            std::thread::yield_now();
        }
        loop {
            let _ = render(&mut desktop, vec![], false);
            if device_calls.load(Ordering::SeqCst) > 0 {
                break;
            }
            assert!(Instant::now() < deadline, "device directory did not load");
            std::thread::yield_now();
        }
        for _ in 0..20 {
            let _ = render(&mut desktop, vec![], false);
            std::thread::yield_now();
        }
        catalog_calls.store(0, Ordering::SeqCst);
        full_page_calls.store(0, Ordering::SeqCst);
        full_mls_calls.store(0, Ordering::SeqCst);
        time.set(7.);
        loop {
            let _ = render(&mut desktop, vec![], false);
            if catalog_calls.load(Ordering::SeqCst) > 0 {
                break;
            }
            assert!(Instant::now() < deadline, "scheduled catalog poll missing");
            std::thread::yield_now();
        }
        for _ in 0..20 {
            let _ = render(&mut desktop, vec![], false);
            std::thread::yield_now();
        }
        assert_eq!(
            full_page_calls.load(Ordering::SeqCst),
            0,
            "unchanged scheduled refresh must not list all encrypted pages"
        );
        assert_eq!(
            full_mls_calls.load(Ordering::SeqCst),
            0,
            "unchanged scheduled refresh must not list all MLS pages"
        );

        let mut other = remote_client(&base);
        let remote = Page::new(PAGE, "Incremental remote title", "");
        other
            .put_e2ee_page_v2(
                PAGE,
                &EncryptedE2eePageInput {
                    blob: encrypt_page_content(&remote, &page_key, WORKSPACE).unwrap(),
                    expected_revision: Some(1),
                },
            )
            .unwrap();
        let calls_before = catalog_calls.load(Ordering::SeqCst);
        time.set(13.);
        loop {
            let screen = render(&mut desktop, vec![], false);
            if frame_shows(&screen, "Incremental remote title") {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "incremental update did not appear: {:?}",
                frame_texts(&screen)
            );
            std::thread::yield_now();
        }
        assert!(catalog_calls.load(Ordering::SeqCst) > calls_before);
        assert_eq!(
            full_page_calls.load(Ordering::SeqCst),
            0,
            "changed private page must be fetched from the delta only"
        );
        let pages = other.list_e2ee_pages_v2().unwrap();
        assert_eq!(
            decrypt_page_content(&pages[0].blob, &page_key, WORKSPACE, PAGE)
                .unwrap()
                .title,
            "Incremental remote title"
        );
    })
    .await;
    server.abort();
    desktop.unwrap();
}

#[cfg(feature = "desktop")]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn encrypted_editor_incremental_catalog_replaces_repeated_issue() {
    use axum::extract::Request;
    use axum::response::IntoResponse;
    use ion_of_notes::credential_store::{CredentialStore, MemoryCredentialStore};
    use ion_of_notes::e2ee::sharing::SharingSession;
    use ion_of_notes::e2ee::{initialize_e2ee_workspace, store_workspace_key};
    use ion_of_notes::model::{
        EncryptedE2eePageInput, Page, derive_page_key, encrypt_page_content,
    };
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };
    use std::time::Instant;

    const WORKSPACE: &str = "remote-encrypted-issue-delta";
    const PAGE: &str = "encrypted-page";
    let mut workspace = Workspace::default();
    workspace.settings.id = WORKSPACE.into();
    workspace.settings.onboarding_completed = true;
    let backing_store = Arc::new(MemoryCredentialStore::default());
    let credentials: Arc<dyn CredentialStore> = backing_store.clone();
    let mut local = Client::new(DesktopApi::Local(Box::new(WorkspaceServer::new(workspace))));
    let setup = initialize_e2ee_workspace(&mut local, WORKSPACE, "m-owner", backing_store.as_ref())
        .unwrap();
    let key = setup.content_key.clone();
    let page_key = derive_page_key(&key, WORKSPACE, PAGE).unwrap();
    let page = Page::new(PAGE, "Issue lifecycle page", "");
    local
        .put_e2ee_page_v2(
            PAGE,
            &EncryptedE2eePageInput {
                blob: encrypt_page_content(&page, &page_key, WORKSPACE).unwrap(),
                expected_revision: Some(0),
            },
        )
        .unwrap();
    SharingSession::new(&mut local, backing_store.as_ref(), WORKSPACE, "m-owner")
        .enable()
        .unwrap();
    store_workspace_key(backing_store.as_ref(), WORKSPACE, &key).unwrap();
    let workspace = local.workspace().unwrap();
    let DesktopApi::Local(local) = local.into_inner() else {
        unreachable!()
    };
    let delta_calls = Arc::new(AtomicUsize::new(0));
    let calls = delta_calls.clone();
    let router = router(*local).layer(axum::middleware::from_fn(
        move |req: Request, next: axum::middleware::Next| {
            let calls = calls.clone();
            async move {
                if req.method() == axum::http::Method::GET
                    && req.uri().path() == "/api/v2/e2ee/catalog"
                {
                    let cursor = calls.fetch_add(1, Ordering::SeqCst) as u64 + 1;
                    let fake = serde_json::json!({
                        "cursor": cursor,
                        "reset_required": false,
                        "changed_pages": [],
                        "mls_pages": [{
                            "page": {
                                "page_id": "ghost-page",
                                "blob": {"version": 1, "nonce": "AAAA", "ciphertext": "AAAA"},
                                "revision": 1,
                                "updated_at": "2026-12-30T00:00:00Z",
                                "updated_by": "m-owner"
                            },
                            "group": {
                                "epoch": 0,
                                "grants": {"m-owner": "Full"},
                                "devices": [],
                                "transitions": [],
                                "save_receipts": [],
                                "history_floor": 0
                            }
                        }],
                        "removed_pages": []
                    });
                    return axum::Json(serde_json::json!({"data": fake, "error": null}))
                        .into_response();
                }
                next.run(req).await
            }
        },
    ));
    let (base, server) = start_router(router).await;
    let desktop = tokio::task::spawn_blocking(move || {
        let ctx = egui::Context::default();
        let creation = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut desktop = ion_of_notes::ui::IonOfNotesApp::with_client(
            &creation,
            None,
            remote_client(&base),
            workspace,
        );
        desktop.set_e2ee_credential_store(credentials);
        let mut frame = eframe::Frame::_new_kittest();
        let time = std::cell::Cell::new(1.);
        let mut render = render_remote_frame(&ctx, &mut frame, &time);
        let deadline = Instant::now() + Duration::from_secs(12);
        loop {
            let screen = render(&mut desktop, vec![], false);
            if frame_shows(&screen, "Issue lifecycle page")
                && frame_shows(&screen, "Refresh encrypted pages")
            {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "initial encrypted page missing: {:?}",
                frame_texts(&screen)
            );
            std::thread::yield_now();
        }
        for _ in 0..20 {
            let _ = render(&mut desktop, vec![], false);
            std::thread::yield_now();
        }
        time.set(7.);
        loop {
            let screen = render(&mut desktop, vec![], false);
            if delta_calls.load(Ordering::SeqCst) >= 1
                && frame_texts(&screen)
                    .iter()
                    .any(|text| text.contains("ghost-page"))
            {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "first incremental issue missing: {:?}",
                frame_texts(&screen)
            );
            std::thread::yield_now();
        }
        time.set(13.);
        loop {
            let _ = render(&mut desktop, vec![], false);
            if delta_calls.load(Ordering::SeqCst) >= 2 {
                break;
            }
            assert!(Instant::now() < deadline, "second incremental poll missing");
            std::thread::yield_now();
        }
        for _ in 0..20 {
            let _ = render(&mut desktop, vec![], false);
            std::thread::yield_now();
        }
        let screen = render(&mut desktop, vec![], false);
        let occurrences = frame_texts(&screen)
            .iter()
            .filter(|text| text.contains("ghost-page"))
            .count();
        assert_eq!(
            occurrences,
            1,
            "repeated issue updates must replace the page issue instead of accumulating: {:?}",
            frame_texts(&screen)
        );
    })
    .await;
    server.abort();
    desktop.unwrap();
}

#[cfg(feature = "desktop")]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn encrypted_editor_resolves_conflicts_by_reloading_or_saving_a_new_page() {
    use ion_of_notes::credential_store::{CredentialStore, MemoryCredentialStore};
    use ion_of_notes::e2ee::{initialize_e2ee_workspace, store_workspace_key};
    use ion_of_notes::model::{
        EncryptedE2eePageInput, Page, decrypt_page_content, derive_page_key, encrypt_page_content,
    };
    use std::sync::Arc;
    use std::time::Instant;

    const WORKSPACE: &str = "remote-encrypted-conflict";
    const PAGE: &str = "encrypted-page";
    let mut workspace = Workspace::default();
    workspace.settings.id = WORKSPACE.into();
    workspace.settings.onboarding_completed = true;
    let mut local = Client::new(DesktopApi::Local(Box::new(WorkspaceServer::new(workspace))));
    let setup = initialize_e2ee_workspace(
        &mut local,
        WORKSPACE,
        "m-owner",
        &MemoryCredentialStore::default(),
    )
    .unwrap();
    let key = setup.content_key.clone();
    let page = Page::new(PAGE, "Base title", "");
    let page_key = derive_page_key(&key, WORKSPACE, PAGE).unwrap();
    local
        .put_e2ee_page_v2(
            PAGE,
            &EncryptedE2eePageInput {
                blob: encrypt_page_content(&page, &page_key, WORKSPACE).unwrap(),
                expected_revision: Some(0),
            },
        )
        .unwrap();
    let credentials: Arc<dyn CredentialStore> = Arc::new(MemoryCredentialStore::default());
    let credentials_check = Arc::clone(&credentials);
    store_workspace_key(credentials.as_ref(), WORKSPACE, &key).unwrap();
    let workspace = local.workspace().unwrap();
    let DesktopApi::Local(local) = local.into_inner() else {
        unreachable!()
    };
    let (base, server) = start_router(router(*local)).await;
    let desktop = tokio::task::spawn_blocking(move || {
        let ctx = egui::Context::default();
        let creation = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut desktop = ion_of_notes::ui::IonOfNotesApp::with_client(
            &creation,
            None,
            remote_client(&base),
            workspace,
        );
        desktop.set_e2ee_credential_store(credentials);
        let mut frame = eframe::Frame::_new_kittest();
        let time = std::cell::Cell::new(1.);
        let mut render = render_remote_frame(&ctx, &mut frame, &time);
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            let screen = render(&mut desktop, vec![], false);
            if frame_shows(&screen, "Base title") && frame_shows(&screen, "Refresh encrypted pages")
            {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "encrypted page did not open: {:?}",
                frame_texts(&screen)
            );
            std::thread::yield_now();
        }

        // A second client saves a newer remote snapshot, then the desktop
        // edits and saves into a conflict.
        let mut other = remote_client(&base);
        let remote_page = Page::new(PAGE, "Remote title", "");
        other
            .put_e2ee_page_v2(
                PAGE,
                &EncryptedE2eePageInput {
                    blob: encrypt_page_content(&remote_page, &page_key, WORKSPACE).unwrap(),
                    expected_revision: Some(1),
                },
            )
            .unwrap();
        type_at_end(&mut render, &mut desktop, "Base title", " local");
        click_desktop(&mut render, &mut desktop, "Save encrypted page");
        loop {
            let screen = render(&mut desktop, vec![], false);
            if frame_shows(&screen, "Resolve encrypted page conflict")
                && frame_shows(&screen, "Compare versions")
            {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "conflict controls missing: {:?}",
                frame_texts(&screen)
            );
            std::thread::yield_now();
        }
        let draft_key =
            ion_of_notes::e2ee::conflict_draft_credential_key(WORKSPACE, "m-owner", PAGE);
        let stored_draft = credentials_check
            .get_private_blob(&draft_key)
            .unwrap()
            .expect("unresolved encrypted conflict draft persisted privately");
        assert!(
            !stored_draft.contains("Base title local"),
            "durable E2EE conflict draft must not contain plaintext"
        );
        click_desktop(&mut render, &mut desktop, "Compare versions");
        let compared = render(&mut desktop, vec![], false);
        assert!(frame_shows(&compared, "Base title local"));
        assert!(frame_shows(&compared, "Remote title"));
        let tree = desktop.accessibility_tree(ctx.content_rect(), 1.0);
        let accessible_text = tree
            .nodes
            .iter()
            .flat_map(|(_, node)| [node.label(), node.value(), node.description()])
            .flatten()
            .collect::<Vec<_>>()
            .join("\n");
        assert!(
            accessible_text.contains("Local draft") && accessible_text.contains("Remote version"),
            "accessible comparison must identify both versions: {accessible_text}"
        );
        assert!(
            accessible_text.contains("Remote title"),
            "accessible comparison must expose the remote version content: {accessible_text}"
        );
        assert!(
            accessible_text.contains("Base title local"),
            "accessible comparison must expose the local draft content: {accessible_text}"
        );
        let (_, save) = tree
            .nodes
            .iter()
            .find(|(_, node)| node.label() == Some("Save encrypted page"))
            .expect("save button");
        assert!(
            save.is_disabled(),
            "accessibility must expose the blocked save"
        );
        let click_accessible = |desktop: &mut ion_of_notes::ui::IonOfNotesApp,
                                ctx: &egui::Context,
                                time: &std::cell::Cell<f64>,
                                label: &str| {
            let tree = desktop.accessibility_tree(ctx.content_rect(), 1.0);
            let id = tree
                .nodes
                .iter()
                .find(|(_, node)| {
                    node.role() == egui::accesskit::Role::Button && node.label() == Some(label)
                })
                .map(|(id, _)| *id)
                .unwrap_or_else(|| panic!("missing accessible button {label}"));
            let request = egui::accesskit::ActionRequest {
                action: egui::accesskit::Action::Click,
                target_tree: egui::accesskit::TreeId::ROOT,
                target_node: id,
                data: None,
            };
            desktop.apply_accessibility_action(&request, ctx.content_rect(), time.get() as f32, ctx)
        };
        assert!(click_accessible(
            &mut desktop,
            &ctx,
            &time,
            "Reload remote version"
        ));
        let confirm_screen = render(&mut desktop, vec![], false);
        assert!(
            frame_shows(&confirm_screen, "Base title local")
                && frame_shows(&confirm_screen, "Resolve encrypted page conflict"),
            "accessible reload must request confirmation instead of discarding the draft: {:?}",
            frame_texts(&confirm_screen)
        );
        assert!(frame_shows(
            &confirm_screen,
            "Discard local changes and load the remote version?"
        ));
        assert!(frame_shows(
            &confirm_screen,
            "Confirm reload remote version"
        ));
        assert!(click_accessible(&mut desktop, &ctx, &time, "Cancel"));
        let cancelled = render(&mut desktop, vec![], false);
        assert!(frame_shows(&cancelled, "Base title local"));
        assert!(!frame_shows(
            &cancelled,
            "Discard local changes and load the remote version?"
        ));
        click_desktop(&mut render, &mut desktop, "Save encrypted page");
        let after_save = render(&mut desktop, vec![], false);
        assert!(frame_shows(&after_save, "Resolve encrypted page conflict"));
        desktop.open_encryption_settings();
        loop {
            let screen = render(&mut desktop, vec![], false);
            if frame_shows(&screen, "Lock workspace") {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "settings did not open: {:?}",
                frame_texts(&screen)
            );
            std::thread::yield_now();
        }
        click_desktop(&mut render, &mut desktop, "Lock workspace");
        let blocked = render(&mut desktop, vec![], false);
        assert!(
            frame_shows(
                &blocked,
                "Resolve the encrypted page conflict before locking."
            ),
            "lock must report the conflict: {:?}",
            frame_texts(&blocked)
        );
        let original = other.list_e2ee_pages_v2().unwrap().remove(0);
        assert_eq!(original.revision, 2);
        assert_eq!(
            decrypt_page_content(&original.blob, &page_key, WORKSPACE, PAGE)
                .unwrap()
                .title,
            "Remote title"
        );
        click_desktop(&mut render, &mut desktop, "×");
        let preserved = render(&mut desktop, vec![], false);
        assert!(frame_shows(&preserved, "Base title local"));
        assert!(frame_shows(&preserved, "Remote title"));
        click_desktop(&mut render, &mut desktop, "Reload remote version");
        let confirming = render(&mut desktop, vec![], false);
        assert!(frame_shows(
            &confirming,
            "Discard local changes and load the remote version?"
        ));
        click_desktop(&mut render, &mut desktop, "Confirm reload remote version");
        loop {
            let screen = render(&mut desktop, vec![], false);
            if !frame_shows(&screen, "Resolve encrypted page conflict")
                && frame_shows(&screen, "Remote title")
            {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "remote version did not replace the draft: {:?}",
                frame_texts(&screen)
            );
            std::thread::yield_now();
        }
        assert!(
            credentials_check
                .get_private_blob(&draft_key)
                .unwrap()
                .is_none(),
            "resolving the conflict removes the persisted encrypted draft"
        );
        let pages = other.list_e2ee_pages_v2().unwrap();
        assert_eq!(pages[0].revision, 2);
        assert_eq!(
            decrypt_page_content(&pages[0].blob, &page_key, WORKSPACE, PAGE)
                .unwrap()
                .title,
            "Remote title"
        );

        // Second conflict: preserve the local draft as an independent page.
        let remote_second = Page::new(PAGE, "Remote second", "");
        other
            .put_e2ee_page_v2(
                PAGE,
                &EncryptedE2eePageInput {
                    blob: encrypt_page_content(&remote_second, &page_key, WORKSPACE).unwrap(),
                    expected_revision: Some(2),
                },
            )
            .unwrap();
        type_at_end(&mut render, &mut desktop, "Remote title", " local");
        click_desktop(&mut render, &mut desktop, "Save encrypted page");
        loop {
            let screen = render(&mut desktop, vec![], false);
            if frame_shows(&screen, "Resolve encrypted page conflict")
                && frame_shows(&screen, "Save draft as new page")
            {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "second conflict controls missing: {:?}",
                frame_texts(&screen)
            );
            std::thread::yield_now();
        }
        click_desktop(&mut render, &mut desktop, "Compare versions");
        let compared = render(&mut desktop, vec![], false);
        assert!(frame_shows(&compared, "Remote title local"));
        assert!(frame_shows(&compared, "Remote second"));
        click_desktop(&mut render, &mut desktop, "Save draft as new page");
        let after_copy = render(&mut desktop, vec![], false);
        assert!(frame_shows(&after_copy, "Remote title local"));
        assert!(!frame_shows(&after_copy, "Resolve encrypted page conflict"));
        let pending_copies = ion_of_notes::e2ee::list_conflict_copies_pending(
            credentials_check.as_ref(),
            WORKSPACE,
            "m-owner",
        )
        .unwrap();
        assert!(
            pending_copies.contains(&PAGE.to_string()),
            "save-as-copy must be durably pending before the copy is persisted"
        );
        assert!(
            credentials_check
                .get_private_blob(&draft_key)
                .unwrap()
                .is_some(),
            "original encrypted conflict draft must remain until the copy is durable"
        );
        render(&mut desktop, vec![], true);
        loop {
            let screen = render(&mut desktop, vec![], false);
            if screen.viewport_output[&egui::ViewportId::ROOT]
                .commands
                .contains(&egui::ViewportCommand::Close)
            {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "desktop did not finish saving the copied draft"
            );
            std::thread::yield_now();
        }
        let mut verify = remote_client(&base);
        let pages = verify.list_e2ee_pages_v2().unwrap();
        assert_eq!(
            pages.len(),
            2,
            "original remote page plus independent draft"
        );
        let pending_copies = ion_of_notes::e2ee::list_conflict_copies_pending(
            credentials_check.as_ref(),
            WORKSPACE,
            "m-owner",
        )
        .unwrap();
        assert!(
            pending_copies.is_empty(),
            "durable copy confirmation must clear the pending-copy recovery index"
        );
        assert!(
            credentials_check
                .get_private_blob(&draft_key)
                .unwrap()
                .is_none(),
            "original draft is removed only after durable copy confirmation"
        );
        let original = pages.iter().find(|page| page.page_id == PAGE).unwrap();
        assert_eq!(original.revision, 3);
        assert_eq!(
            decrypt_page_content(&original.blob, &page_key, WORKSPACE, PAGE)
                .unwrap()
                .title,
            "Remote second"
        );
        let copy = pages.iter().find(|page| page.page_id != PAGE).unwrap();
        let copy_key = derive_page_key(&key, WORKSPACE, &copy.page_id).unwrap();
        assert_eq!(
            decrypt_page_content(&copy.blob, &copy_key, WORKSPACE, &copy.page_id)
                .unwrap()
                .title,
            "Remote title local"
        );
    })
    .await;
    server.abort();
    desktop.unwrap();
}

#[cfg(feature = "desktop")]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn encrypted_sharing_requires_a_saved_confirmed_revision() {
    use ion_of_notes::credential_store::{CredentialStore, MemoryCredentialStore};
    use ion_of_notes::e2ee::sharing::MlsPackage;
    use ion_of_notes::e2ee::{
        initialize_e2ee_workspace, load_active_device_identity, load_mls_device,
        store_workspace_key,
    };
    use ion_of_notes::model::{
        DeviceIdentity, DeviceRecord, EncryptedE2eePageInput, MlsDevice, Page, derive_page_key,
        encrypt_page_content, now_iso, validate_mls_key_package,
    };
    use std::sync::Arc;
    use std::time::Instant;

    const WORKSPACE: &str = "remote-share-confirmed";
    const PAGE: &str = "encrypted-page";
    let mut workspace = Workspace::default();
    workspace.settings.id = WORKSPACE.into();
    workspace.settings.onboarding_completed = true;
    let mut collab = CollabState::new();
    let guest_identity =
        DeviceIdentity::generate(WORKSPACE, "m-guest-1", "guest-device", "Guest").unwrap();
    let guest_enrollment = guest_identity.enrollment(None).unwrap();
    let guest_record = DeviceRecord {
        workspace_id: WORKSPACE.into(),
        member_id: "m-guest-1".into(),
        device_id: guest_enrollment.device_id.clone(),
        label: guest_enrollment.label.clone(),
        signing_key: guest_enrollment.signing_key.clone(),
        hpke_key: guest_enrollment.hpke_key.clone(),
        created_at: now_iso(),
        self_signature: guest_enrollment.self_signature.clone(),
        approved_by: None,
        approval_signature: None,
        revoked_at: None,
        revoked_by: None,
        revocation_signature: None,
        key_envelope: None,
        trusted_at: Some(now_iso()),
        trusted_by: Some(guest_enrollment.device_id.clone()),
    };
    let guest_package = MlsDevice::new(guest_identity)
        .generate_key_package()
        .unwrap();
    let guest_reference = validate_mls_key_package(&guest_record, &guest_package).unwrap();
    collab.e2ee_devices.push(guest_record);
    collab.mls_packages.insert(
        guest_enrollment.device_id.clone(),
        MlsPackage {
            device_id: guest_enrollment.device_id.clone(),
            reference: guest_reference,
            package: guest_package,
        },
    );
    let server = WorkspaceServer::with_stores(workspace, collab, NoStore, NoCollabStore);
    let mut local = Client::new(DesktopApi::Local(Box::new(server)));
    let credentials = Arc::new(MemoryCredentialStore::default());
    let setup =
        initialize_e2ee_workspace(&mut local, WORKSPACE, "m-owner", credentials.as_ref()).unwrap();
    let key = setup.content_key.clone();
    store_workspace_key(credentials.as_ref(), WORKSPACE, &key).unwrap();
    let page = Page::new(PAGE, "Share base", "");
    let page_key = derive_page_key(&key, WORKSPACE, PAGE).unwrap();
    local
        .put_e2ee_page_v2(
            PAGE,
            &EncryptedE2eePageInput {
                blob: encrypt_page_content(&page, &page_key, WORKSPACE).unwrap(),
                expected_revision: Some(0),
            },
        )
        .unwrap();
    let workspace = local.workspace().unwrap();
    let DesktopApi::Local(local) = local.into_inner() else {
        unreachable!()
    };
    let (base, server) = start_router(router(*local)).await;
    let desktop_credentials: Arc<dyn CredentialStore> = credentials.clone();
    let desktop = tokio::task::spawn_blocking(move || {
        let ctx = egui::Context::default();
        let creation = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut desktop = ion_of_notes::ui::IonOfNotesApp::with_client(
            &creation,
            None,
            remote_client(&base),
            workspace,
        );
        desktop.set_e2ee_credential_store(desktop_credentials);
        let mut frame = eframe::Frame::_new_kittest();
        let time = std::cell::Cell::new(1.);
        let mut render = render_remote_frame(&ctx, &mut frame, &time);
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            let screen = render(&mut desktop, vec![], false);
            if frame_shows(&screen, "Share base") && frame_shows(&screen, "Refresh encrypted pages")
            {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "encrypted page did not open: {:?}",
                frame_texts(&screen)
            );
            std::thread::yield_now();
        }
        type_at_end(&mut render, &mut desktop, "Share base", " draft");
        click_desktop(&mut render, &mut desktop, "Share");
        loop {
            let screen = render(&mut desktop, vec![], false);
            if frame_shows(&screen, "Encrypted page access")
                && frame_shows(&screen, "Sharing revision: 1")
                && frame_shows(&screen, "Save the encrypted page before changing access.")
            {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "access panel did not report unsaved draft: {:?}",
                frame_texts(&screen)
            );
            std::thread::yield_now();
        }
        // Disabled sharing controls cannot create a group from the draft.
        click_desktop(&mut render, &mut desktop, "Choose a workspace member");
        let blocked = render(&mut desktop, vec![], false);
        assert!(!frame_shows(&blocked, "Alex Rivera"));
        let mut server_probe = remote_client(&base);
        assert!(server_probe.list_mls_pages_v2().unwrap().is_empty());

        click_desktop(&mut render, &mut desktop, "Save encrypted page");
        loop {
            let screen = render(&mut desktop, vec![], false);
            if frame_shows(&screen, "Sharing revision: 2")
                && !frame_shows(&screen, "Save the encrypted page before changing access.")
            {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "saved revision did not unlock sharing: {:?}",
                frame_texts(&screen)
            );
            std::thread::yield_now();
        }
        click_desktop(&mut render, &mut desktop, "Choose a workspace member");
        click_desktop(&mut render, &mut desktop, "Alex Rivera");
        click_desktop(&mut render, &mut desktop, "Apply encrypted access");
        loop {
            let screen = render(&mut desktop, vec![], false);
            if frame_shows(&screen, "Sharing revision: 3")
                && !frame_shows(&screen, "Save the encrypted page before changing access.")
            {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "sharing did not complete: {:?}",
                frame_texts(&screen)
            );
            std::thread::yield_now();
        }
        let mut verify = remote_client(&base);
        let shared = verify.list_mls_pages_v2().unwrap();
        assert_eq!(shared.len(), 1);
        assert_eq!(shared[0].page.revision, 3);
        assert_eq!(
            shared[0].group.grants.get("m-guest-1").copied(),
            Some(Access::View)
        );
        let owner_identity =
            load_active_device_identity(credentials.as_ref(), WORKSPACE, "m-owner")
                .unwrap()
                .unwrap();
        let owner_device = load_mls_device(credentials.as_ref(), owner_identity).unwrap();
        let shared_page = owner_device.open_group_page(&shared[0].page).unwrap();
        assert_eq!(shared_page.title, "Share base draft");
    })
    .await;
    server.abort();
    desktop.unwrap();
}

#[cfg(feature = "desktop")]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn device_revocation_shows_impact_and_allows_emergency_confirmation() {
    use ion_of_notes::credential_store::{CredentialStore, MemoryCredentialStore};
    use ion_of_notes::e2ee::initialize_e2ee_workspace;
    use ion_of_notes::e2ee::sharing::MlsGroupState;
    use ion_of_notes::model::{DeviceIdentity, DeviceRecord, now_iso};
    use std::collections::{BTreeMap, BTreeSet};
    use std::sync::Arc;
    use std::time::Instant;

    const WORKSPACE: &str = "remote-revoke-impact";
    let mut workspace = Workspace::default();
    workspace.settings.id = WORKSPACE.into();
    workspace.settings.onboarding_completed = true;
    let server =
        WorkspaceServer::with_stores(workspace, CollabState::new(), NoStore, NoCollabStore);
    let mut local = Client::new(DesktopApi::Local(Box::new(server)));
    let credentials = Arc::new(MemoryCredentialStore::default());
    initialize_e2ee_workspace(&mut local, WORKSPACE, "m-owner", credentials.as_ref()).unwrap();
    let identity =
        DeviceIdentity::generate(WORKSPACE, "m-owner", "owner-group", "Owner group").unwrap();
    let enrollment = identity.enrollment(None).unwrap();
    let DesktopApi::Local(mut server) = local.into_inner() else {
        unreachable!()
    };
    server.collab.e2ee_devices.push(DeviceRecord {
        workspace_id: WORKSPACE.into(),
        member_id: "m-owner".into(),
        device_id: enrollment.device_id.clone(),
        label: "Owner group".into(),
        signing_key: enrollment.signing_key,
        hpke_key: enrollment.hpke_key,
        self_signature: enrollment.self_signature,
        created_at: now_iso(),
        approved_by: None,
        approval_signature: None,
        revoked_at: None,
        revoked_by: None,
        revocation_signature: None,
        key_envelope: None,
        trusted_at: Some(now_iso()),
        trusted_by: Some(enrollment.device_id),
    });
    server.collab.mls_pages.insert(
        "p-losing".into(),
        MlsGroupState {
            epoch: 1,
            grants: BTreeMap::from([("m-owner".into(), Access::Full)]),
            devices: BTreeSet::from(["owner-group".into()]),
            transitions: Vec::new(),
            save_receipts: Vec::new(),
            history_floor: 0,
        },
    );
    let workspace = server.workspace.clone();
    let (base, server) = start_router(router(*server)).await;
    let desktop_credentials: Arc<dyn CredentialStore> = credentials;
    let desktop = tokio::task::spawn_blocking(move || {
        let ctx = egui::Context::default();
        let creation = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut desktop = ion_of_notes::ui::IonOfNotesApp::with_client(
            &creation,
            None,
            remote_client(&base),
            workspace,
        );
        desktop.set_e2ee_credential_store(desktop_credentials);
        desktop.open_encryption_settings();
        let mut frame = eframe::Frame::_new_kittest();
        let time = std::cell::Cell::new(1.);
        let mut render =
            render_remote_frame_sized(&ctx, &mut frame, &time, egui::vec2(1322.0, 861.0));
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            let screen = render(&mut desktop, vec![], false);
            let texts = frame_texts(&screen);
            if texts.iter().any(|text| text.contains("Owner group"))
                && frame_shows(&screen, "Revoke device")
            {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "device list did not load: {:?}",
                frame_texts(&screen)
            );
            std::thread::yield_now();
        }
        click_desktop(&mut render, &mut desktop, "Revoke device");
        loop {
            let screen = render(&mut desktop, vec![], false);
            let texts = frame_texts(&screen);
            if texts
                .iter()
                .any(|text| text.contains("1 will lose the only administering device"))
                && frame_shows(&screen, "Confirm device revocation")
            {
                assert!(texts.iter().any(|text| {
                    text.contains("Revoking this device affects 1 shared encrypted pages")
                }));
                break;
            }
            assert!(
                Instant::now() < deadline,
                "revocation impact missing: {:?}",
                frame_texts(&screen)
            );
            std::thread::yield_now();
        }
        click_desktop(&mut render, &mut desktop, "Confirm device revocation");
        loop {
            let _ = render(&mut desktop, vec![], false);
            std::thread::sleep(Duration::from_millis(200));
            let devices = remote_client(&base).list_e2ee_devices_v2().unwrap();
            if devices
                .iter()
                .find(|device| device.device_id == "owner-group")
                .is_some_and(|device| device.revoked_at.is_some())
            {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "emergency revocation did not complete"
            );
        }
    })
    .await;
    server.abort();
    desktop.unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn mls_delivery_routes_roundtrip_over_http() {
    use ion_of_notes::e2ee::sharing::{MlsAction, MlsRequest};
    use ion_of_notes::model::{DeviceIdentity, MlsDevice, WorkspaceContentMode};

    let mut workspace = Workspace::default();
    workspace.settings.id = "mls-http".into();
    workspace.settings.content_mode = WorkspaceContentMode::E2ee;
    let (base, server) = start_server(WorkspaceServer::new(workspace)).await;
    let result = tokio::task::spawn_blocking(move || {
        let mut client = remote_client(&base);
        let identity = DeviceIdentity::generate("mls-http", "m-owner", "laptop", "Laptop").unwrap();
        client
            .enroll_e2ee_device_v2(&identity.enrollment(None).unwrap())
            .unwrap();
        let device = MlsDevice::new(identity);
        let package = device.generate_key_package().unwrap();
        let request = MlsRequest::sign(
            device.identity(),
            MlsAction::PublishPackage {
                package: package.clone(),
            },
        )
        .unwrap();
        assert!(client.mutate_mls_v2(&request).unwrap().is_none());
        let packages = client.list_mls_packages_v2().unwrap();
        assert_eq!(packages.len(), 1);
        assert_eq!(packages[0].package, package);
        assert!(client.list_mls_pages_v2().unwrap().is_empty());
    })
    .await;
    server.abort();
    result.unwrap();
}

#[cfg(feature = "desktop")]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn mls_recipient_enables_shared_pages_for_authenticated_member_over_http() {
    use ion_of_notes::collab::Member;
    use ion_of_notes::credential_store::MemoryCredentialStore;
    use ion_of_notes::e2ee::load_active_device_identity;
    use ion_of_notes::model::WorkspaceContentMode;
    use std::{sync::Arc, time::Instant};

    let mut workspace = Workspace::default();
    workspace.settings.id = "mls-remote-reader".into();
    workspace.settings.onboarding_completed = true;
    workspace.settings.content_mode = WorkspaceContentMode::E2ee;
    let mut collab = CollabState::new();
    let reader = Member::new(
        "m-reader",
        "Remote reader",
        "reader@example.test",
        Role::Member,
    );
    let auth = MemoryAuthStore::default();
    auth.upsert_account(&Account {
        id: "remote-reader-account".into(),
        member_id: reader.id.clone(),
        email: reader.email.clone(),
        password_hash: hash_password("secret").unwrap(),
        created_at: now_iso(),
    })
    .unwrap();
    collab.members.push(reader);
    let server = WorkspaceServer::with_stores_and_auth(
        workspace.clone(),
        collab,
        NoStore,
        NoCollabStore,
        auth,
    );
    let (base, handle) = start_server(server).await;
    let result = tokio::task::spawn_blocking(move || {
        let session = login(&base, "reader@example.test", "secret").unwrap();
        let remote = RemoteApi::connect(&base, &session.token).unwrap();
        let client = Client::with_token(DesktopApi::Remote(remote), session.token.clone());
        let ctx = egui::Context::default();
        let creation = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut desktop = ion_of_notes::ui::IonOfNotesApp::with_client(
            &creation,
            None,
            client,
            workspace.clone(),
        );
        let credentials = Arc::new(MemoryCredentialStore::default());
        desktop.set_e2ee_credential_store(credentials.clone());
        let mut frame = eframe::Frame::_new_kittest();
        let time = std::cell::Cell::new(1.);
        let mut render = render_remote_frame(&ctx, &mut frame, &time);
        render(&mut desktop, vec![], false);
        let screen = render(&mut desktop, vec![], false);
        let (_, target) = screen
            .shapes
            .iter()
            .find_map(|shape| title_center(&shape.shape, "Enable shared encrypted pages"))
            .unwrap();
        for pressed in [true, false] {
            render(
                &mut desktop,
                vec![
                    egui::Event::PointerMoved(target),
                    egui::Event::PointerButton {
                        pos: target,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
                false,
            );
        }
        let deadline = Instant::now() + Duration::from_secs(6);
        loop {
            let screen = render(&mut desktop, vec![], false);
            if frame_shows(&screen, "Refresh encrypted pages") {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "shared pages did not open: {:?}",
                frame_texts(&screen)
            );
            std::thread::yield_now();
        }
        let identity =
            load_active_device_identity(credentials.as_ref(), "mls-remote-reader", "m-reader")
                .unwrap()
                .unwrap();
        let mut probe =
            Client::with_token(RemoteRest::connect(&base, &session.token), &session.token);
        let packages = probe.list_mls_packages_v2().unwrap();
        assert_eq!(packages.len(), 1);
        assert_eq!(packages[0].device_id, identity.device_id);
        assert!(
            load_active_device_identity(credentials.as_ref(), "mls-remote-reader", "m-owner")
                .unwrap()
                .is_none()
        );

        let remote = RemoteApi::connect(&base, &session.token).unwrap();
        let client = Client::with_token(DesktopApi::Remote(remote), &session.token);
        let ctx = egui::Context::default();
        let creation = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut second =
            ion_of_notes::ui::IonOfNotesApp::with_client(&creation, None, client, workspace);
        let second_credentials = Arc::new(MemoryCredentialStore::default());
        second.set_e2ee_credential_store(second_credentials.clone());
        let mut frame = eframe::Frame::_new_kittest();
        let mut render = render_remote_frame(&ctx, &mut frame, &time);
        render(&mut second, vec![], false);
        let mut click = |desktop: &mut ion_of_notes::ui::IonOfNotesApp, label: &str| {
            let screen = render(desktop, vec![], false);
            let (_, target) = screen
                .shapes
                .iter()
                .find_map(|shape| title_center(&shape.shape, label))
                .unwrap_or_else(|| panic!("missing {label}: {:?}", frame_texts(&screen)));
            for pressed in [true, false] {
                render(
                    desktop,
                    vec![
                        egui::Event::PointerMoved(target),
                        egui::Event::PointerButton {
                            pos: target,
                            button: egui::PointerButton::Primary,
                            pressed,
                            modifiers: egui::Modifiers::NONE,
                        },
                    ],
                    false,
                );
            }
        };
        click(&mut second, "Enable shared encrypted pages");
        let deadline = Instant::now() + Duration::from_secs(6);
        loop {
            let screen = render(&mut second, vec![], false);
            if frame_texts(&screen)
                .iter()
                .any(|text| text.contains("requires approval by an active device"))
            {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "second device did not reach pairing: {:?}",
                frame_texts(&screen)
            );
            std::thread::yield_now();
        }
        second.open_encryption_settings();
        render(&mut second, vec![], false);
        let screen = render(&mut second, vec![], false);
        let (_, target) = screen
            .shapes
            .iter()
            .find_map(|shape| title_center(&shape.shape, "Copy pairing request"))
            .unwrap_or_else(|| panic!("pairing control missing: {:?}", frame_texts(&screen)));
        render(&mut second, vec![egui::Event::PointerMoved(target)], false);
        let mut copied = None;
        for pressed in [true, false] {
            let screen = render(
                &mut second,
                vec![egui::Event::PointerButton {
                    pos: target,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                }],
                false,
            );
            copied = copied.or_else(|| {
                screen
                    .platform_output
                    .commands
                    .into_iter()
                    .find_map(|command| match command {
                        egui::OutputCommand::CopyText(text) => Some(text),
                        _ => None,
                    })
            });
        }
        let text = copied.unwrap_or_else(|| panic!("pairing request was not copied at {target:?}"));
        let request: ion_of_notes::model::DeviceEnrollmentInput =
            serde_json::from_str(&text).unwrap();
        assert_eq!(
            request.device_id,
            load_active_device_identity(
                second_credentials.as_ref(),
                "mls-remote-reader",
                "m-reader"
            )
            .unwrap()
            .unwrap()
            .device_id
        );
        assert!(
            load_active_device_identity(
                second_credentials.as_ref(),
                "mls-remote-reader",
                "m-owner"
            )
            .unwrap()
            .is_none()
        );
    })
    .await;
    handle.abort();
    result.unwrap();
}

#[cfg(feature = "desktop")]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn remote_crdt_update_failure_is_retried_until_saved() {
    use axum::{extract::Request, http::StatusCode, middleware::Next, response::IntoResponse};
    use std::sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    };
    use std::time::Instant;

    let mut workspace = Workspace::seed("remote-crdt-retry");
    workspace.page_mut("p-home").expect("home").title = "Remote CRDT retry".into();
    let attempts = Arc::new(AtomicUsize::new(0));
    let syncs = Arc::new(AtomicUsize::new(0));
    let offline = Arc::new(AtomicBool::new(false));
    let gate = Arc::clone(&attempts);
    let sync_gate = Arc::clone(&syncs);
    let offline_gate = Arc::clone(&offline);
    let app = router(WorkspaceServer::new(workspace.clone())).layer(axum::middleware::from_fn(
        move |request: Request, next: Next| {
            let gate = Arc::clone(&gate);
            let sync_gate = Arc::clone(&sync_gate);
            let offline = Arc::clone(&offline_gate);
            async move {
                let path = request.uri().path().to_string();
                if path == "/api/v2/crdt/sync" {
                    sync_gate.fetch_add(1, Ordering::SeqCst);
                }
                let writes = path == "/api/v2/crdt/update"
                    || path.starts_with("/api/pages/")
                    || path.starts_with("/api/v2/pages/");
                if writes {
                    gate.fetch_add(1, Ordering::SeqCst);
                }
                if offline.load(Ordering::SeqCst) && writes {
                    return StatusCode::SERVICE_UNAVAILABLE.into_response();
                }
                next.run(request).await
            }
        },
    ));
    let (base, server) = start_router(app).await;
    let check_base = base.clone();
    let observed_attempts = Arc::clone(&attempts);
    let observed_syncs = Arc::clone(&syncs);
    let offline_control = Arc::clone(&offline);
    let saved = tokio::task::spawn_blocking(move || {
        let ctx = egui::Context::default();
        let creation = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut frame = eframe::Frame::_new_kittest();
        let mut desktop = ion_of_notes::ui::IonOfNotesApp::with_client(
            &creation,
            None,
            remote_client(&base),
            workspace,
        );
        desktop.connect_server_with_token(base.clone(), "owner-token".into());
        let time = std::cell::Cell::new(1.0);
        let mut render = render_remote_frame(&ctx, &mut frame, &time);
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            let screen = render(&mut desktop, vec![], false);
            if frame_shows(&screen, "Remote CRDT retry") && frame_shows(&screen, "Overview") {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "remote workspace did not render: {:?}",
                frame_texts(&screen)
            );
            std::thread::yield_now();
        }
        loop {
            let _ = render(&mut desktop, vec![], false);
            if observed_syncs.load(Ordering::SeqCst) > 0 && !desktop.remote_crdt_syncing() {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "initial CRDT sync did not complete"
            );
            std::thread::yield_now();
        }
        for _ in 0..4 {
            render(&mut desktop, vec![], false);
        }
        offline_control.store(true, Ordering::SeqCst);
        type_at_end(&mut render, &mut desktop, "Overview", " offline");
        time.set(7.0);
        render(&mut desktop, vec![], false);
        time.set(13.0);
        loop {
            let screen = render(&mut desktop, vec![], false);
            if frame_shows(&screen, "Could not save all edits. Retrying.") {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "save failure was not reported: {:?}",
                frame_texts(&screen)
            );
            std::thread::yield_now();
        }
        assert!(
            observed_attempts.load(Ordering::SeqCst) >= 1,
            "no write was attempted while offline"
        );
        offline_control.store(false, Ordering::SeqCst);
        time.set(19.0);
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            let screen = render(&mut desktop, vec![], false);
            if !frame_shows(&screen, "Could not save all edits. Retrying.") {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "the failed edit was never retried: {:?}",
                frame_texts(&screen)
            );
            std::thread::yield_now();
        }
        let page = remote_client(&check_base)
            .get_page("p-home")
            .expect("read page");
        let text = page
            .blocks
            .iter()
            .find(|block| block.text.starts_with("Overview"))
            .map(|block| block.text.clone())
            .unwrap_or_default();
        assert_eq!(text, "Overview offline");
    })
    .await;
    server.abort();
    saved.expect("desktop task");
}

#[cfg(feature = "desktop")]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn remote_structural_crdt_update_failure_is_retried_until_saved() {
    use axum::{extract::Request, http::StatusCode, middleware::Next, response::IntoResponse};
    use std::sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    };
    use std::time::Instant;

    fn text_left_center(shape: &egui::Shape, label: &str) -> Option<egui::Pos2> {
        match shape {
            egui::Shape::Vec(shapes) => shapes
                .iter()
                .filter_map(|child| text_left_center(child, label))
                .next(),
            egui::Shape::Text(text) if text.galley.text() == label => {
                Some(text.pos + egui::vec2(0.0, text.galley.size().y * 0.5))
            }
            _ => None,
        }
    }

    let workspace = Workspace::seed("remote-crdt-structural-retry");
    let offline = Arc::new(AtomicBool::new(false));
    let offline_gate = Arc::clone(&offline);
    let app = router(WorkspaceServer::new(workspace.clone())).layer(axum::middleware::from_fn(
        move |request: Request, next: Next| {
            let offline = Arc::clone(&offline_gate);
            async move {
                let path = request.uri().path().to_string();
                let writes = path == "/api/v2/crdt/update"
                    || path.starts_with("/api/pages/")
                    || path.starts_with("/api/v2/pages/");
                if offline.load(Ordering::SeqCst) && writes {
                    return StatusCode::SERVICE_UNAVAILABLE.into_response();
                }
                next.run(request).await
            }
        },
    ));
    let (base, server) = start_router(app).await;
    let check_base = base.clone();
    let offline_control = Arc::clone(&offline);
    let saved = tokio::task::spawn_blocking(move || {
        let ctx = egui::Context::default();
        let creation = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut frame = eframe::Frame::_new_kittest();
        let mut desktop = ion_of_notes::ui::IonOfNotesApp::with_client(
            &creation,
            None,
            remote_client(&base),
            workspace,
        );
        let time = std::cell::Cell::new(1.0);
        let mut render = render_remote_frame(&ctx, &mut frame, &time);
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            let screen = render(&mut desktop, vec![], false);
            if frame_shows(&screen, "Getting Started") {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "remote workspace did not render: {:?}",
                frame_texts(&screen)
            );
            std::thread::yield_now();
        }
        click_desktop(&mut render, &mut desktop, "Getting Started");
        loop {
            let screen = render(&mut desktop, vec![], false);
            if frame_shows(&screen, "Rename this page") {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "todo page did not open: {:?}",
                frame_texts(&screen)
            );
            std::thread::yield_now();
        }
        let screen = render(&mut desktop, vec![], false);
        let (_, text_pos) = screen
            .shapes
            .iter()
            .find_map(|shape| {
                text_left_center(&shape.shape, "Rename this page").map(|pos| (0, pos))
            })
            .expect("todo label");
        let checkbox = text_pos - egui::vec2(16.0, 0.0);
        for pressed in [true, false] {
            render(
                &mut desktop,
                vec![
                    egui::Event::PointerMoved(checkbox),
                    egui::Event::PointerButton {
                        pos: checkbox,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
                false,
            );
        }
        offline_control.store(true, Ordering::SeqCst);
        time.set(7.0);
        render(&mut desktop, vec![], false);
        time.set(13.0);
        loop {
            let screen = render(&mut desktop, vec![], false);
            if frame_shows(&screen, "Could not save all edits. Retrying.") {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "structural save failure was not reported: {:?}",
                frame_texts(&screen)
            );
            std::thread::yield_now();
        }
        offline_control.store(false, Ordering::SeqCst);
        time.set(19.0);
        loop {
            let screen = render(&mut desktop, vec![], false);
            if !frame_shows(&screen, "Could not save all edits. Retrying.") {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "the failed structural update was never retried: {:?}",
                frame_texts(&screen)
            );
            std::thread::yield_now();
        }
        let page = remote_client(&check_base)
            .get_page("p-start")
            .expect("read page");
        let checked = page
            .blocks
            .iter()
            .find(|block| block.id == "s4")
            .map(|block| block.checked)
            .unwrap_or(false);
        assert!(checked, "server never received the todo toggle");
    })
    .await;
    server.abort();
    saved.expect("desktop task");
}

#[cfg(feature = "desktop")]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn remote_offline_text_edit_merges_with_concurrent_remote_edit() {
    use axum::{extract::Request, http::StatusCode, middleware::Next, response::IntoResponse};
    use std::sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    };
    use std::time::Instant;

    let mut workspace = Workspace::seed("remote-conflict-merge");
    workspace.page_mut("p-home").expect("home").title = "Remote conflict merge".into();
    let offline = Arc::new(AtomicBool::new(false));
    let syncs = Arc::new(AtomicUsize::new(0));
    let offline_gate = Arc::clone(&offline);
    let sync_gate = Arc::clone(&syncs);
    let app = router(WorkspaceServer::new(workspace.clone())).layer(axum::middleware::from_fn(
        move |request: Request, next: Next| {
            let offline = Arc::clone(&offline_gate);
            let sync_gate = Arc::clone(&sync_gate);
            async move {
                let path = request.uri().path().to_string();
                if path == "/api/v2/crdt/sync" {
                    sync_gate.fetch_add(1, Ordering::SeqCst);
                }
                if offline.load(Ordering::SeqCst) && path == "/api/v2/crdt/update" {
                    return StatusCode::SERVICE_UNAVAILABLE.into_response();
                }
                next.run(request).await
            }
        },
    ));
    let (base, server) = start_router(app).await;
    let check_base = base.clone();
    let other_base = base.clone();
    let offline_control = Arc::clone(&offline);
    let observed_syncs = Arc::clone(&syncs);
    let saved = tokio::task::spawn_blocking(move || {
        let ctx = egui::Context::default();
        let creation = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut frame = eframe::Frame::_new_kittest();
        let mut desktop = ion_of_notes::ui::IonOfNotesApp::with_client(
            &creation,
            None,
            remote_client(&base),
            workspace,
        );
        desktop.connect_server_with_token(base.clone(), "owner-token".into());
        let time = std::cell::Cell::new(1.0);
        let mut render = render_remote_frame(&ctx, &mut frame, &time);
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            let screen = render(&mut desktop, vec![], false);
            if frame_shows(&screen, "Remote conflict merge") && frame_shows(&screen, "Overview") {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "remote workspace did not render: {:?}",
                frame_texts(&screen)
            );
            std::thread::yield_now();
        }
        loop {
            let _ = render(&mut desktop, vec![], false);
            if observed_syncs.load(Ordering::SeqCst) > 0 && !desktop.remote_crdt_syncing() {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "initial CRDT sync did not complete"
            );
            std::thread::yield_now();
        }
        for _ in 0..4 {
            render(&mut desktop, vec![], false);
        }
        offline_control.store(true, Ordering::SeqCst);
        type_at_end(&mut render, &mut desktop, "Overview", " Tablet");
        let deadline = Instant::now() + Duration::from_secs(10);
        time.set(7.0);
        render(&mut desktop, vec![], false);
        time.set(13.0);
        loop {
            let screen = render(&mut desktop, vec![], false);
            if frame_shows(&screen, "Could not save all edits. Retrying.") {
                assert!(
                    frame_shows(&screen, "Overview Tablet"),
                    "local offline text was not appended at end: {:?}",
                    frame_texts(&screen)
                );
                break;
            }
            assert!(
                Instant::now() < deadline,
                "offline edit failure was not reported: {:?}",
                frame_texts(&screen)
            );
            std::thread::yield_now();
        }
        let mut other = remote_client(&other_base);
        let mut remote_page = other.get_page("p-home").expect("remote page");
        remote_page
            .blocks
            .iter_mut()
            .find(|block| block.id == "h2")
            .expect("heading")
            .apply_plain_text("Server Overview");
        other.update_page(&remote_page).expect("remote update");
        offline_control.store(false, Ordering::SeqCst);
        time.set(19.0);
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            let screen = render(&mut desktop, vec![], false);
            if !frame_shows(&screen, "Could not save all edits. Retrying.") {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "offline edit was not retried after reconnect: {:?}",
                frame_texts(&screen)
            );
            std::thread::yield_now();
        }
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            let screen = render(&mut desktop, vec![], false);
            if frame_shows(&screen, "Server Overview Tablet") {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "merged remote text was not shown: {:?}",
                frame_texts(&screen)
            );
            std::thread::yield_now();
        }
        let page = remote_client(&check_base)
            .get_page("p-home")
            .expect("read page");
        let text = page
            .blocks
            .iter()
            .find(|block| block.id == "h2")
            .map(|block| block.text.clone())
            .unwrap_or_default();
        assert_eq!(
            text, "Server Overview Tablet",
            "non-overlapping offline and remote edits must merge"
        );
    })
    .await;
    server.abort();
    saved.expect("desktop task");
}

#[cfg(feature = "desktop")]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn encrypted_pending_conflict_copy_resumes_idempotently_after_restart() {
    use ion_of_notes::credential_store::{CredentialStore, MemoryCredentialStore};
    use ion_of_notes::e2ee::{
        conflict_draft_credential_key, delete_conflict_copy_pending, initialize_e2ee_workspace,
        list_conflict_copies_pending, store_conflict_copy_pending, store_conflict_draft,
        store_workspace_key,
    };
    use ion_of_notes::model::{
        EncryptedE2eePageInput, Page, decrypt_page_content, derive_page_key, encrypt_page_content,
    };
    use std::sync::Arc;
    use std::time::Instant;

    const WORKSPACE: &str = "remote-encrypted-pending-copy";
    const PAGE: &str = "encrypted-page";
    const COPY_PAGE: &str = "pending-copy-page";
    let mut workspace = Workspace::default();
    workspace.settings.id = WORKSPACE.into();
    workspace.settings.onboarding_completed = true;
    let mut local = Client::new(DesktopApi::Local(Box::new(WorkspaceServer::new(workspace))));
    let setup = initialize_e2ee_workspace(
        &mut local,
        WORKSPACE,
        "m-owner",
        &MemoryCredentialStore::default(),
    )
    .unwrap();
    let key = setup.content_key.clone();
    let page_key = derive_page_key(&key, WORKSPACE, PAGE).unwrap();
    let base = Page::new(PAGE, "Base title", "");
    let remote = Page::new(PAGE, "Remote title", "");
    for (expected, page) in [(0, &base), (1, &remote)] {
        local
            .put_e2ee_page_v2(
                PAGE,
                &EncryptedE2eePageInput {
                    blob: encrypt_page_content(page, &page_key, WORKSPACE).unwrap(),
                    expected_revision: Some(expected),
                },
            )
            .unwrap();
    }
    let credentials: Arc<dyn CredentialStore> = Arc::new(MemoryCredentialStore::default());
    store_workspace_key(credentials.as_ref(), WORKSPACE, &key).unwrap();
    let original_draft = Page::new(PAGE, "Remote title local", "");
    let copy_draft = Page::new(COPY_PAGE, "Pending copied draft", "");
    let draft_key = conflict_draft_credential_key(WORKSPACE, "m-owner", PAGE);
    store_conflict_draft(
        credentials.as_ref(),
        &key,
        WORKSPACE,
        "m-owner",
        &original_draft,
        1,
    )
    .unwrap();
    store_conflict_copy_pending(
        credentials.as_ref(),
        &key,
        WORKSPACE,
        "m-owner",
        "pending-copy-operation",
        PAGE,
        &original_draft,
        &copy_draft,
        1,
    )
    .unwrap();
    let workspace = local.workspace().unwrap();
    let DesktopApi::Local(local) = local.into_inner() else {
        unreachable!()
    };
    let (base_url, server) = start_router(router(*local)).await;
    let deadline = Instant::now() + Duration::from_secs(10);

    let credentials_for_app = Arc::clone(&credentials);
    let credentials_for_check = Arc::clone(&credentials);
    let base_for_app = base_url.clone();
    let first = tokio::task::spawn_blocking(move || {
        let ctx = egui::Context::default();
        let creation = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut desktop = ion_of_notes::ui::IonOfNotesApp::with_client(
            &creation,
            None,
            remote_client(&base_for_app),
            workspace,
        );
        desktop.set_e2ee_credential_store(credentials_for_app);
        let mut frame = eframe::Frame::_new_kittest();
        let time = std::cell::Cell::new(1.0);
        let mut render = render_remote_frame(&ctx, &mut frame, &time);
        loop {
            time.set(time.get() + 0.25);
            let _ = render(&mut desktop, vec![], false);
            let pending =
                list_conflict_copies_pending(credentials_for_check.as_ref(), WORKSPACE, "m-owner")
                    .unwrap();
            let pages = remote_client(&base_for_app).list_e2ee_pages_v2().unwrap();
            if pages.len() == 2 && pending.is_empty() {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "pending copy was not restored and saved after restart: {:?}",
                frame_texts(&render(&mut desktop, vec![], false))
            );
            std::thread::yield_now();
        }
        render(&mut desktop, vec![], false);
    });
    // The credential store check runs inside the task through the clone; wait
    // for copy persistence and then verify cleanup from the original store.
    first.await.expect("first restarted desktop task");
    let pending = list_conflict_copies_pending(credentials.as_ref(), WORKSPACE, "m-owner").unwrap();
    assert!(
        pending.is_empty(),
        "pending-copy record must clear after durable copy confirmation: {pending:?}"
    );
    assert!(
        credentials.get_private_blob(&draft_key).unwrap().is_none(),
        "original draft must clear only after copy is durable"
    );
    let pages = remote_client(&base_url).list_e2ee_pages_v2().unwrap();
    assert_eq!(pages.len(), 2);
    let copy_record = pages
        .iter()
        .find(|page| page.page_id == COPY_PAGE)
        .expect("copy page");
    assert_eq!(copy_record.revision, 1);
    let copy_key = derive_page_key(&key, WORKSPACE, COPY_PAGE).unwrap();
    assert_eq!(
        decrypt_page_content(&copy_record.blob, &copy_key, WORKSPACE, COPY_PAGE)
            .unwrap()
            .title,
        "Pending copied draft"
    );

    // Simulate a crash after the copy was saved but before cleanup records
    // were removed: restart must clear records without duplicating the page.
    store_conflict_draft(
        credentials.as_ref(),
        &key,
        WORKSPACE,
        "m-owner",
        &original_draft,
        1,
    )
    .unwrap();
    store_conflict_copy_pending(
        credentials.as_ref(),
        &key,
        WORKSPACE,
        "m-owner",
        "pending-copy-operation",
        PAGE,
        &original_draft,
        &copy_draft,
        1,
    )
    .unwrap();
    let current = remote_client(&base_url).workspace().unwrap();
    let credentials_for_app = Arc::clone(&credentials);
    let credentials_for_check = Arc::clone(&credentials);
    let base_for_app = base_url.clone();
    let second = tokio::task::spawn_blocking(move || {
        let ctx = egui::Context::default();
        let creation = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut desktop = ion_of_notes::ui::IonOfNotesApp::with_client(
            &creation,
            None,
            remote_client(&base_for_app),
            current,
        );
        desktop.set_e2ee_credential_store(credentials_for_app);
        let mut frame = eframe::Frame::_new_kittest();
        let time = std::cell::Cell::new(2.0);
        let mut render = render_remote_frame(&ctx, &mut frame, &time);
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            time.set(time.get() + 0.25);
            let _ = render(&mut desktop, vec![], false);
            if list_conflict_copies_pending(credentials_for_check.as_ref(), WORKSPACE, "m-owner")
                .unwrap()
                .is_empty()
            {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "committed pending-copy records were not cleaned after restart"
            );
            std::thread::yield_now();
        }
        let _ = render(&mut desktop, vec![], false);
    });
    second.await.expect("second restarted desktop task");
    let pages = remote_client(&base_url).list_e2ee_pages_v2().unwrap();
    assert_eq!(
        pages.len(),
        2,
        "restart recovery must not duplicate an already persisted copy"
    );
    assert!(
        credentials.get_private_blob(&draft_key).unwrap().is_none(),
        "committed pending copy cleans the original draft on restart"
    );
    let _ = delete_conflict_copy_pending(credentials.as_ref(), WORKSPACE, "m-owner", PAGE);
    server.abort();
}
