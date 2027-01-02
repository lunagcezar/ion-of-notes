//! Tests for the client layer (public API only).

mod common;

use ion_of_notes::client::{Client, ClientError, RetryPolicy, encode_body};
use ion_of_notes::model::{FileUpload, Page, PageDraft, Workspace};
use ion_of_notes::server::{
    ApiRequest, ApiResponse, CollabTransport, Method, RequestTransport, WorkspaceServer,
};
use serde::Serialize;
use std::time::Duration;

struct Stub {
    status: u16,
    body: String,
}

impl RequestTransport for Stub {
    fn handle(&mut self, _req: &ApiRequest) -> ApiResponse {
        ApiResponse {
            status: self.status,
            body: self.body.clone(),
            request_id: None,
        }
    }
}

impl CollabTransport for Stub {
    fn crdt_sync(
        &mut self,
        _page_id: &str,
        _state_vector: Option<&[u8]>,
    ) -> Result<(Vec<u8>, Vec<u8>), String> {
        Err("not available".to_string())
    }

    fn apply_crdt_update(
        &mut self,
        _page_id: &str,
        _update: &[u8],
        _actor: &str,
    ) -> Result<Vec<u8>, String> {
        Err("not available".to_string())
    }

    fn subscribe_realtime(
        &self,
    ) -> Option<tokio::sync::broadcast::Receiver<ion_of_notes::server::realtime::ServerMessage>>
    {
        None
    }

    fn publish_awareness(
        &mut self,
        _awareness: ion_of_notes::server::realtime::Awareness,
    ) -> Result<(), String> {
        Err("not available".to_string())
    }
}

fn server() -> WorkspaceServer {
    WorkspaceServer::new(Workspace::seed("client-tests"))
}

#[test]
fn pending_mutation_store_enforces_explicit_budget_and_retention() {
    struct Unavailable;
    impl RequestTransport for Unavailable {
        fn handle(&mut self, _request: &ApiRequest) -> ApiResponse {
            ApiResponse {
                status: 503,
                body: "unavailable".into(),
                request_id: None,
            }
        }
    }

    let mut client = Client::new(Unavailable);
    client.configure_pending_mutations(4, 2048, Duration::from_secs(60));
    let large = "x".repeat(16 * 1024);
    let first_body = serde_json::json!({"title": format!("{large}-0"), "icon": ""}).to_string();
    let first = client
        .v2_request(Method::Post, "/api/v2/pages", Some(first_body.clone()))
        .expect("first pending intent");
    let first_key = first.header("Idempotency-Key").unwrap().to_string();
    for index in 1..4 {
        let body = serde_json::json!({"title": format!("{large}-{index}"), "icon": ""}).to_string();
        client
            .v2_request(Method::Post, "/api/v2/pages", Some(body))
            .expect("within budget");
    }
    let stats = client.pending_mutation_stats();
    assert_eq!(stats.entries, 4);
    assert!(
        stats.bytes <= 2048,
        "pending store must stay within byte budget: {stats:?}"
    );
    assert!(
        stats.bytes < 2048,
        "pending storage must not retain full 16 KiB payloads: {stats:?}"
    );
    let overflow = client.v2_request(
        Method::Post,
        "/api/v2/pages",
        Some(serde_json::json!({"title": format!("{large}-overflow"), "icon": ""}).to_string()),
    );
    assert!(
        matches!(overflow, Err(ClientError::PendingLimit { .. })),
        "a full pending store must fail closed instead of evicting an uncertain identity"
    );
    let repeated = client
        .v2_request(Method::Post, "/api/v2/pages", Some(first_body))
        .expect("existing pending intent still resolves");
    assert_eq!(repeated.header("Idempotency-Key"), Some(first_key.as_str()));
    let stats = client.pending_mutation_stats();
    assert_eq!(stats.entries, 4);
    assert_eq!(stats.capacity_rejections, 1);
    assert!(stats.max_entries == 4 && stats.max_bytes == 2048);

    client.configure_pending_mutations(4, 2048, Duration::ZERO);
    let expired = client
        .v2_request(
            Method::Post,
            "/api/v2/pages",
            Some(serde_json::json!({"title": "after expiry", "icon": ""}).to_string()),
        )
        .expect("expired pending intents release capacity");
    assert!(expired.header("Idempotency-Key").is_some());
    let stats = client.pending_mutation_stats();
    assert_eq!(stats.entries, 0);
    assert!(stats.expired >= 5);
}

#[test]
fn binary_uploads_with_different_content_use_distinct_pending_identities() {
    const VIDEO_A: &[u8] = b"\x00\x00\x00\x18ftypisom\x00\x00\x02\x00isomiso2";
    const VIDEO_B: &[u8] = b"\x00\x00\x00\x18ftypisom\x00\x00\x02\x00isomiso2\x01";

    struct LoseFirstUploadResponse {
        inner: WorkspaceServer,
        lose_next: bool,
    }

    impl RequestTransport for LoseFirstUploadResponse {
        fn handle(&mut self, request: &ApiRequest) -> ApiResponse {
            if self.lose_next
                && request.method == Method::Post
                && request.path.starts_with("/api/v2/media/video")
            {
                self.lose_next = false;
                let committed = self.inner.handle(request);
                assert_eq!(committed.status, 201, "{}", committed.body);
                return ApiResponse {
                    status: 503,
                    body: "simulated lost transport response".into(),
                    request_id: None,
                };
            }
            self.inner.handle(request)
        }
    }

    let directory = common::temp_dir("binary-upload-identities");
    let mut server = WorkspaceServer::new(Workspace::seed("binary upload identities"));
    server.use_uploads_dir(directory.clone());
    let mut client = Client::new(LoseFirstUploadResponse {
        inner: server,
        lose_next: true,
    });
    assert!(matches!(
        client.upload_video_v2(VIDEO_A, Some("p-home")),
        Err(ClientError::Http(503, _))
    ));
    let second = client
        .upload_video_v2(VIDEO_B, Some("p-home"))
        .expect("different binary content must use a fresh idempotency key");
    assert!(!second.id.is_empty());
    assert_eq!(
        client.api().inner.workspace.file_uploads.len(),
        2,
        "both distinct video uploads must be committed"
    );
    drop(client);
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn typed_client_retains_pending_identity_when_success_body_cannot_be_decoded() {
    use ion_of_notes::collab::CollabState;
    use ion_of_notes::model::{CommentInput, ParentDto, RichText};
    use ion_of_notes::store::{NoCollabStore, NoStore};

    struct CorruptFirstSuccess {
        inner: WorkspaceServer,
        corrupt_next: bool,
    }

    impl RequestTransport for CorruptFirstSuccess {
        fn handle(&mut self, request: &ApiRequest) -> ApiResponse {
            let mut response = self.inner.handle(request);
            if self.corrupt_next && (200..300).contains(&response.status) {
                self.corrupt_next = false;
                response.body = response.body.chars().take(24).collect();
            }
            response
        }
    }

    let server = WorkspaceServer::with_stores(
        Workspace::seed("decode-ack"),
        CollabState::new(),
        NoStore,
        NoCollabStore,
    );
    let mut client = Client::new(CorruptFirstSuccess {
        inner: server,
        corrupt_next: true,
    });
    let input = CommentInput {
        parent: ParentDto::Page {
            page_id: "p-home".into(),
        },
        discussion_id: None,
        property_id: None,
        anchor: None,
        rich_text: vec![RichText::text("Decoded once")],
        attachments: Vec::new(),
        display_name: None,
    };
    assert!(matches!(
        client.create_comment_v2(&input),
        Err(ClientError::Decode(_))
    ));
    let comment = client
        .create_comment_v2(&input)
        .expect("retry after decode failure reuses the original pending key");
    assert_eq!(comment.rich_text[0].plain_text(), "Decoded once");
    let comments = client
        .list_comments_v2(Some("p-home"), None)
        .expect("list comments");
    assert_eq!(
        comments
            .iter()
            .filter(|comment| comment
                .rich_text
                .iter()
                .any(|text| text.plain_text() == "Decoded once"))
            .count(),
        1,
        "a 2xx response that could not be decoded must remain uncertain, not start a new intent"
    );
}

#[test]
fn receipt_only_video_upload_resolves_the_record_without_repeating_the_upload() {
    struct LegacyVideo {
        uploads: usize,
        lookups: usize,
        record: Option<FileUpload>,
    }

    impl RequestTransport for LegacyVideo {
        fn handle(&mut self, request: &ApiRequest) -> ApiResponse {
            let (status, body) = match (request.method, request.path.as_str()) {
                (Method::Post, "/api/v2/media/video?page_id=p-home") => {
                    self.uploads += 1;
                    (
                        201,
                        serde_json::json!({"data": {
                            "id": "media-video-legacy", "name": "legacy.mp4", "mime": "video/mp4",
                            "extension": "mp4", "size": 24, "stream_url": "/api/v2/media/blob/media-video-legacy"
                        }}),
                    )
                }
                (Method::Get, "/api/v2/file_uploads/media-video-legacy") => {
                    self.lookups += 1;
                    match &self.record {
                        Some(record) => (200, serde_json::json!({"data": record})),
                        None => (503, serde_json::json!({"error": "metadata unavailable"})),
                    }
                }
                _ => panic!("unexpected request: {}", request.path),
            };
            ApiResponse {
                status,
                body: body.to_string(),
                request_id: None,
            }
        }
    }

    let record: FileUpload = serde_json::from_value(serde_json::json!({
        "object": "file_upload", "id": "media-video-legacy", "status": "uploaded",
        "created_time": "2026-11-08T00:00:00Z", "last_edited_time": "2026-11-08T00:01:00Z",
        "created_by": "m-owner", "page_id": "p-home", "filename": "legacy.mp4",
        "content_type": "video/mp4", "content_length": 24
    }))
    .unwrap();
    for expected in [Some(record), None] {
        let mut client = Client::new(LegacyVideo {
            uploads: 0,
            lookups: 0,
            record: expected.clone(),
        });
        let confirmed = client
            .upload_video_with_record_v2(b"video", Some("p-home"))
            .unwrap();
        assert_eq!(confirmed.receipt.id, "media-video-legacy");
        match expected {
            Some(record) => assert_eq!(confirmed.record.unwrap(), record),
            None => assert!(matches!(confirmed.record, Err(ClientError::Http(503, _)))),
        }
        let api = client.into_inner();
        assert_eq!((api.uploads, api.lookups), (1, 1));
    }
}

#[test]
fn workspace_matches_server_state() {
    let expected = Workspace::seed("client-tests");
    let mut c = Client::new(server());
    assert_eq!(c.workspace().unwrap(), expected);
}

#[test]
fn local_v2_client_uses_the_in_process_owner() {
    let mut c = Client::new(server());
    let workspace = c.workspace_v2().unwrap();
    assert!(!workspace.pages.is_empty());
    assert_eq!(workspace.name, "client-tests");
}

#[test]
fn tokenless_v2_client_is_rejected_by_an_authenticated_server() {
    use ion_of_notes::auth::MemoryAuthStore;
    use ion_of_notes::collab::CollabState;
    use ion_of_notes::store::{NoCollabStore, NoStore};

    let server = WorkspaceServer::with_stores_and_auth(
        Workspace::seed("client-tests"),
        CollabState::new(),
        NoStore,
        NoCollabStore,
        MemoryAuthStore::default(),
    );
    let mut c = Client::new(server);
    match c.workspace_v2().unwrap_err() {
        ClientError::Api(error) => assert_eq!(error.status, 401),
        other => panic!("expected a 401 API error, got {other:?}"),
    }
}

#[test]
fn v2_client_roundtrip() {
    let mut c = Client::with_token(server(), "owner-token");
    let before = c.workspace_v2().unwrap().pages.len();
    let page = c
        .create_page_v2(&PageDraft {
            title: "V2".to_string(),
            icon: "V".to_string(),
            parent: None,
        })
        .unwrap();
    assert_eq!(c.get_page_v2(&page.id).unwrap().title, "V2");
    assert_eq!(c.workspace_v2().unwrap().pages.len(), before + 1);
}

#[test]
fn v2_client_reports_structured_errors() {
    let mut c = Client::with_token(server(), "owner-token");
    let error = c
        .create_page_v2(&PageDraft {
            title: String::new(),
            icon: "P".to_string(),
            parent: None,
        })
        .unwrap_err();
    match error {
        ClientError::Api(error) => {
            assert_eq!(error.status, 400);
            assert_eq!(error.code, "validation_error");
            assert!(!error.request_id.is_empty());
        }
        other => panic!("expected structured api error, got {other:?}"),
    }
}

#[test]
fn v2_client_reports_unauthorized() {
    let mut c = Client::with_token(server(), "wrong-token");
    match c.workspace_v2().unwrap_err() {
        ClientError::Api(error) => {
            assert_eq!(error.status, 401);
            assert_eq!(error.code, "unauthorized");
        }
        other => panic!("expected structured api error, got {other:?}"),
    }
}

#[test]
fn create_then_get_page() {
    let mut c = Client::new(server());
    let page = c
        .create_page(&PageDraft {
            title: "Fresh".to_string(),
            icon: "F".to_string(),
            parent: None,
        })
        .unwrap();
    assert!(!page.id.is_empty());
    assert_eq!(c.get_page(&page.id).unwrap().title, "Fresh");
}

#[test]
fn update_page_changes_title() {
    let mut c = Client::new(server());
    let mut page = c.workspace().unwrap().pages[0].clone();
    page.title = "Renamed".to_string();
    c.update_page(&page).unwrap();
    assert_eq!(c.get_page(&page.id).unwrap().title, "Renamed");
}

#[test]
fn delete_page_makes_it_unavailable() {
    let mut c = Client::new(server());
    let id = c.workspace().unwrap().pages[0].id.clone();
    c.delete_page(&id).unwrap();
    assert!(matches!(c.get_page(&id), Err(ClientError::NotFound(_))));
}

#[test]
fn search_results_decode() {
    let mut c = Client::new(server());
    let results = c.search("getting").unwrap();
    assert!(!results.is_empty());
    assert_eq!(results[0].page_title, "Getting Started");
}

#[test]
fn http_error_maps_to_client_error() {
    let mut c = Client::new(Stub {
        status: 500,
        body: "boom".to_string(),
    });
    assert_eq!(
        c.workspace(),
        Err(ClientError::Http(500, "boom".to_string()))
    );
}

#[test]
fn bad_json_maps_to_decode_error() {
    let mut c = Client::new(Stub {
        status: 200,
        body: "{not json".to_string(),
    });
    assert!(matches!(c.workspace(), Err(ClientError::Decode(_))));
}

struct FailingSerialize;

impl Serialize for FailingSerialize {
    fn serialize<S>(&self, _serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        Err(<S::Error as serde::ser::Error>::custom("encode failed"))
    }
}

#[test]
fn encode_failure_maps_to_encode_error() {
    let error = encode_body(&FailingSerialize).unwrap_err();
    assert!(matches!(error, ClientError::Encode(_)));
    assert!(error.to_string().contains("encode failed"));
}

#[test]
fn page_versions_are_newest_first_after_updates() {
    let mut c = Client::new(server());
    let mut page = c.get_page("p-home").unwrap();
    page.title = "First revision".to_string();
    page = c.update_page(&page).unwrap();
    page.title = "Second revision".to_string();
    c.update_page(&page).unwrap();

    let versions = c.page_versions("p-home").unwrap();
    assert!(versions.len() >= 2);
    assert!(
        versions
            .windows(2)
            .all(|pair| pair[0].version > pair[1].version)
    );
    assert!(versions.iter().any(|v| v.title == "Second revision"));
}

#[test]
fn retry_policy_respects_retry_after_and_caps_attempts() {
    let policy = RetryPolicy::default();

    let limited = policy.decide(Method::Get, 429, Some("rate_limited"), Some(7), 0, 0);
    assert!(limited.retry);
    assert_eq!(limited.delay_millis, 7_000);

    let blocked = policy.decide(
        Method::Get,
        429,
        Some("public_api_request_blocked"),
        Some(7),
        0,
        0,
    );
    assert!(!blocked.retry);

    let overload = policy.decide(Method::Post, 529, Some("service_overload"), None, 0, 0);
    assert!(overload.retry);
    assert_eq!(overload.delay_millis, 1_000);

    let write_timeout = policy.decide(Method::Post, 503, Some("service_unavailable"), None, 0, 0);
    assert!(!write_timeout.retry);

    let read_timeout = policy.decide(Method::Get, 503, None, None, 1, 250);
    assert!(read_timeout.retry);
    assert_eq!(read_timeout.delay_millis, 2_250);

    let exhausted = policy.decide(Method::Get, 429, Some("rate_limited"), Some(1), 5, 0);
    assert!(!exhausted.retry);
}

#[test]
fn replace_workspace_roundtrip() {
    let mut c = Client::new(server());
    let mut replacement = Workspace::new("replaced");
    replacement
        .add_page(Page::new("only", "Only page", "O"))
        .unwrap();
    let returned = c.replace_workspace(&replacement).unwrap();
    assert_eq!(returned.name, "replaced");
    assert_eq!(returned.pages.len(), 1);
    assert_eq!(c.workspace().unwrap().pages[0].title, "Only page");
}

#[test]
fn typed_video_download_validates_ids_and_forwards_the_bearer_token() {
    use ion_of_notes::client::MediaTransport;
    use std::sync::{Arc, Mutex};

    type CallLog = Arc<Mutex<Vec<(String, Option<String>)>>>;

    struct RecordingMedia {
        calls: CallLog,
    }

    impl RequestTransport for RecordingMedia {
        fn handle(&mut self, _request: &ApiRequest) -> ApiResponse {
            panic!("binary media reads must not go through JSON requests")
        }
    }

    impl MediaTransport for RecordingMedia {
        fn download_video_content(
            &self,
            id: &str,
            bearer: Option<&str>,
        ) -> Result<Vec<u8>, ClientError> {
            self.calls
                .lock()
                .unwrap()
                .push((id.to_owned(), bearer.map(str::to_owned)));
            Ok(b"\x00\x00\x00\x18ftypisom\x00\x00\x02\x00isomiso2".to_vec())
        }
    }

    let calls = Arc::new(Mutex::new(Vec::new()));
    let client = Client::with_token(
        RecordingMedia {
            calls: Arc::clone(&calls),
        },
        "session-secret",
    );
    let bytes = client.download_video("media-video-1").unwrap();
    assert_eq!(&bytes[4..8], b"ftyp");
    assert!(matches!(
        client.download_video("../escape"),
        Err(ClientError::NotFound(_))
    ));
    assert_eq!(
        calls.lock().unwrap().as_slice(),
        &[(
            "media-video-1".to_string(),
            Some("session-secret".to_string())
        )]
    );
}

#[test]
fn incremental_page_commands_duplicate_trash_restore_and_reorder() {
    let workspace = Workspace::seed("page commands");
    let mut client = Client::new(WorkspaceServer::new(workspace));
    let initial = client.workspace().expect("workspace");
    let copy = client.duplicate_page_v2("p-home").expect("duplicate page");
    assert!(!copy.id.is_empty());
    assert!(copy.title.ends_with("(copy)"));
    assert_ne!(copy.id, "p-home");
    let original = initial.page("p-home").unwrap();
    for (old, new) in original.blocks.iter().zip(copy.blocks.iter()) {
        assert_ne!(old.id, new.id, "duplicated blocks get fresh identities");
    }
    let after_copy = client.workspace().expect("workspace");
    assert_eq!(after_copy.pages.len(), initial.pages.len() + 1);

    let trashed = client.trash_page_v2("p-home").expect("trash");
    assert!(trashed.contains(&"p-home".to_string()));
    let after_trash = client.workspace().expect("workspace");
    assert!(after_trash.page("p-home").unwrap().trashed);
    let restored = client.restore_page_v2("p-home").expect("restore");
    assert!(restored.contains(&"p-home".to_string()));
    let after_restore = client.workspace().expect("workspace");
    assert!(!after_restore.page("p-home").unwrap().trashed);

    let ids: Vec<String> = after_restore
        .pages
        .iter()
        .rev()
        .map(|page| page.id.clone())
        .collect();
    let reordered = client.reorder_pages_v2(&ids).expect("reorder");
    assert_eq!(reordered, ids);
    let after_reorder = client.workspace().expect("workspace");
    assert_eq!(
        after_reorder
            .pages
            .iter()
            .map(|page| page.id.clone())
            .collect::<Vec<_>>(),
        ids
    );
    let version = after_reorder.version;
    assert!(
        client.reorder_pages_v2(&ids[..ids.len() - 1]).is_err(),
        "incomplete order is rejected"
    );
    assert_eq!(client.workspace().unwrap().version, version);
}

#[test]
fn trash_restore_trash_executes_a_fresh_logical_intent_after_lost_ack() {
    struct LoseFirstTrash {
        inner: WorkspaceServer,
        lose_next: bool,
    }

    impl RequestTransport for LoseFirstTrash {
        fn handle(&mut self, request: &ApiRequest) -> ApiResponse {
            if self.lose_next && request.path == "/api/v2/pages/p-home/trash" {
                self.lose_next = false;
                let committed = self.inner.handle(request);
                assert_eq!(committed.status, 200, "{}", committed.body);
                return ApiResponse {
                    status: 503,
                    body: "simulated lost trash response".into(),
                    request_id: None,
                };
            }
            self.inner.handle(request)
        }
    }

    impl CollabTransport for LoseFirstTrash {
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

    let mut client = Client::new(LoseFirstTrash {
        inner: WorkspaceServer::new(Workspace::seed("logical slots")),
        lose_next: true,
    });
    assert!(matches!(
        client.trash_page_v2("p-home"),
        Err(ClientError::Http(503, _))
    ));
    assert_eq!(client.pending_mutation_stats().entries, 1);
    client
        .restore_page_v2("p-home")
        .expect("restore succeeds and supersedes the old trash intent");
    client
        .trash_page_v2("p-home")
        .expect("a new trash after restore executes fresh");
    let page = client.get_page_v2("p-home").expect("page");
    assert!(
        page.trashed,
        "trash -> restore -> trash must leave the page trashed instead of replaying the old trash receipt"
    );
}

#[test]
fn shared_comment_error_classification_separates_permanent_and_retryable() {
    use ion_of_notes::client::{CommentErrorKind, CommentOperationError};
    use ion_of_notes::server::ApiError;

    let permanent_api = ClientError::Api(Box::new(ApiError::new(
        400,
        "validation_error",
        "comment input is invalid",
        "req-1",
    )));
    let permanent = CommentOperationError::classify(&permanent_api);
    assert_eq!(permanent.kind, CommentErrorKind::Permanent);
    assert!(permanent.is_permanent());
    assert_eq!(permanent.message, permanent_api.to_string());

    let retryable_503 = ClientError::Http(503, "unavailable".into());
    let retryable = CommentOperationError::classify(&retryable_503);
    assert_eq!(retryable.kind, CommentErrorKind::Retryable);
    assert!(!retryable.is_permanent());
    assert_eq!(retryable.status, Some(503));

    assert!(
        CommentOperationError::classify(&ClientError::NotFound("missing".into())).is_permanent()
    );
    assert!(
        CommentOperationError::classify(&ClientError::Decode("truncated".into())).is_retryable()
    );
    let local = CommentOperationError::classify(&ClientError::Encode("missing file".into()));
    assert_eq!(local.kind, CommentErrorKind::LocalRejected);
    assert!(local.is_local_rejection());
    assert!(!local.is_retryable());
}

#[test]
fn parent_lifecycle_confirmation_supersedes_descendant_lost_ack_intent() {
    struct LoseFirstChildTrash {
        inner: WorkspaceServer,
        lose_next: bool,
    }

    impl RequestTransport for LoseFirstChildTrash {
        fn handle(&mut self, request: &ApiRequest) -> ApiResponse {
            if self.lose_next && request.path == "/api/v2/pages/child/trash" {
                self.lose_next = false;
                let committed = self.inner.handle(request);
                assert_eq!(committed.status, 200, "{}", committed.body);
                return ApiResponse {
                    status: 503,
                    body: "simulated lost child trash response".into(),
                    request_id: None,
                };
            }
            self.inner.handle(request)
        }
    }

    impl CollabTransport for LoseFirstChildTrash {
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

    let mut workspace = Workspace::seed("descendant lifecycle slots");
    let mut child = Page::new("child", "Child", "");
    child.parent = Some("p-home".to_string());
    workspace.add_page(child).unwrap();
    let mut client = Client::new(LoseFirstChildTrash {
        inner: WorkspaceServer::new(workspace),
        lose_next: true,
    });
    assert!(matches!(
        client.trash_page_v2("child"),
        Err(ClientError::Http(503, _))
    ));
    assert_eq!(client.pending_mutation_stats().entries, 1);
    client
        .trash_page_v2("p-home")
        .expect("trashing parent confirms the affected child subtree");
    assert!(!client.get_page_v2("child").unwrap().parent.is_none());
    client
        .restore_page_v2("p-home")
        .expect("restoring parent subtree succeeds");
    assert!(!client.get_page_v2("child").unwrap().trashed);
    client
        .trash_page_v2("child")
        .expect("new child trash after parent restore executes fresh");
    assert!(
        client.get_page_v2("child").unwrap().trashed,
        "descendant lifecycle previously-uncertain trash must be superseded by parent confirmation"
    );
}

#[test]
fn incremental_confirmation_includes_every_page_changed_by_structural_mutations() {
    let workspace = Workspace::seed("incremental structural confirmation");
    let mut client = Client::new(WorkspaceServer::new(workspace));
    let base = client.workspace_v2().expect("base workspace");
    let initial = client
        .workspace_confirmation_v2(0)
        .expect("initial confirmation");
    let cursor = initial.collaboration_cursor;

    let affected = client
        .trash_page_v2("p-projects")
        .expect("trash parent subtree");
    assert!(affected.contains(&"p-projects".to_string()));
    assert!(affected.contains(&"p-tasks".to_string()));
    let mut start = client.get_page_v2("p-start").expect("start page");
    start.title = "Independent edit".into();
    client.update_page_v2(&start).expect("independent patch");

    let confirmation = client
        .workspace_confirmation_v2(cursor)
        .expect("incremental confirmation");
    assert!(
        !confirmation.reset_required,
        "structural plan covers affected pages without a full reset"
    );
    assert!(
        confirmation
            .pages
            .iter()
            .any(|page| page.id == "p-tasks" && page.trashed),
        "descendant trashed by the parent mutation must be in the delta: {:?}",
        confirmation
            .pages
            .iter()
            .map(|page| &page.id)
            .collect::<Vec<_>>()
    );
    let reconstructed = confirmation
        .apply_to(&base)
        .expect("confirmation reconstructs workspace");
    let full = client.workspace_v2().expect("full workspace");
    assert_eq!(reconstructed, full);
    assert_eq!(
        reconstructed.compute_revision_digest(),
        reconstructed.revision_digest
    );
    assert!(
        reconstructed
            .page("p-tasks")
            .is_some_and(|page| page.trashed),
        "reconstructed workspace keeps the trashed descendant"
    );
}

#[test]
fn incremental_confirmation_tracks_moves_restores_markers_and_duplicates() {
    let workspace = Workspace::seed("incremental move confirmation");
    let mut client = Client::new(WorkspaceServer::new(workspace));
    let mut base = client.workspace_v2().expect("base workspace");
    let mut cursor = client
        .workspace_confirmation_v2(0)
        .expect("initial confirmation")
        .collaboration_cursor;

    client
        .trash_page_v2("p-projects")
        .expect("trash projects subtree");
    client
        .restore_page_v2("p-projects")
        .expect("restore subtree");
    client
        .move_page_v2("p-tasks", Some("p-home"))
        .expect("move task between parents");
    let copy = client.duplicate_page_v2("p-home").expect("duplicate home");
    let confirmation = client
        .workspace_confirmation_v2(cursor)
        .expect("confirmation after structural batch");
    assert!(!confirmation.reset_required);
    let reconstructed = confirmation
        .apply_to(&base)
        .expect("base candidate may fail after delete-free batch");
    let full = client.workspace_v2().expect("full workspace");
    assert_eq!(reconstructed, full);
    assert!(reconstructed.page(&copy.id).is_some());
    let home = reconstructed.page("p-home").expect("home");
    let has_task_marker = |page: &Page| {
        page.blocks
            .iter()
            .any(|block| block.kind.is_child_page() && block.text == "p-tasks")
    };
    assert!(has_task_marker(home));
    assert!(
        !reconstructed
            .page("p-projects")
            .is_some_and(has_task_marker),
        "old parent marker must be removed in reconstructed workspace"
    );
    assert_eq!(
        reconstructed.compute_revision_digest(),
        reconstructed.revision_digest
    );

    base = full;
    cursor = confirmation.collaboration_cursor;
    client
        .restore_page_v2("p-tasks")
        .expect("restore of active page stays coherent");
    let _ = base;
    let _ = cursor;
}

#[test]
fn workspace_replace_rejects_semantically_inconsistent_hierarchy() {
    let workspace = Workspace::seed("replace integrity");
    let mut client = Client::new(WorkspaceServer::new(workspace));
    let mut replacement = client.workspace_v2().expect("current workspace");
    // p-tasks is the active child of p-projects.
    replacement.page_mut("p-projects").unwrap().trashed = true;
    let result = client.replace_workspace_v2(&replacement);
    assert!(
        result.is_err(),
        "replacement with an active page under a trashed parent must be rejected"
    );
    let current = client.workspace_v2().expect("workspace unchanged");
    assert!(!current.page("p-projects").unwrap().trashed);
    assert!(!current.page("p-tasks").unwrap().trashed);
}

#[test]
fn create_and_move_reject_trashed_or_invalid_parents_without_mutation() {
    let workspace = Workspace::seed("parent admission");
    let mut client = Client::new(WorkspaceServer::new(workspace));
    client.trash_page_v2("p-home").expect("trash parent");
    let before = client.workspace_v2().expect("workspace");

    let created = client.create_page_v2(&PageDraft {
        title: "Under trash".into(),
        icon: String::new(),
        parent: Some("p-home".into()),
    });
    assert!(
        created.is_err(),
        "creating a page under a trashed parent must be rejected"
    );
    let moved = client.move_page_v2("p-start", Some("p-home"));
    assert!(
        moved.is_err(),
        "moving an active page under a trashed parent must be rejected"
    );
    let missing = client.move_page_v2("p-start", Some("missing-parent"));
    assert!(missing.is_err());
    let after = client.workspace_v2().expect("workspace unchanged");
    assert_eq!(
        after, before,
        "rejected mutations must not change workspace"
    );
    assert!(after.page("p-home").unwrap().trashed);
    assert!(after.page("p-start").unwrap().parent.is_none());
}

#[test]
fn conventional_patch_rejects_structural_fields_without_mutation() {
    let workspace = Workspace::seed("patch structural admission");
    let mut client = Client::new(WorkspaceServer::new(workspace));
    let original = client.get_page_v2("p-home").expect("page");
    let before = client.workspace_v2().expect("workspace");
    for mutate in [
        |page: &mut Page| page.parent = Some("p-start".into()),
        |page: &mut Page| page.parent = Some("missing-parent".into()),
        |page: &mut Page| page.trashed = true,
    ] {
        let mut candidate = original.clone();
        mutate(&mut candidate);
        let result = client.update_page_v2(&candidate);
        assert!(
            result.is_err(),
            "structural PATCH must be rejected: parent={:?} trashed={}",
            candidate.parent,
            candidate.trashed
        );
        assert_eq!(client.workspace_v2().expect("workspace unchanged"), before);
        assert_eq!(
            client.get_page_v2("p-home").expect("page unchanged"),
            original
        );
    }
    let mut valid = original.clone();
    valid.title = "Valid PATCH".into();
    let saved = client.update_page_v2(&valid).expect("content PATCH");
    assert_eq!(saved.title, "Valid PATCH");
    assert_eq!(saved.parent, original.parent);
    assert!(!saved.trashed);
}

#[test]
fn recreated_page_rejects_pre_delete_edit_token() {
    let workspace = Workspace::seed("recreation tombstone");
    let mut client = Client::new(WorkspaceServer::new(workspace));
    let old_page = client.get_page_v2("p-start").expect("original page");
    assert_eq!(old_page.edit_revision, 0);
    client.delete_page_v2("p-start").expect("delete page");

    let mut recreated = client.workspace_v2().expect("workspace after delete");
    let current_digest = recreated.revision_digest.clone();
    let mut fresh = Page::new("p-start", "Restored page", "");
    fresh.blocks = old_page.blocks.clone();
    recreated.add_page(fresh).expect("add recreated page");
    recreated.revision_digest = current_digest;
    let replaced = client
        .replace_workspace_v2(&recreated)
        .expect("replace workspace with recreated page");
    let new_page = replaced.page("p-start").expect("recreated page");
    assert!(
        new_page.edit_revision > old_page.edit_revision,
        "recreated identity must start above the deleted revision: old={} new={}",
        old_page.edit_revision,
        new_page.edit_revision
    );

    let mut stale = old_page;
    stale.favorite = !stale.favorite;
    stale.title = "Stale overwrite".into();
    let result = client.update_page_v2(&stale);
    assert!(
        result.is_err(),
        "pre-delete edit token must not update a recreated page"
    );
    assert_eq!(
        client
            .get_page_v2("p-start")
            .expect("recreated page after stale PATCH")
            .title,
        "Restored page"
    );
}

#[test]
fn mutation_responses_return_normalized_page_revisions() {
    let workspace = Workspace::seed("response normalization");
    let mut client = Client::new(WorkspaceServer::new(workspace));
    let original = client.get_page_v2("p-home").expect("page");
    let noop = client
        .update_page_v2(&original)
        .expect("no-op content PATCH");
    assert_eq!(
        noop.edit_revision, original.edit_revision,
        "no-op PATCH response revision must match persisted state"
    );
    assert_eq!(client.get_page_v2("p-home").expect("GET"), noop);

    let mut edited = noop.clone();
    edited.title = "Edited after no-op".into();
    let edited = client
        .update_page_v2(&edited)
        .expect("second PATCH uses returned revision");
    assert_eq!(edited.edit_revision, original.edit_revision + 1);
    assert_eq!(client.get_page_v2("p-home").expect("GET"), edited);

    let copy = client
        .duplicate_page_v2("p-home")
        .expect("duplicate updated page");
    assert_eq!(
        copy.edit_revision, 0,
        "duplicated page response must use new-page revision policy"
    );
    assert_eq!(client.get_page_v2(&copy.id).expect("GET copy"), copy);
    let mut copy_edit = copy;
    copy_edit.title = "Copy edited".into();
    let saved_copy = client
        .update_page_v2(&copy_edit)
        .expect("copy response token is immediately usable");
    assert_eq!(saved_copy.edit_revision, 1);
    assert_eq!(
        client.get_page_v2(&saved_copy.id).expect("GET saved copy"),
        saved_copy
    );
}

#[test]
fn shared_mutation_pipeline_normalizes_create_move_update_and_duplicate() {
    let workspace = Workspace::seed("mutation pipeline");
    let mut client = Client::new(WorkspaceServer::new(workspace));
    let created = client
        .create_page_v2(&PageDraft {
            title: "Pipeline child".into(),
            icon: "P".into(),
            parent: Some("p-home".into()),
        })
        .expect("create candidate");
    assert_eq!(created.edit_revision, 0);
    assert_eq!(
        client.get_page_v2(&created.id).expect("get created"),
        created
    );

    let moved = client
        .move_page_v2(&created.id, Some("p-start"))
        .expect("move candidate");
    assert_eq!(moved.edit_revision, 1);
    assert_eq!(client.get_page_v2(&created.id).expect("get moved"), moved);

    let mut noop = moved.clone();
    noop.icon = "P".into();
    let noop = client.update_page_v2(&noop).expect("noop patch");
    assert_eq!(noop.edit_revision, moved.edit_revision);
    assert_eq!(client.get_page_v2(&created.id).expect("get noop"), noop);

    let mut child = noop;
    child.title = "Pipeline child edited".into();
    let edited = client.update_page_v2(&child).expect("content patch");
    assert_eq!(edited.edit_revision, moved.edit_revision + 1);
    assert_eq!(client.get_page_v2(&created.id).expect("get edited"), edited);

    let copy = client
        .duplicate_page_v2(&created.id)
        .expect("duplicate candidate");
    assert_eq!(copy.edit_revision, 0);
    assert_eq!(client.get_page_v2(&copy.id).expect("get copy"), copy);
}

#[test]
fn workspace_replace_keeps_server_owned_edit_revisions_monotonic() {
    let workspace = Workspace::seed("replace revisions");
    let mut client = Client::new(WorkspaceServer::new(workspace));
    let original_page = client.get_page_v2("p-home").expect("original page");
    assert_eq!(original_page.edit_revision, 0);
    let mut updated = original_page.clone();
    updated.title = "Updated title".into();
    let updated = client.update_page_v2(&updated).expect("confirmed edit");
    assert_eq!(updated.edit_revision, 1);

    let mut replacement = client.workspace_v2().expect("current workspace");
    let retained_digest = replacement.revision_digest.clone();
    let mut historical = original_page.clone();
    historical.title = "Restored title".into();
    historical.edit_revision = 0;
    *replacement.page_mut("p-home").unwrap() = historical;
    replacement.revision_digest = retained_digest;
    let replaced = client
        .replace_workspace_v2(&replacement)
        .expect("workspace replacement");
    let restored = replaced.page("p-home").expect("replaced page");
    assert_eq!(restored.title, "Restored title");
    assert_eq!(
        restored.edit_revision, 2,
        "server must advance the persisted revision instead of accepting a regressed token"
    );

    let mut stale = original_page;
    stale.favorite = !stale.favorite;
    stale.title = "Stale overwrite".into();
    let result = client.update_page_v2(&stale);
    assert!(
        result.is_err(),
        "a PATCH using the pre-replacement token must be rejected"
    );
    assert_eq!(
        client
            .get_page_v2("p-home")
            .expect("page after stale patch")
            .title,
        "Restored title"
    );
}

#[test]
fn incremental_confirmation_rejects_tampered_digest_and_content() {
    let workspace = Workspace::seed("confirmation digest validation");
    let mut client = Client::new(WorkspaceServer::new(workspace));
    let before = client.workspace_v2().expect("base workspace");
    let cursor = client
        .workspace_confirmation_v2(0)
        .expect("initial confirmation")
        .collaboration_cursor;
    let mut page = client.get_page_v2("p-home").expect("page");
    page.title = "Digest checked".into();
    client.update_page_v2(&page).expect("patch");
    let confirmation = client
        .workspace_confirmation_v2(cursor)
        .expect("confirmation");
    let reconstructed = confirmation
        .apply_to(&before)
        .expect("valid confirmation reconstructs");
    assert_eq!(
        reconstructed.compute_revision_digest(),
        confirmation.revision_digest
    );

    let mut wrong_digest = confirmation.clone();
    wrong_digest.revision_digest = "not-the-workspace-digest".into();
    assert!(
        wrong_digest.apply_to(&before).is_none(),
        "recomputed digest mismatch must request a full snapshot"
    );

    let mut wrong_content = confirmation.clone();
    wrong_content.pages[0].title = "Tampered payload".into();
    assert!(
        wrong_content.apply_to(&before).is_none(),
        "payload changes must fail the digest check"
    );
}

#[test]
fn incremental_workspace_confirmation_reconstructs_saved_workspace() {
    let workspace = Workspace::seed("incremental confirmation");
    let mut client = Client::new(WorkspaceServer::new(workspace));
    let before = client.workspace_v2().expect("base workspace");
    let since = before.version;
    let mut page = client.get_page_v2("p-home").expect("page");
    page.title = "Confirmed incrementally".into();
    client.update_page_v2(&page).expect("patch");
    let confirmation = client
        .workspace_confirmation_v2(since)
        .expect("incremental confirmation");
    assert!(!confirmation.reset_required);
    assert!(
        confirmation
            .pages
            .iter()
            .any(|page| page.id == "p-home" && page.title == "Confirmed incrementally"),
        "confirmation must include only the changed page payload: {:?}",
        confirmation.pages
    );
    let reconstructed = confirmation
        .apply_to(&before)
        .expect("confirmation reconstructs workspace from base");
    let full = client.workspace_v2().expect("full workspace");
    assert_eq!(reconstructed, full);
    assert_eq!(
        reconstructed.compute_revision_digest(),
        reconstructed.revision_digest
    );

    let since = full.version;
    let ids: Vec<String> = full
        .pages
        .iter()
        .rev()
        .map(|page| page.id.clone())
        .collect();
    client.reorder_pages_v2(&ids).expect("reorder");
    let reset = client
        .workspace_confirmation_v2(since)
        .expect("synthetic structural change requests reset");
    assert!(
        reset.reset_required,
        "page order/structural mutations without per-page delta information must require a full snapshot"
    );
    assert!(reset.apply_to(&full).is_none());
}
