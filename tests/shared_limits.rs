//! Shared SQLite rate-limit tests (spec-041).

mod common;

use ion_of_notes::model::Workspace;
use ion_of_notes::server::{ApiError, ApiResponse, Method, RequestTransport, WorkspaceServer};
use ion_of_notes::store::{RateLimitStore, SqliteStore};
use std::sync::Arc;
use std::time::Duration;

fn error(response: &ApiResponse) -> ApiError {
    serde_json::from_str(&response.body).expect("structured error")
}

#[test]
fn sqlite_rate_limits_are_shared_across_servers() {
    let db = common::temp_path("shared-limits", "sqlite3");
    common::remove(&db);
    let workspace = Workspace::seed("shared-limits");
    let store1 = SqliteStore::open(&db).expect("store 1");
    let store2 = SqliteStore::open(&db).expect("store 2");

    let mut server1 = WorkspaceServer::new(workspace.clone());
    let mut server2 = WorkspaceServer::new(workspace);
    server1.configure_shared_rate_limits(Arc::new(store1), 100, 2, Duration::from_secs(60));
    server2.configure_shared_rate_limits(Arc::new(store2), 100, 2, Duration::from_secs(60));

    assert_eq!(
        server1
            .handle(&common::v2_request(Method::Get, "/api/v2/workspace", None))
            .status,
        200
    );
    assert_eq!(
        server2
            .handle(&common::v2_request(Method::Get, "/api/v2/workspace", None))
            .status,
        200
    );

    let response = server1.handle(&common::v2_request(Method::Get, "/api/v2/workspace", None));
    assert_eq!(response.status, 429);
    let error = error(&response);
    assert_eq!(error.code, "rate_limited");
    assert_eq!(
        error.additional_data.as_ref().unwrap()["rate_limit_reason"],
        "public_api_space_request_rate_limit"
    );

    common::remove(&db);
}

#[test]
fn sqlite_rate_limit_preserves_the_count_across_concurrent_connections() {
    use std::sync::Barrier;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::thread;

    let db = common::temp_path("shared-limits-threads", "sqlite3");
    common::remove(&db);
    let allowed = Arc::new(AtomicUsize::new(0));
    let denied = Arc::new(AtomicUsize::new(0));
    let start = Arc::new(Barrier::new(4));
    let mut handles = Vec::new();
    for _ in 0..4 {
        let db = db.clone();
        let allowed = Arc::clone(&allowed);
        let denied = Arc::clone(&denied);
        let start = Arc::clone(&start);
        handles.push(thread::spawn(move || {
            start.wait();
            let store = SqliteStore::open(&db).expect("connection");
            for _ in 0..50 {
                let hit = store.check("contended", 60, 100, 1_000).expect("check");
                if hit.allowed {
                    allowed.fetch_add(1, Ordering::Relaxed);
                } else {
                    denied.fetch_add(1, Ordering::Relaxed);
                }
            }
        }));
    }
    for handle in handles {
        handle.join().expect("thread");
    }

    assert_eq!(allowed.load(Ordering::Relaxed), 100);
    assert_eq!(denied.load(Ordering::Relaxed), 100);
    common::remove(&db);
}

const CHILD_DATABASE: &str = "ION_TEST_SHARED_LIMITS_CHILD_DATABASE";
const CHILD_EXPECT_LEGACY: &str = "ION_TEST_SHARED_LIMITS_EXPECT_LEGACY";

#[test]
fn sqlite_open_child() {
    let Some(db) = std::env::var_os(CHILD_DATABASE) else {
        return;
    };
    let store = SqliteStore::open(db).expect("open in child process");
    if std::env::var_os(CHILD_EXPECT_LEGACY).is_some() {
        let workspace = store.load_workspace().unwrap().expect("migrated workspace");
        assert_eq!(workspace.pages.len(), Workspace::seed("legacy").pages.len());
    }
    store.check("processes", 60, 100, 100).expect("child write");
}

#[test]
fn sqlite_open_is_coordinated_across_processes() {
    use std::process::{Command, Stdio};

    let executable = std::env::current_exe().expect("integration test executable");
    for state in ["fresh", "initialized", "legacy"] {
        let db = common::temp_path(state, "sqlite3");
        if state == "initialized" {
            SqliteStore::open(&db).expect("initialize fixture");
        } else if state == "legacy" {
            let connection = rusqlite::Connection::open(&db).unwrap();
            connection
                .execute_batch("CREATE TABLE workspace (id INTEGER PRIMARY KEY, json TEXT NOT NULL, updated_at TEXT NOT NULL)")
                .unwrap();
            connection
                .execute(
                    "INSERT INTO workspace VALUES (1, ?1, '')",
                    [serde_json::to_string(&Workspace::seed("legacy")).unwrap()],
                )
                .unwrap();
        }
        let mut children = Vec::new();
        for _ in 0..4 {
            let mut command = Command::new(&executable);
            command
                .args(["--exact", "sqlite_open_child"])
                .env(CHILD_DATABASE, &db)
                .stdout(Stdio::piped())
                .stderr(Stdio::piped());
            if state == "legacy" {
                command.env(CHILD_EXPECT_LEGACY, "1");
            }
            children.push(command.spawn().expect("spawn SQLite opener"));
        }
        let outputs: Vec<_> = children
            .into_iter()
            .map(|child| child.wait_with_output().expect("wait for SQLite opener"))
            .collect();
        for output in outputs {
            assert!(
                output.status.success(),
                "{state}: {}\n{}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            );
        }
        {
            let store = SqliteStore::open(&db).unwrap();
            assert!(!store.check("processes", 60, 4, 100).unwrap().allowed);
        }
        common::remove(&db);
    }
}

#[test]
fn sqlite_open_reports_the_phase_when_journal_setup_is_blocked() {
    let db = common::temp_path("sqlite-exclusive-lock", "sqlite3");
    {
        let connection = rusqlite::Connection::open(&db).unwrap();
        connection.execute_batch("BEGIN EXCLUSIVE").unwrap();
        let error = SqliteStore::open(&db).unwrap_err().to_string();
        assert!(error.contains("journal mode"), "{error}");
        assert!(error.contains(&*db.to_string_lossy()), "{error}");
    }
    common::remove(&db);
}

#[test]
fn sqlite_rate_limit_window_resets() {
    let db = common::temp_path("shared-window", "sqlite3");
    common::remove(&db);
    let store = SqliteStore::open(&db).expect("store");

    assert!(store.check("window", 60, 1, 100).expect("first").allowed);
    let denied = store.check("window", 60, 1, 101).expect("denied");
    assert!(!denied.allowed);
    assert_eq!(denied.retry_after, 59);
    assert!(store.check("window", 60, 1, 160).expect("reset").allowed);

    common::remove(&db);
}
