//! Shared idempotency contract across memory, SQLite and PostgreSQL (spec 0706).

use ion_of_notes::server::{API_VERSION, ApiRequest, Method, RequestTransport, WorkspaceServer};

fn request(key: &str, title: &str) -> ApiRequest {
    ApiRequest::new(
        Method::Post,
        "/api/v2/pages",
        Some(serde_json::json!({"title": title, "icon": ""}).to_string()),
    )
    .with_header("ion-of-notes-version", API_VERSION)
    .with_header("authorization", "Bearer owner-token")
    .with_header("Idempotency-Key", key)
}

/// Exercise replay, duplicate suppression and payload mismatch against one
/// server adapter. Returns the first request so a restarting adapter can
/// replay it after reopening storage.
pub fn assert_idempotency_contract(
    server: &mut WorkspaceServer,
    key: &str,
    title: &str,
) -> ApiRequest {
    let first_request = request(key, title);
    let first = server.handle(&first_request);
    assert_eq!(first.status, 201, "{}", first.body);
    let replay = server.handle(&first_request);
    assert_eq!(replay.status, first.status, "{}", replay.body);
    assert_eq!(
        server
            .workspace
            .pages
            .iter()
            .filter(|page| page.title == title)
            .count(),
        1,
        "replay must not duplicate the page"
    );

    let mismatch = request(key, &format!("{title} different"));
    let conflict = server.handle(&mismatch);
    assert_eq!(
        conflict.status, 409,
        "same key with different payload must conflict: {}",
        conflict.body
    );
    assert!(
        !server
            .workspace
            .pages
            .iter()
            .any(|page| page.title == format!("{title} different"))
    );
    first_request
}

/// Replay a previously committed request after reopening storage and assert
/// that no duplicate effect was created.
pub fn assert_replay_after_restart(
    server: &mut WorkspaceServer,
    first_request: &ApiRequest,
    title: &str,
) {
    let replay = server.handle(first_request);
    assert!(
        (200..300).contains(&replay.status),
        "restart replay failed: {}",
        replay.body
    );
    assert_eq!(
        server
            .workspace
            .pages
            .iter()
            .filter(|page| page.title == title)
            .count(),
        1,
        "restart replay must not duplicate the page"
    );
}
