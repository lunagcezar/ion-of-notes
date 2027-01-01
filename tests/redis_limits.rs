//! Redis shared rate limiter (opt-in, spec-137).
//!
//! Set `ION_OF_NOTES_REDIS_TEST_URL` to a disposable Redis instance. Without it
//! the test is a no-op.

#![cfg(feature = "redis")]

mod common;

use ion_of_notes::store::{RateLimitStore, RedisRateLimitStore};

#[test]
fn redis_rate_limit_when_configured() {
    let Some(url) = common::redis_test_url() else {
        return;
    };
    let store = RedisRateLimitStore::open(&url).expect("redis");
    store.health().expect("redis health");
    let key = format!("test-{}", uuid::Uuid::new_v4());
    let window = 60u64;
    let now = 1_000u64;
    assert!(store.check(&key, window, 2, now).expect("first").allowed);
    assert!(store.check(&key, window, 2, now).expect("second").allowed);
    let denied = store.check(&key, window, 2, now).expect("third");
    assert!(!denied.allowed);
    assert!(denied.retry_after > 0);

    let client = redis::Client::open(url).expect("client");
    let mut connection = client.get_connection().expect("connection");
    let _: i64 = redis::cmd("DEL")
        .arg(format!("ion:rate:{key}:{now}"))
        .query(&mut connection)
        .expect("del");
}

#[test]
fn redis_shared_workspace_quota_is_enforced_across_two_servers_and_resets() {
    use ion_of_notes::model::Workspace;
    use ion_of_notes::server::{Method, RequestTransport, WorkspaceServer};
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    let Some(url) = common::redis_test_url() else {
        return;
    };
    let workspace = Workspace::seed("redis-shared-quota");
    let mut linux = WorkspaceServer::new(workspace.clone());
    let mut android = WorkspaceServer::new(workspace);
    let connection_limit = 100;
    let workspace_limit = 10;
    let window = Duration::from_secs(2);
    linux.configure_shared_rate_limits(
        Arc::new(RedisRateLimitStore::open(&url).expect("redis linux")),
        connection_limit,
        workspace_limit,
        window,
    );
    android.configure_shared_rate_limits(
        Arc::new(RedisRateLimitStore::open(&url).expect("redis android")),
        connection_limit,
        workspace_limit,
        window,
    );
    let request = || common::v2_request(Method::Get, "/api/v2/workspace", None);
    for _ in 0..6 {
        assert_eq!(linux.handle(&request()).status, 200);
    }
    for _ in 0..4 {
        assert_eq!(android.handle(&request()).status, 200);
    }
    let denied_linux = linux.handle(&request());
    let denied_android = android.handle(&request());
    assert_eq!(denied_linux.status, 429);
    assert_eq!(denied_android.status, 429);
    let error: ion_of_notes::server::ApiError =
        serde_json::from_str(&denied_linux.body).expect("rate error");
    assert_eq!(error.code, "rate_limited");
    assert_eq!(
        error.additional_data.as_ref().unwrap()["rate_limit_reason"],
        "public_api_space_request_rate_limit"
    );

    let deadline = Instant::now() + Duration::from_secs(6);
    loop {
        let linux_response = linux.handle(&request());
        if linux_response.status == 200 && Instant::now() < deadline {
            let android_response = android.handle(&request());
            if android_response.status == 200 {
                break;
            }
        }
        assert!(
            Instant::now() < deadline,
            "shared quota did not reset in the next fixed window"
        );
        std::thread::sleep(Duration::from_millis(100));
    }
}
