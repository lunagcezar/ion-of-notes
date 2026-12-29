//! Axum HTTP adapter and contract-suite tests (spec-038).

use axum::Router;
use axum::body::{Body, to_bytes};
use axum::http::{HeaderMap, Request, StatusCode};
use ion_of_notes::auth::{Account, AuthStore, MemoryAuthStore, SessionResponse, hash_password};
use ion_of_notes::cluster::{ClusterMaintenance, ClusterMaintenanceReport};
use ion_of_notes::collab::{Access, CollabState, Member, Role, Share};
use ion_of_notes::model::{PageSummary, Workspace, now_iso};
use ion_of_notes::server::web::{router, router_with_server, serve_axum};
use ion_of_notes::server::{
    API_VERSION, ApiError, ApiRequest, Envelope, ListResponse, Method, OWNER_TOKEN,
    RequestTransport, WorkspaceServer,
};
use ion_of_notes::store::{NoCollabStore, NoStore};
use ion_of_notes::webhooks::{WebhookCreatedDto, WebhookSubscriptionDto};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tower::ServiceExt;

fn server() -> WorkspaceServer {
    WorkspaceServer::new(Workspace::seed("web-tests"))
}

fn request(method: &str, path: &str, body: Option<String>) -> Request<Body> {
    Request::builder()
        .method(method)
        .uri(path)
        .body(body.map(Body::from).unwrap_or_else(Body::empty))
        .unwrap()
}

fn v2_request(method: &str, path: &str, body: Option<String>) -> Request<Body> {
    Request::builder()
        .method(method)
        .uri(path)
        .header("ion-of-notes-version", API_VERSION)
        .header("authorization", format!("Bearer {OWNER_TOKEN}"))
        .body(body.map(Body::from).unwrap_or_else(Body::empty))
        .unwrap()
}

const PNG_1X1: &[u8] = &[
    137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1, 8, 6, 0,
    0, 0, 31, 21, 196, 137, 0, 0, 0, 1, 115, 82, 71, 66, 0, 174, 206, 28, 233, 0, 0, 0, 4, 103, 65,
    77, 65, 0, 0, 177, 143, 11, 252, 97, 5, 0, 0, 0, 9, 112, 72, 89, 115, 0, 0, 14, 195, 0, 0, 14,
    195, 1, 199, 111, 168, 100, 0, 0, 0, 13, 73, 68, 65, 84, 24, 87, 99, 248, 207, 192, 240, 31, 0,
    5, 0, 1, 255, 166, 92, 155, 93, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
];

fn poll_counting_body(payload: Vec<u8>) -> (Body, std::sync::Arc<std::sync::atomic::AtomicUsize>) {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let polled = std::sync::Arc::new(AtomicUsize::new(0));
    let counter = std::sync::Arc::clone(&polled);
    let stream = futures_util::stream::once(async move {
        counter.fetch_add(1, Ordering::SeqCst);
        Ok::<_, std::io::Error>(axum::body::Bytes::from(payload))
    });
    (Body::from_stream(stream), polled)
}

async fn send(app: &Router, request: Request<Body>) -> (StatusCode, HeaderMap, String) {
    let response = app.clone().oneshot(request).await.expect("router response");
    let status = response.status();
    let headers = response.headers().clone();
    let body = to_bytes(response.into_body(), 4 * 1024 * 1024)
        .await
        .expect("response body");
    (
        status,
        headers,
        String::from_utf8(body.to_vec()).expect("utf8 body"),
    )
}

fn error(body: &str) -> ApiError {
    serde_json::from_str(body).expect("structured v2 error")
}

fn header<'a>(headers: &'a HeaderMap, name: &str) -> &'a str {
    headers
        .get(name)
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default()
}

struct RecordingMaintenance {
    calls: Arc<Mutex<Vec<Option<String>>>>,
}

impl ClusterMaintenance for RecordingMaintenance {
    fn run_cluster_maintenance(
        &self,
        after_workspace: Option<&str>,
    ) -> std::io::Result<ClusterMaintenanceReport> {
        let mut calls = self.calls.lock().unwrap();
        calls.push(after_workspace.map(str::to_string));
        let first = calls.len() == 1;
        Ok(ClusterMaintenanceReport {
            deferred_cleanups_resolved: u64::from(first),
            publications_deleted: if first { 2 } else { 0 },
            next_cursor: first.then(|| "ws-next".to_string()),
            has_more: first,
        })
    }
}

#[tokio::test]
async fn cluster_maintenance_runs_periodically_and_resumes_cursor() {
    let calls = Arc::new(Mutex::new(Vec::new()));
    let mut server = server();
    server.attach_cluster_maintenance_with_interval(
        Arc::new(RecordingMaintenance {
            calls: Arc::clone(&calls),
        }),
        Duration::from_millis(10),
    );
    let shared = Arc::new(Mutex::new(server));
    let app = router_with_server(Arc::clone(&shared));
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        {
            let calls = calls.lock().unwrap();
            if calls.len() >= 2 {
                assert_eq!(calls[0], None);
                assert_eq!(calls[1].as_deref(), Some("ws-next"));
                break;
            }
        }
        assert!(
            Instant::now() < deadline,
            "background cluster maintenance did not run"
        );
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    drop(app);
    drop(shared);
}

#[tokio::test]
async fn health_route_works_through_axum() {
    let app = router(server());
    let (status, headers, body) = send(&app, request("GET", "/health", None)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        header(&headers, "content-type"),
        "application/json; charset=utf-8"
    );
    let envelope: Envelope<String> = serde_json::from_str(&body).unwrap();
    assert_eq!(envelope.data.unwrap(), "ok");
}

#[test]
fn unauthenticated_server_refuses_a_public_bind() {
    let error = serve_axum("0.0.0.0:0", server()).expect_err("public bind must be refused");
    assert_eq!(error.kind(), std::io::ErrorKind::PermissionDenied);
}

#[tokio::test]
async fn ready_route_reports_ready() {
    let app = router(server());
    let (status, headers, body) = send(&app, request("GET", "/ready", None)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        header(&headers, "content-type"),
        "application/json; charset=utf-8"
    );
    let envelope: Envelope<String> = serde_json::from_str(&body).unwrap();
    assert_eq!(envelope.data.unwrap(), "ready");
}

#[tokio::test]
async fn ready_route_rejects_unwritable_upload_storage() {
    let directory = std::env::temp_dir().join(format!(
        "ion-of-notes-ready-storage-{}",
        uuid::Uuid::new_v4()
    ));
    std::fs::create_dir_all(&directory).unwrap();
    let blocked = directory.join("uploads-file");
    std::fs::write(&blocked, b"not a directory").unwrap();
    let mut server = server();
    server.use_uploads_dir(blocked);
    let app = router(server);
    let (status, _, body) = send(&app, request("GET", "/ready", None)).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert!(body.contains("upload storage unavailable"), "{body}");
    let _ = std::fs::remove_dir_all(directory);
}

#[tokio::test]
async fn metrics_route_exposes_prometheus_text() {
    let app = router(server());
    let _ = send(&app, request("GET", "/api/pages", None)).await;
    let (status, headers, body) = send(&app, request("GET", "/metrics", None)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        header(&headers, "content-type"),
        "text/plain; version=0.0.4"
    );
    assert!(body.contains("ion_of_notes_up 1"));
    assert!(body.contains("ion_of_notes_uptime_seconds"));
    assert!(body.contains("ion_of_notes_http_requests_total 1"));
    assert!(body.contains("ion_of_notes_webhook_pending"));
    assert!(body.contains("ion_of_notes_webhook_dead_letters"));
    assert!(body.contains("ion_of_notes_webhook_deliveries_total"));
    assert!(body.contains("ion_of_notes_pages"));
    assert!(body.contains("ion_of_notes_blocks"));
    assert!(body.contains("ion_of_notes_members"));
    assert!(body.contains("ion_of_notes_workspace_version"));
    assert!(body.contains("ion_of_notes_sync_seq"));
    assert!(body.contains("ion_of_notes_request_log_entries"));
    assert!(body.contains("ion_of_notes_cluster_reseed_applied_total"));
    assert!(body.contains("ion_of_notes_cluster_reseed_missing_total"));
    assert!(body.contains("ion_of_notes_cluster_local_generation_reconstructions_total"));
    assert!(body.contains("ion_of_notes_cluster_incompatible_generations_total"));
    assert!(body.contains("ion_of_notes_cluster_documents_requiring_reload_total"));
    assert!(body.contains("ion_of_notes_cluster_recovery_failures_total"));
    assert!(body.contains("ion_of_notes_cluster_recovery_completed_total"));
    assert!(body.contains("ion_of_notes_cluster_recovery_latency_microseconds_total"));
    assert!(body.contains("ion_of_notes_cluster_recovery_latency_microseconds_max"));
    assert!(body.contains("ion_of_notes_cluster_recovery_outstanding"));
}

#[tokio::test]
async fn v1_pages_route_works_through_axum() {
    let app = router(server());
    let (status, _, body) = send(&app, request("GET", "/api/pages", None)).await;
    assert_eq!(status, StatusCode::OK);
    let envelope: Envelope<Vec<PageSummary>> = serde_json::from_str(&body).unwrap();
    assert!(!envelope.data.unwrap().is_empty());
}

#[tokio::test]
async fn snapshot_reads_stay_correct_after_a_write() {
    let app = router(server());
    let (status, _, body) = send(&app, request("GET", "/api/workspace", None)).await;
    assert_eq!(status, StatusCode::OK);
    let envelope: Envelope<Workspace> = serde_json::from_str(&body).unwrap();
    let mut workspace = envelope.data.unwrap();
    let page_id = workspace.pages[0].id.clone();
    workspace.pages[0].title = "Snapshot title".to_string();
    let page_json = serde_json::to_string(&workspace.pages[0]).unwrap();

    let (status, _, _) = send(
        &app,
        request("PATCH", &format!("/api/pages/{page_id}"), Some(page_json)),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let (status, _, body) = send(&app, request("GET", "/api/workspace", None)).await;
    assert_eq!(status, StatusCode::OK);
    let envelope: Envelope<Workspace> = serde_json::from_str(&body).unwrap();
    assert_eq!(
        envelope.data.unwrap().pages[0].title,
        "Snapshot title",
        "the read snapshot must be invalidated after a write"
    );

    let (status, _, body) =
        send(&app, request("GET", &format!("/api/pages/{page_id}"), None)).await;
    assert_eq!(status, StatusCode::OK);
    let envelope: Envelope<ion_of_notes::model::Page> = serde_json::from_str(&body).unwrap();
    assert_eq!(envelope.data.unwrap().title, "Snapshot title");

    let (status, _, _) = send(&app, request("GET", "/api/pages/missing", None)).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn snapshot_reads_require_auth_when_configured() {
    let server = WorkspaceServer::with_stores_and_auth(
        Workspace::seed("web-auth"),
        CollabState::new(),
        NoStore,
        NoCollabStore,
        MemoryAuthStore::default(),
    );
    let app = router(server);
    let (status, _, body) = send(&app, request("GET", "/api/workspace", None)).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let envelope: Envelope<()> = serde_json::from_str(&body).unwrap();
    assert!(envelope.data.is_none());
}

#[tokio::test]
async fn snapshot_reads_are_projections_for_a_member() {
    let workspace = Workspace::seed("web-projection");
    let mut collab = CollabState::new();
    collab.shares.clear();
    collab.members.push(Member::new(
        "m-member",
        "Morgan Member",
        "member@workspace.local",
        Role::Member,
    ));
    collab.shares.push(Share {
        page_id: "p-home".to_string(),
        subject: "m-member".to_string(),
        access: Access::Edit,
    });
    let store = MemoryAuthStore::default();
    store
        .upsert_account(&Account {
            id: "account-m-member".to_string(),
            member_id: "m-member".to_string(),
            email: "member@workspace.local".to_string(),
            password_hash: hash_password("secret").expect("hash"),
            created_at: now_iso(),
        })
        .expect("account");
    let server =
        WorkspaceServer::with_stores_and_auth(workspace, collab, NoStore, NoCollabStore, store);
    let app = router(server);

    let login = Request::builder()
        .method("POST")
        .uri("/api/v2/auth/login")
        .header("ion-of-notes-version", API_VERSION)
        .header("content-type", "application/json")
        .body(Body::from(
            r#"{"email":"member@workspace.local","password":"secret"}"#,
        ))
        .unwrap();
    let (status, _, body) = send(&app, login).await;
    assert_eq!(status, StatusCode::OK);
    let session: Envelope<SessionResponse> = serde_json::from_str(&body).unwrap();
    let token = session.data.expect("session").token;

    let authorized = |path: &str| {
        Request::builder()
            .method("GET")
            .uri(path)
            .header("authorization", format!("Bearer {token}"))
            .body(Body::empty())
            .unwrap()
    };
    let (status, _, body) = send(&app, authorized("/api/workspace")).await;
    assert_eq!(status, StatusCode::OK);
    let envelope: Envelope<Workspace> = serde_json::from_str(&body).unwrap();
    let projected = envelope.data.expect("workspace");
    assert_eq!(projected.pages.len(), 1);
    assert_eq!(projected.pages[0].id, "p-home");

    let (status, _, body) = send(&app, authorized("/api/pages")).await;
    assert_eq!(status, StatusCode::OK);
    let envelope: Envelope<Vec<PageSummary>> = serde_json::from_str(&body).unwrap();
    let pages = envelope.data.expect("pages");
    assert_eq!(pages.len(), 1);
    assert_eq!(pages[0].id, "p-home");
}

#[tokio::test]
async fn unauthenticated_binary_upload_is_rejected_without_polling_the_body() {
    use std::sync::atomic::Ordering;
    let server = WorkspaceServer::with_stores_and_auth(
        Workspace::seed("web-upload-auth"),
        CollabState::new(),
        NoStore,
        NoCollabStore,
        MemoryAuthStore::default(),
    );
    let app = router(server);
    let (body, polled) = poll_counting_body(vec![0u8; 1024 * 1024]);
    let request = Request::builder()
        .method("POST")
        .uri("/api/v2/media/video")
        .header("ion-of-notes-version", API_VERSION)
        .body(body)
        .unwrap();
    let (status, _, response_body) = send(&app, request).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "{response_body}");
    assert_eq!(error(&response_body).code, "unauthorized");
    assert_eq!(
        polled.load(Ordering::SeqCst),
        0,
        "authentication must reject before the upload body is polled"
    );
}

#[tokio::test]
async fn rate_limited_binary_upload_is_rejected_without_polling_the_body() {
    use std::sync::atomic::Ordering;
    let mut server = server();
    server.configure_rate_limits(1, 100, Duration::from_secs(60));
    let app = router(server);
    let (status, _, _) = send(&app, v2_request("GET", "/api/v2/workspace", None)).await;
    assert_eq!(status, StatusCode::OK);

    let (body, polled) = poll_counting_body(vec![0u8; 8 * 1024 * 1024]);
    let request = Request::builder()
        .method("POST")
        .uri("/api/v2/media/video")
        .header("ion-of-notes-version", API_VERSION)
        .header("authorization", format!("Bearer {OWNER_TOKEN}"))
        .body(body)
        .unwrap();
    let (status, headers, response_body) = send(&app, request).await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS, "{response_body}");
    assert_eq!(header(&headers, "retry-after"), "60");
    assert_eq!(error(&response_body).code, "rate_limited");
    assert_eq!(
        polled.load(Ordering::SeqCst),
        0,
        "rate limiting must reject before the upload body is polled"
    );
}

#[tokio::test]
async fn authenticated_image_and_video_uploads_round_trip_through_axum() {
    let mut server = server();
    let directory = std::env::temp_dir().join(format!("ion-web-upload-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&directory).unwrap();
    server.use_uploads_dir(directory.clone());
    let app = router(server);

    let (body, polled) = poll_counting_body(PNG_1X1.to_vec());
    let image = Request::builder()
        .method("POST")
        .uri("/api/v2/media?page_id=p-home")
        .header("ion-of-notes-version", API_VERSION)
        .header("authorization", format!("Bearer {OWNER_TOKEN}"))
        .body(body)
        .unwrap();
    let (status, _, response_body) = send(&app, image).await;
    assert_eq!(status, StatusCode::CREATED, "{response_body}");
    let image: serde_json::Value = serde_json::from_str(&response_body).unwrap();
    assert_eq!(image["data"]["mime"], "image/webp");
    assert!(polled.load(std::sync::atomic::Ordering::SeqCst) > 0);

    let video_bytes = b"\x00\x00\x00\x18ftypisom\x00\x00\x02\x00isomiso2".to_vec();
    let (body, _) = poll_counting_body(video_bytes);
    let video = Request::builder()
        .method("POST")
        .uri("/api/v2/media/video?page_id=p-home")
        .header("ion-of-notes-version", API_VERSION)
        .header("authorization", format!("Bearer {OWNER_TOKEN}"))
        .body(body)
        .unwrap();
    let (status, _, response_body) = send(&app, video).await;
    assert_eq!(status, StatusCode::CREATED, "{response_body}");
    let video: serde_json::Value = serde_json::from_str(&response_body).unwrap();
    assert_eq!(video["data"]["mime"], "video/mp4");
    assert!(
        video["data"]["name"]
            .as_str()
            .is_some_and(|name| name.ends_with(".mp4"))
    );
    let _ = std::fs::remove_dir_all(directory);
}

#[tokio::test]
async fn binary_upload_routes_reject_bodies_above_their_media_limit() {
    let app = router(server());
    let oversized_image = vec![0u8; ion_of_notes::media::MAX_BYTES + 1];
    let request = Request::builder()
        .method("POST")
        .uri("/api/v2/media?page_id=p-home")
        .header("ion-of-notes-version", API_VERSION)
        .header("authorization", format!("Bearer {OWNER_TOKEN}"))
        .body(Body::from(oversized_image))
        .unwrap();
    let (status, _, _) = send(&app, request).await;
    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE);
}

#[tokio::test]
async fn v2_requires_version_then_resolves_the_local_owner() {
    let app = router(server());

    let (status, headers, body) = send(&app, request("GET", "/api/v2/workspace", None)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(error(&body).code, "missing_version");
    assert_eq!(error(&body).request_id, header(&headers, "x-request-id"));

    let version_only = Request::builder()
        .method("GET")
        .uri("/api/v2/workspace")
        .header("ion-of-notes-version", API_VERSION)
        .body(Body::empty())
        .unwrap();
    let (status, headers, _body) = send(&app, version_only).await;
    assert_eq!(status, StatusCode::OK);
    assert!(header(&headers, "x-request-id").starts_with("req_"));
}

#[tokio::test]
async fn v2_workspace_roundtrip_has_request_id() {
    let app = router(server());
    let (status, headers, body) = send(&app, v2_request("GET", "/api/v2/workspace", None)).await;
    assert_eq!(status, StatusCode::OK);
    assert!(header(&headers, "x-request-id").starts_with("req_"));
    let envelope: Envelope<Workspace> = serde_json::from_str(&body).unwrap();
    assert_eq!(envelope.data.unwrap().name, "web-tests");
}

#[tokio::test]
async fn rate_limit_sets_retry_after() {
    let mut server = server();
    server.configure_rate_limits(1, 100, Duration::from_secs(60));
    let app = router(server);

    let (status, _, _) = send(&app, v2_request("GET", "/api/v2/workspace", None)).await;
    assert_eq!(status, StatusCode::OK);

    let (status, headers, body) = send(&app, v2_request("GET", "/api/v2/workspace", None)).await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(header(&headers, "retry-after"), "60");
    assert_eq!(error(&body).code, "rate_limited");
}

#[tokio::test]
async fn oversized_body_is_a_validation_error() {
    let app = router(server());
    let body = format!(
        r#"{{"title":"{}","icon":"P","parent":null}}"#,
        "x".repeat(501 * 1024)
    );
    let (status, _, body) = send(&app, v2_request("POST", "/api/v2/pages", Some(body))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(error(&body).code, "validation_error");
}

#[tokio::test]
async fn query_string_and_pagination_are_preserved() {
    let app = router(server());
    let (status, _, body) = send(&app, v2_request("GET", "/api/v2/pages?page_size=2", None)).await;
    assert_eq!(status, StatusCode::OK);
    let envelope: Envelope<ListResponse<PageSummary>> = serde_json::from_str(&body).unwrap();
    assert_eq!(envelope.data.unwrap().results.len(), 2);
}

#[tokio::test]
async fn webhook_roundtrip_works_through_axum() {
    let app = router(server());
    let create = v2_request(
        "POST",
        "/api/v2/webhooks",
        Some(r#"{"url":"https://example.com/hook","events":["page.created"]}"#.to_string()),
    );
    let (status, _, body) = send(&app, create).await;
    assert_eq!(status, StatusCode::CREATED);
    let created: Envelope<WebhookCreatedDto> = serde_json::from_str(&body).unwrap();
    let id = created.data.unwrap().id;

    let (status, _, body) = send(&app, v2_request("GET", "/api/v2/webhooks", None)).await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        !body.contains("verification_token"),
        "the list response must not expose the verification secret"
    );
    let list: Envelope<Vec<WebhookSubscriptionDto>> = serde_json::from_str(&body).unwrap();
    assert_eq!(list.data.unwrap().len(), 1);

    let (status, _, _) = send(
        &app,
        v2_request("DELETE", &format!("/api/v2/webhooks/{id}"), None),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
async fn unknown_route_returns_a_structured_404() {
    let app = router(server());
    let (status, _, body) = send(&app, v2_request("GET", "/api/v2/nope", None)).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(error(&body).code, "object_not_found");
}

#[tokio::test]
async fn v2_snapshot_reads_are_invalidated_by_writes() {
    let app = router(server());
    let (status, _, body) = send(&app, v2_request("GET", "/api/v2/workspace", None)).await;
    assert_eq!(status, StatusCode::OK);
    let before: Envelope<Workspace> = serde_json::from_str(&body).unwrap();
    let before = before.data.expect("workspace").pages.len();

    let draft = serde_json::json!({
        "title": "Snapshot page",
        "icon": "",
        "parent": null,
    })
    .to_string();
    let (status, _, _) = send(&app, v2_request("POST", "/api/v2/pages", Some(draft))).await;
    assert_eq!(status, StatusCode::CREATED);

    let (status, _, body) = send(&app, v2_request("GET", "/api/v2/workspace", None)).await;
    assert_eq!(status, StatusCode::OK);
    let after: Envelope<Workspace> = serde_json::from_str(&body).unwrap();
    assert_eq!(after.data.expect("workspace").pages.len(), before + 1);

    let (status, _, body) = send(&app, v2_request("GET", "/api/v2/search?q=Snapshot", None)).await;
    assert_eq!(status, StatusCode::OK);
    let results: Envelope<ListResponse<serde_json::Value>> = serde_json::from_str(&body).unwrap();
    let results = results.data.expect("search list");
    assert!(
        results
            .results
            .iter()
            .any(|item| item["page_title"] == "Snapshot page"),
        "{body}"
    );
}

#[tokio::test]
async fn writes_publish_a_read_snapshot() {
    let server = server();
    let cell = server.snapshot_cell();
    let app = router(server);
    let draft = serde_json::json!({
        "title": "Published snapshot",
        "icon": "",
        "parent": null,
    })
    .to_string();
    let (status, _, _) = send(&app, v2_request("POST", "/api/v2/pages", Some(draft))).await;
    assert_eq!(status, StatusCode::CREATED);

    let snapshot = cell
        .read()
        .expect("snapshot cell")
        .clone()
        .expect("published snapshot");
    assert!(
        snapshot
            .workspace
            .pages
            .iter()
            .any(|page| page.title == "Published snapshot"),
        "the write must publish the new page"
    );
    assert_eq!(snapshot.version, snapshot.workspace.version);
}

#[tokio::test]
async fn account_and_auth_links_use_dedicated_portal_routes() {
    let app = router(server());
    for path in [
        "/account",
        "/auth/verify-email",
        "/auth/reset-password",
        "/invite",
        "/download",
        "/admin",
    ] {
        let (status, headers, body) = send(&app, request("GET", path, None)).await;
        assert_eq!(status, StatusCode::OK, "{path}");
        assert!(header(&headers, "content-type").starts_with("text/html"));
        assert!(header(&headers, "content-security-policy").contains("default-src 'self'"));
        assert!(body.contains("/portal.js"));
        assert!(body.contains("/portal.css"));
        assert!(body.contains("Administrative portal only"));
    }
    let (status, _, js) = send(&app, request("GET", "/portal.js", None)).await;
    assert_eq!(status, StatusCode::OK);
    for marker in [
        "/api/v2/auth/verify-email",
        "/api/v2/auth/password/reset",
        "/api/v2/auth/password/forgot",
        "/api/v2/auth/account",
        "/api/v2/members",
    ] {
        assert!(js.contains(marker), "portal missing {marker}");
    }
    assert!(!js.contains("innerHTML"));
}

#[tokio::test]
async fn admin_portal_is_minimal_and_has_no_editing_or_key_operations() {
    let app = router(server());
    for path in ["/", "/admin", "/download"] {
        let (status, _, html) = send(&app, request("GET", path, None)).await;
        assert_eq!(status, StatusCode::OK, "{path}");
        for required in [
            "Administrative portal only",
            "id=\"login\"",
            "id=\"members\"",
            "id=\"invite-email\"",
            "id=\"devices\"",
            "id=\"sessions\"",
            "Native clients",
        ] {
            assert!(html.contains(required), "{path} missing {required}");
        }
        for forbidden in [
            "upload-page-image",
            "upload-page-video",
            "page-image-file",
            "id=\"blocks\"",
            "id=\"search\"",
            "id=\"pages\"",
            "app.webmanifest",
            "push-worker",
        ] {
            assert!(!html.contains(forbidden), "{path} still has {forbidden}");
        }
    }
    let (_, _, js) = send(&app, request("GET", "/portal.js", None)).await;
    for required in [
        "/api/v2/auth/account",
        "/api/v2/members",
        "/api/v2/members/invitations",
        "/api/v2/e2ee/devices",
        "/health",
        "/ready",
    ] {
        assert!(js.contains(required), "portal missing {required}");
    }
    for forbidden in [
        "/api/v2/pages",
        "/api/v2/search",
        "/api/v2/blocks",
        "/api/v2/media",
        "/api/v2/crdt",
        "/api/v2/e2ee/recovery",
        "/api/v2/e2ee/mls",
        "/api/v2/e2ee/pages",
        "/api/v2/auth/push",
        "uploadPage",
        "serviceWorker",
        "pushManager",
        "showNotification",
        "WebSocket",
        "innerHTML",
    ] {
        assert!(
            !js.contains(forbidden),
            "portal exposes forbidden capability {forbidden}"
        );
    }
}

#[tokio::test]
async fn browser_app_is_served_with_a_restrictive_csp() {
    let app = router(server());
    for (path, content_type) in [
        ("/app", "text/html"),
        ("/app.js", "text/javascript"),
        ("/app.css", "text/css"),
    ] {
        let (status, headers, body) = send(&app, request("GET", path, None)).await;
        assert_eq!(status, StatusCode::OK, "{path}");
        assert!(
            header(&headers, "content-type").starts_with(content_type),
            "{path}: {}",
            header(&headers, "content-type")
        );
        let csp = header(&headers, "content-security-policy");
        assert!(csp.contains("default-src 'self'"), "{path}: {csp}");
        assert!(csp.contains("frame-ancestors 'none'"), "{path}: {csp}");
        assert!(
            !body.contains("https://"),
            "{path} must not reference an external origin"
        );
    }
    let (_, _, html) = send(&app, request("GET", "/app", None)).await;
    assert!(html.contains("/app.js"));
    assert!(html.contains("/app.css"));
    assert!(html.contains("upload-page-image"));
    assert!(html.contains("page-image-file"));
    let (_, _, js) = send(&app, request("GET", "/app.js", None)).await;
    assert!(js.contains("/api/v2/media"));
    assert!(js.contains("uploadPageImage"));
    assert!(js.contains("uploadPageVideo"));
    assert!(js.contains("stream_url"));
    assert!(
        !js.contains("innerHTML"),
        "browser updates must use DOM APIs"
    );
    let (_, _, html) = send(&app, request("GET", "/app", None)).await;
    assert!(html.contains("video-file"));
    assert!(html.contains("page-videos"));
    assert!(html.contains("id=\"presence\""));
    let (_, _, js) = send(&app, request("GET", "/app.js", None)).await;
    for marker in [
        "WebSocket",
        "/api/v2/realtime/ticket",
        "presence",
        "reconnect",
        "type === \"change\"",
    ] {
        assert!(
            js.contains(marker),
            "browser realtime client is missing {marker}"
        );
    }
}

#[tokio::test]
async fn media_video_range_reads_are_bounded_and_release_the_server_lock() {
    use ion_of_notes::cluster::{ContentStore, InMemoryContentStore};
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::sync::{Arc, Condvar, Mutex};

    #[derive(Default)]
    struct ReadGate {
        entered: AtomicBool,
        released: AtomicBool,
        condvar: Condvar,
        mutex: Mutex<()>,
    }

    impl ReadGate {
        fn block(&self) {
            self.entered.store(true, Ordering::SeqCst);
            let mut guard = self.mutex.lock().unwrap();
            while !self.released.load(Ordering::SeqCst) {
                guard = self.condvar.wait(guard).unwrap();
            }
        }

        fn release(&self) {
            self.released.store(true, Ordering::SeqCst);
            let _guard = self.mutex.lock().unwrap();
            self.condvar.notify_all();
        }
    }

    #[derive(Clone)]
    struct CountingContentStore {
        inner: InMemoryContentStore,
        bytes_read: Arc<AtomicUsize>,
        gate: Arc<ReadGate>,
    }

    impl ContentStore for CountingContentStore {
        fn put(&self, workspace_id: &str, upload_id: &str, bytes: &[u8]) -> std::io::Result<()> {
            self.inner.put(workspace_id, upload_id, bytes)
        }
        fn get(&self, workspace_id: &str, upload_id: &str) -> std::io::Result<Option<Vec<u8>>> {
            let bytes = self.inner.get(workspace_id, upload_id)?;
            if let Some(bytes) = &bytes {
                self.bytes_read.fetch_add(bytes.len(), Ordering::SeqCst);
            }
            Ok(bytes)
        }
        fn len(&self, workspace_id: &str, upload_id: &str) -> std::io::Result<Option<u64>> {
            self.inner.len(workspace_id, upload_id)
        }
        fn delete(&self, workspace_id: &str, upload_id: &str) -> std::io::Result<()> {
            self.inner.delete(workspace_id, upload_id)
        }
        fn list(&self, workspace_id: &str) -> std::io::Result<Vec<String>> {
            self.inner.list(workspace_id)
        }
        fn read_range(
            &self,
            workspace_id: &str,
            upload_id: &str,
            offset: u64,
            len: usize,
        ) -> std::io::Result<Option<Vec<u8>>> {
            self.gate.block();
            let bytes = self
                .inner
                .read_range(workspace_id, upload_id, offset, len)?;
            if let Some(bytes) = &bytes {
                self.bytes_read.fetch_add(bytes.len(), Ordering::SeqCst);
            }
            Ok(bytes)
        }
    }

    let gate = Arc::new(ReadGate::default());
    let bytes_read = Arc::new(AtomicUsize::new(0));
    let store = CountingContentStore {
        inner: InMemoryContentStore::default(),
        bytes_read: Arc::clone(&bytes_read),
        gate: Arc::clone(&gate),
    };
    let mut server = server();
    let workspace_id = server.workspace.settings.id.clone();
    server.use_content_store(Arc::new(store.clone()));
    let mut upload = ApiRequest::new(Method::Post, "/api/v2/media/video?page_id=p-home", None)
        .with_header("ion-of-notes-version", API_VERSION)
        .with_header("authorization", format!("Bearer {OWNER_TOKEN}"));
    upload.body_bytes = Some(b"\x00\x00\x00\x18ftypisom\x00\x00\x02\x00isomiso2".to_vec());
    let uploaded = server.handle(&upload);
    assert_eq!(uploaded.status, 201, "{}", uploaded.body);
    let data: serde_json::Value = serde_json::from_str(&uploaded.body).unwrap();
    let id = data["data"]["id"].as_str().expect("video id").to_string();
    let large: Vec<u8> = (0..512 * 1024).map(|index| (index % 251) as u8).collect();
    store.inner.put(&workspace_id, &id, &large).unwrap();
    bytes_read.store(0, Ordering::SeqCst);
    let app = router(server);

    let ranged = Request::builder()
        .method("GET")
        .uri(format!("/api/v2/media/blob/{id}"))
        .header("authorization", format!("Bearer {OWNER_TOKEN}"))
        .header("range", "bytes=1024-2047")
        .body(Body::empty())
        .unwrap();
    let media = tokio::spawn({
        let app = app.clone();
        async move { app.oneshot(ranged).await.unwrap() }
    });
    let deadline = tokio::time::Instant::now() + Duration::from_secs(2);
    while !gate.entered.load(Ordering::SeqCst) {
        assert!(
            tokio::time::Instant::now() < deadline,
            "media read did not reach the content store"
        );
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    let workspace = tokio::time::timeout(
        Duration::from_millis(500),
        app.clone()
            .oneshot(v2_request("GET", "/api/v2/workspace", None)),
    )
    .await
    .expect("workspace request must proceed while media is being read")
    .unwrap();
    assert_eq!(workspace.status(), StatusCode::OK);
    assert_eq!(
        bytes_read.load(Ordering::SeqCst),
        0,
        "range read has not completed yet"
    );
    gate.release();
    let response = media.await.unwrap();
    assert_eq!(response.status(), StatusCode::PARTIAL_CONTENT);
    assert_eq!(
        response
            .headers()
            .get("content-range")
            .unwrap()
            .to_str()
            .unwrap(),
        format!("bytes 1024-2047/{}", large.len())
    );
    let body = to_bytes(response.into_body(), 4096).await.unwrap();
    assert_eq!(&body[..], &large[1024..=2047]);
    assert_eq!(
        bytes_read.load(Ordering::SeqCst),
        body.len(),
        "range request must read only the requested bytes"
    );
}

#[tokio::test]
async fn media_video_blob_streams_with_range_and_auth() {
    let mut server = server();
    let directory = std::env::temp_dir().join(format!("ion-media-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&directory).unwrap();
    server.use_uploads_dir(directory.clone());
    let mut upload = ApiRequest::new(Method::Post, "/api/v2/media/video?page_id=p-home", None)
        .with_header("ion-of-notes-version", API_VERSION)
        .with_header("authorization", format!("Bearer {OWNER_TOKEN}"));
    upload.body_bytes = Some(b"\x00\x00\x00\x18ftypisom\x00\x00\x02\x00isomiso2".to_vec());
    let uploaded = server.handle(&upload);
    assert_eq!(uploaded.status, 201, "{}", uploaded.body);
    let data: serde_json::Value = serde_json::from_str(&uploaded.body).unwrap();
    let id = data["data"]["id"].as_str().expect("video id");
    let app = router(server);

    let unauthenticated = Request::builder()
        .method("GET")
        .uri(format!("/api/v2/media/blob/{id}"))
        .header("authorization", "Bearer invalid-token")
        .body(Body::empty())
        .unwrap();
    let response = app.clone().oneshot(unauthenticated).await.unwrap();
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);

    let ranged = Request::builder()
        .method("GET")
        .uri(format!("/api/v2/media/blob/{id}"))
        .header("authorization", format!("Bearer {OWNER_TOKEN}"))
        .header("range", "bytes=4-7")
        .body(Body::empty())
        .unwrap();
    let response = app.clone().oneshot(ranged).await.unwrap();
    assert_eq!(response.status(), StatusCode::PARTIAL_CONTENT);
    assert_eq!(response.headers().get("content-type").unwrap(), "video/mp4");
    assert_eq!(
        response.headers().get("content-range").unwrap(),
        "bytes 4-7/24"
    );
    let body = to_bytes(response.into_body(), 1024).await.unwrap();
    assert_eq!(&body[..], b"ftyp");

    let invalid_range = Request::builder()
        .method("GET")
        .uri(format!("/api/v2/media/blob/{id}"))
        .header("authorization", format!("Bearer {OWNER_TOKEN}"))
        .header("range", "bytes=999-1000")
        .body(Body::empty())
        .unwrap();
    let response = app.clone().oneshot(invalid_range).await.unwrap();
    assert_eq!(response.status(), StatusCode::RANGE_NOT_SATISFIABLE);

    // Browser playback: exchange the bearer session for a blob-bound ticket
    // usable by media elements on repeated range requests.
    let ticket_request = Request::builder()
        .method("POST")
        .uri(format!("/api/v2/media/blob/{id}/ticket"))
        .header("ion-of-notes-version", API_VERSION)
        .header("authorization", format!("Bearer {OWNER_TOKEN}"))
        .body(Body::empty())
        .unwrap();
    let (status, _, body) = send(&app, ticket_request).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let ticket_body: serde_json::Value = serde_json::from_str(&body).unwrap();
    let ticket = ticket_body["data"]["ticket"].as_str().expect("ticket");
    assert_eq!(
        ticket_body["data"]["stream_url"],
        format!("/api/v2/media/blob/{id}")
    );
    let by_ticket = Request::builder()
        .method("GET")
        .uri(format!("/api/v2/media/blob/{id}?ticket={ticket}"))
        .header("range", "bytes=0-3")
        .body(Body::empty())
        .unwrap();
    let response = app.clone().oneshot(by_ticket).await.unwrap();
    assert_eq!(response.status(), StatusCode::PARTIAL_CONTENT);
    let body = to_bytes(response.into_body(), 1024).await.unwrap();
    assert_eq!(&body[..], b"\0\0\0\x18");
    // The same ticket is reusable for another range within its TTL.
    let again = Request::builder()
        .method("GET")
        .uri(format!("/api/v2/media/blob/{id}?ticket={ticket}"))
        .header("range", "bytes=4-7")
        .body(Body::empty())
        .unwrap();
    let response = app.clone().oneshot(again).await.unwrap();
    assert_eq!(response.status(), StatusCode::PARTIAL_CONTENT);
    // A ticket is bound to the blob id it was issued for.
    let other = Request::builder()
        .method("GET")
        .uri(format!("/api/v2/media/blob/other-id?ticket={ticket}"))
        .body(Body::empty())
        .unwrap();
    let response = app.clone().oneshot(other).await.unwrap();
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    let unknown = Request::builder()
        .method("POST")
        .uri("/api/v2/media/blob/missing/ticket")
        .header("ion-of-notes-version", API_VERSION)
        .header("authorization", format!("Bearer {OWNER_TOKEN}"))
        .body(Body::empty())
        .unwrap();
    let response = app.clone().oneshot(unknown).await.unwrap();
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
    let _ = std::fs::remove_dir_all(directory);
}

#[tokio::test]
async fn upload_send_preserves_non_utf8_bytes() {
    let mut server = server();
    let directory = std::env::temp_dir().join(format!("ion-upload-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&directory).unwrap();
    server.use_uploads_dir(directory.clone());
    let app = router(server);

    let body = serde_json::json!({
        "filename": "raw.bin",
        "content_type": "application/octet-stream",
        "content_length": null,
    })
    .to_string();
    let (status, _, body) =
        send(&app, v2_request("POST", "/api/v2/file_uploads", Some(body))).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let upload: serde_json::Value = serde_json::from_str(&body).unwrap();
    let id = upload["data"]["id"].as_str().expect("upload id");

    let request = Request::builder()
        .method("POST")
        .uri(format!("/api/v2/file_uploads/{id}/send"))
        .header("ion-of-notes-version", API_VERSION)
        .header("authorization", format!("Bearer {OWNER_TOKEN}"))
        .body(Body::from(vec![0xff, 0xfe, 0x00, 0x80]))
        .unwrap();
    let (status, _, _) = send(&app, request).await;
    assert_eq!(status, StatusCode::OK);

    let stored = std::fs::read(directory.join(id)).expect("stored file");
    assert_eq!(stored, vec![0xff, 0xfe, 0x00, 0x80]);
}
