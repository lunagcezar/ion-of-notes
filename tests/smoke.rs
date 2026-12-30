//! Real-listener smoke test for the shipped Axum adapter (spec-067).
//! No Docker is required; the listener is in-process and stopped at the end.

use ion_of_notes::model::Workspace;
use ion_of_notes::server::web::router;
use ion_of_notes::server::{
    API_VERSION, AUTH_HEADER, OWNER_TOKEN, VERSION_HEADER, WorkspaceServer,
};
use std::time::Duration;
mod common;
use tokio::task::JoinHandle;

async fn start(server: WorkspaceServer) -> (String, JoinHandle<()>) {
    common::start_loopback(router(server)).await
}

fn get(url: &str) -> (u16, ureq::http::HeaderMap, String) {
    let mut response = ureq::get(url).call().expect("HTTP request");
    let status = response.status().as_u16();
    let headers = response.headers().clone();
    let body = response.body_mut().read_to_string().expect("body");
    (status, headers, body)
}

#[tokio::test(flavor = "multi_thread")]
async fn real_listener_serves_operational_and_v2_endpoints() {
    let (base, handle) = start(WorkspaceServer::new(Workspace::seed("smoke"))).await;

    let (status, _, body) = get(&format!("{base}/health"));
    assert_eq!(status, 200);
    assert!(body.contains("ok"));

    let (status, _, body) = get(&format!("{base}/ready"));
    assert_eq!(status, 200);
    assert!(body.contains("ready"));

    let (status, _, body) = get(&format!("{base}/metrics"));
    assert_eq!(status, 200);
    assert!(body.contains("ion_of_notes_up 1"));

    let (status, headers, body) = get(&format!("{base}/"));
    assert_eq!(status, 200);
    assert!(
        headers
            .get("content-type")
            .and_then(|value| value.to_str().ok())
            .is_some_and(|value| value.starts_with("text/html"))
    );
    assert!(body.contains("/portal.js"));
    assert!(body.contains("Administrative portal only"));
    assert!(body.contains("id=\"weekly-digest\""));
    assert!(body.contains("id=\"send-test-email\""));
    assert!(body.contains("id=\"members\""));
    let (_, _, css) = get(&format!("{base}/portal.css"));
    assert!(css.contains("@media (max-width: 720px)"));
    assert!(
        headers
            .get("content-security-policy")
            .and_then(|value| value.to_str().ok())
            .is_some_and(|value| value.contains("default-src 'self'"))
    );

    let mut response = ureq::get(&format!("{base}/api/v2/workspace"))
        .header(VERSION_HEADER, API_VERSION)
        .header(AUTH_HEADER, format!("Bearer {OWNER_TOKEN}"))
        .call()
        .expect("v2 request");
    let status = response.status().as_u16();
    let request_id = response
        .headers()
        .get("x-request-id")
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default()
        .to_string();
    let body = response.body_mut().read_to_string().expect("v2 body");
    assert_eq!(status, 200);
    assert!(request_id.starts_with("req_"));
    let envelope: serde_json::Value = serde_json::from_str(&body).expect("v2 json");
    assert_eq!(envelope["data"]["name"], "smoke");

    let transport = ion_of_notes::remote::RemoteRest::connect(&base, OWNER_TOKEN);
    let mut client = ion_of_notes::client::Client::with_token(transport, OWNER_TOKEN);
    let profile = client
        .account_profile()
        .expect("account settings over HTTP");
    assert_eq!(profile.user_id, "m-owner");
    assert!(profile.sessions.is_empty());
    assert!(!profile.can_delete);

    let root = ion_of_notes::model::Page::new("import-parent", "Imported heading", "");
    let mut nested = ion_of_notes::model::Page::new("import-child", "Imported child", "");
    nested.parent = Some(root.id.clone());
    assert_eq!(
        client.import_pages(&[root.clone(), nested]).unwrap().len(),
        2
    );
    let mut invalid = ion_of_notes::model::Page::new("invalid-import", "Invalid child", "");
    invalid.parent = Some("missing-import-parent".to_string());
    let unused = ion_of_notes::model::Page::new("unused-import", "Unused", "");
    assert!(client.import_pages(&[unused, invalid]).is_err());
    assert!(client.import_pages(&[root]).is_err());
    let snapshot = client.workspace().unwrap();
    assert!(snapshot.page("p-home").is_some());
    assert!(snapshot.page("unused-import").is_none());
    assert_eq!(
        snapshot.page("import-child").unwrap().parent.as_deref(),
        Some("import-parent")
    );

    // Give the runtime a moment to flush the response, then stop the listener.
    tokio::time::sleep(Duration::from_millis(10)).await;
    handle.abort();
    let _ = handle.await;
}

#[tokio::test(flavor = "multi_thread")]
async fn real_listener_queues_a_test_email_and_reports_the_worker_result() {
    use ion_of_notes::auth::{
        Account, AuthStore, EmailTestStatus, MemoryAuthStore, Session, hash_token,
    };
    use ion_of_notes::client::Client;
    use ion_of_notes::collab::CollabState;
    use ion_of_notes::store::{NoCollabStore, NoStore};

    let collab = CollabState::new();
    let member = &collab.members[0];
    let email = member.email.clone();
    let store = MemoryAuthStore::default();
    store
        .upsert_account(&Account {
            id: "smoke-owner".into(),
            member_id: member.id.clone(),
            email: email.clone(),
            password_hash: String::new(),
            created_at: "2026-01-01T00:00:00Z".into(),
        })
        .unwrap();
    let token = "test-email-smoke-session";
    store
        .save_session(&Session {
            token_hash: hash_token(token),
            member_id: member.id.clone(),
            created_at: "2026-01-01T00:00:00Z".into(),
            expires_at: ion_of_notes::auth::session_expiry(),
        })
        .unwrap();
    let mut server = WorkspaceServer::with_stores_and_auth(
        Workspace::seed("email-test-smoke"),
        collab,
        NoStore,
        NoCollabStore,
        store,
    );
    let (sender, receiver) = std::sync::mpsc::sync_channel(1);
    server.set_notification_email_queue(sender);
    let (base, handle) = start(server).await;
    let mut client = Client::with_token(
        ion_of_notes::remote::RemoteRest::connect(&base, token),
        token,
    );
    assert_eq!(client.send_test_email().unwrap(), EmailTestStatus::Queued);
    let notice = receiver.try_recv().unwrap();
    assert_eq!(notice.recipient, email);
    notice.finish_test(EmailTestStatus::Rejected);
    assert_eq!(
        client.account_profile().unwrap().email_test,
        Some(EmailTestStatus::Rejected)
    );
    handle.abort();
    let _ = handle.await;
}

#[tokio::test(flavor = "multi_thread")]
async fn real_listener_keyed_mutation_survives_restart_and_replays() {
    use ion_of_notes::collab::CollabState;
    use ion_of_notes::server::{ApiRequest, Method, RequestTransport};
    use ion_of_notes::store::{SnapshotStore, SqliteStore};

    let dir = common::temp_dir("smoke-keyed-restart");
    let db = dir.join("shared.sqlite");
    let seed_store = SqliteStore::open(&db).expect("seed store");
    let workspace = Workspace::seed("smoke-keyed-restart");
    let collab = CollabState::new();
    seed_store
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
    let key = "9a8b7c6d-5e4f-4a3b-8c2d-000000000011";
    let request = ApiRequest::new(
        Method::Post,
        "/api/v2/pages",
        Some(serde_json::json!({"title": "Restart-safe page", "icon": ""}).to_string()),
    )
    .with_header(VERSION_HEADER, API_VERSION)
    .with_header(AUTH_HEADER, format!("Bearer {OWNER_TOKEN}"))
    .with_header("Idempotency-Key", key);
    let (base, handle) = start(open()).await;
    let mut rest = ion_of_notes::remote::RemoteRest::connect(&base, OWNER_TOKEN);
    let first = rest.handle(&request);
    assert_eq!(first.status, 201, "{}", first.body);
    let (_, _, metrics) = get(&format!("{base}/metrics"));
    assert!(metrics.contains("ion_of_notes_idempotency_cache_entries 1"));
    handle.abort();
    let _ = handle.await;

    let (base, handle) = start(open()).await;
    let mut restarted = ion_of_notes::remote::RemoteRest::connect(&base, OWNER_TOKEN);
    let replay = restarted.handle(&request);
    assert!(
        (200..300).contains(&replay.status),
        "replay after real listener restart failed: {}",
        replay.body
    );
    handle.abort();
    let _ = handle.await;
    let persisted = SqliteStore::open(&db)
        .expect("reopen")
        .load_workspace()
        .expect("load")
        .expect("workspace");
    assert_eq!(
        persisted
            .pages
            .iter()
            .filter(|page| page.title == "Restart-safe page")
            .count(),
        1,
        "restart replay over HTTP must not duplicate the page"
    );
    std::fs::remove_dir_all(dir).unwrap();
}
