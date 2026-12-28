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

    let no_redirect = ureq::Agent::config_builder().max_redirects(0).build();
    let entry = ureq::Agent::new_with_config(no_redirect)
        .get(format!("{base}/"))
        .call()
        .expect("browser entry point");
    assert_eq!(entry.status(), 307);
    assert_eq!(entry.headers().get("location").unwrap(), "/app");

    let (status, headers, body) = get(&format!("{base}/"));
    assert_eq!(status, 200);
    assert!(
        headers
            .get("content-type")
            .and_then(|value| value.to_str().ok())
            .is_some_and(|value| value.starts_with("text/html"))
    );
    assert!(body.contains("/app.js"));
    assert!(body.contains("id=\"mobile-preferences\""));
    assert!(body.contains("id=\"text-direction\""));
    assert!(body.contains("id=\"toggle-pages\""));
    assert!(body.contains("id=\"weekly-digest\""));
    assert!(body.contains("id=\"send-test-email\""));
    assert!(body.contains("/app.webmanifest"));
    let (_, _, service_worker) = get(&format!("{base}/push-worker.js"));
    assert!(service_worker.contains("showNotification"));
    let (_, _, css) = get(&format!("{base}/app.css"));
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
