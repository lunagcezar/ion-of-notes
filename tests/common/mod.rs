//! Shared helpers for the integration-test crates.
//!
//! Every file in `tests/` is compiled as its own crate, so shared helpers live
//! in a `common/` submodule rather than `tests/common.rs` — that keeps Cargo
//! from reporting an extra empty test target (Rust Book, ch. 11). Keeping the
//! helpers in one place is the DRY rule: the old inline test modules each had
//! their own copy of the temporary-file generator.

#![allow(dead_code)]

use ion_of_notes::model::PageDraft;
use ion_of_notes::server::{
    API_VERSION, ApiRequest, ApiResponse, Envelope, ListResponse, Method, OWNER_TOKEN,
};
use serde::de::DeserializeOwned;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static COUNTER: AtomicU64 = AtomicU64::new(0);

/// A unique temporary path for one test artifact.
pub fn temp_path(tag: &str, extension: &str) -> PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    std::env::temp_dir().join(format!(
        "ion-of-notes-{tag}-{}-{n}.{extension}",
        std::process::id()
    ))
}

/// Best-effort removal of a test artifact (missing files are fine).
pub fn remove(path: &Path) {
    let _ = std::fs::remove_file(path);
}

/// A unique temporary directory for one test artifact.
pub fn temp_dir(tag: &str) -> PathBuf {
    let path = temp_path(tag, "dir");
    let _ = std::fs::create_dir_all(&path);
    path
}

/// JSON body for a create-page request.
pub fn page_draft_json(title: &str, parent: Option<&str>) -> String {
    serde_json::to_string(&PageDraft {
        title: title.to_string(),
        icon: String::new(),
        parent: parent.map(str::to_string),
    })
    .unwrap()
}

/// Decode the `data` field of a successful JSON envelope.
pub fn data<T: DeserializeOwned>(response: &ApiResponse) -> T {
    let envelope: Envelope<T> = serde_json::from_str(&response.body).unwrap();
    envelope.data.expect("response envelope has no data")
}

/// Build a v2 request as the local owner.
pub fn v2_request(method: Method, path: &str, body: Option<String>) -> ApiRequest {
    v2_request_as(OWNER_TOKEN, method, path, body)
}

/// Build a v2 request as a specific connection token.
pub fn v2_request_as(token: &str, method: Method, path: &str, body: Option<String>) -> ApiRequest {
    ApiRequest::new(method, path, body)
        .with_header("ion-of-notes-version", API_VERSION)
        .with_header("authorization", format!("Bearer {token}"))
}

/// Decode a v2 list envelope.
pub fn list_data<T: DeserializeOwned>(response: &ApiResponse) -> ListResponse<T> {
    let envelope: Envelope<ListResponse<T>> = serde_json::from_str(&response.body).unwrap();
    envelope.data.expect("list envelope has no data")
}

#[cfg(feature = "desktop")]
pub fn paused_workspace_store() -> (
    impl ion_of_notes::store::WorkspaceStore,
    std::sync::mpsc::Sender<()>,
) {
    use std::sync::{Mutex, mpsc};
    use std::time::Duration;

    struct PausedStore(Mutex<mpsc::Receiver<()>>);
    impl ion_of_notes::store::WorkspaceStore for PausedStore {
        fn persist(&self, _: &ion_of_notes::model::Workspace) -> std::io::Result<()> {
            self.0
                .lock()
                .unwrap()
                .recv_timeout(Duration::from_secs(15))
                .map_err(std::io::Error::other)
        }
    }

    let (release, blocked) = mpsc::channel();
    (PausedStore(Mutex::new(blocked)), release)
}

#[cfg(feature = "desktop")]
pub fn controlled_workspace_store() -> (
    impl ion_of_notes::store::WorkspaceStore,
    std::sync::mpsc::Receiver<ion_of_notes::model::Workspace>,
    std::sync::mpsc::Sender<std::io::Result<()>>,
) {
    use ion_of_notes::model::Workspace;
    use std::sync::{Mutex, mpsc};
    use std::time::Duration;

    struct ControlledStore {
        entered: mpsc::Sender<Workspace>,
        release: Mutex<mpsc::Receiver<std::io::Result<()>>>,
    }
    impl ion_of_notes::store::WorkspaceStore for ControlledStore {
        fn persist(&self, workspace: &Workspace) -> std::io::Result<()> {
            self.entered
                .send(workspace.clone())
                .map_err(std::io::Error::other)?;
            self.release
                .lock()
                .unwrap()
                .recv_timeout(Duration::from_secs(10))
                .map_err(std::io::Error::other)?
        }
    }

    let (entered, writing) = mpsc::channel();
    let (release, released) = mpsc::channel();
    (
        ControlledStore {
            entered,
            release: Mutex::new(released),
        },
        writing,
        release,
    )
}

pub async fn start_loopback(app: axum::Router) -> (String, tokio::task::JoinHandle<()>) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let handle = tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    (format!("http://{address}"), handle)
}
