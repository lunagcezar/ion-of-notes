//! Shared helpers for the integration-test crates.
//!
//! Every file in `tests/` is compiled as its own crate, so shared helpers live
//! in a `common/` submodule rather than `tests/common.rs` — that keeps Cargo
//! from reporting an extra empty test target (Rust Book, ch. 11). Keeping the
//! helpers in one place is the DRY rule: the old inline test modules each had
//! their own copy of the temporary-file generator.

#![allow(dead_code)]

pub mod history_contract;
pub mod idempotency;
#[cfg(feature = "postgres")]
pub mod postgres_interleaving;
pub mod sequence;
pub mod transactional;

use ion_of_notes::model::PageDraft;
use ion_of_notes::server::{
    API_VERSION, ApiRequest, ApiResponse, Envelope, ListResponse, Method, OWNER_TOKEN,
};
use serde::de::DeserializeOwned;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static COUNTER: AtomicU64 = AtomicU64::new(0);

/// Shared opt-in integration URL resolver. Without the URL the test reports an
/// explicit skip and returns; setting the matching REQUIRE variable makes a
/// missing URL a hard failure instead of a silent pass.
pub fn external_test_url(url_key: &str, require_key: &str, service: &str) -> Option<String> {
    match std::env::var(url_key) {
        Ok(url) if !url.trim().is_empty() => Some(url),
        _ => {
            if std::env::var(require_key).is_ok_and(|value| value == "1") {
                panic!(
                    "{service} verification was requested by {require_key}=1 but {url_key} is not configured"
                );
            }
            eprintln!(
                "SKIPPED: {service} integration test requires {url_key} (set {require_key}=1 to require it)"
            );
            None
        }
    }
}

pub fn postgres_test_url() -> Option<String> {
    external_test_url(
        "ION_OF_NOTES_POSTGRES_TEST_URL",
        "ION_OF_NOTES_REQUIRE_POSTGRES_TESTS",
        "PostgreSQL",
    )
}

pub fn redis_test_url() -> Option<String> {
    external_test_url(
        "ION_OF_NOTES_REDIS_TEST_URL",
        "ION_OF_NOTES_REQUIRE_REDIS_TESTS",
        "Redis",
    )
}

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

#[cfg(windows)]
pub fn assert_owner_private_acl(path: &Path) {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Foundation::{ERROR_SUCCESS, LocalFree};
    use windows_sys::Win32::Security::Authorization::{GetNamedSecurityInfoW, SE_FILE_OBJECT};
    use windows_sys::Win32::Security::{
        ACE_HEADER, ACL, ACL_SIZE_INFORMATION, AclSizeInformation, DACL_SECURITY_INFORMATION,
        GetAce, GetAclInformation, INHERITED_ACE,
    };

    let wide: Vec<u16> = path
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let mut dacl: *mut ACL = std::ptr::null_mut();
    let mut descriptor: *mut std::ffi::c_void = std::ptr::null_mut();
    let status = unsafe {
        GetNamedSecurityInfoW(
            wide.as_ptr(),
            SE_FILE_OBJECT,
            DACL_SECURITY_INFORMATION,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &mut dacl,
            std::ptr::null_mut(),
            &mut descriptor,
        )
    };
    assert_eq!(status, ERROR_SUCCESS, "read private DACL");
    assert!(!dacl.is_null());
    let mut info: ACL_SIZE_INFORMATION = unsafe { std::mem::zeroed() };
    assert_ne!(
        unsafe {
            GetAclInformation(
                dacl,
                (&mut info as *mut ACL_SIZE_INFORMATION).cast(),
                std::mem::size_of::<ACL_SIZE_INFORMATION>() as u32,
                AclSizeInformation,
            )
        },
        0,
        "read ACL size"
    );
    assert_eq!(info.AceCount, 1, "private path grants only one identity");
    let mut ace: *mut std::ffi::c_void = std::ptr::null_mut();
    assert_ne!(
        unsafe { GetAce(dacl, 0, &mut ace) },
        0,
        "read the single ACE"
    );
    let header = unsafe { &*(ace as *const ACE_HEADER) };
    assert_eq!(
        header.AceFlags & INHERITED_ACE as u8,
        0,
        "private path must not inherit ACEs"
    );
    unsafe {
        LocalFree(descriptor);
    }
}

/// A unique temporary directory for one test artifact.
///
/// A process-id reuse can collide with a directory left by an earlier run, so
/// clear any stale directory before handing it to a test that expects a fresh
/// workspace.
pub fn temp_dir(tag: &str) -> PathBuf {
    let path = temp_path(tag, "dir");
    let _ = std::fs::remove_dir_all(&path);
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

pub struct ControlledCatalogWriter {
    entered: std::sync::Mutex<std::sync::mpsc::Sender<ion_of_notes::model::WorkspaceCatalog>>,
    release: std::sync::Mutex<std::sync::mpsc::Receiver<std::io::Result<()>>>,
}

impl ion_of_notes::app::desktop_session::CatalogWriter for ControlledCatalogWriter {
    fn write(
        &self,
        _path: &std::path::Path,
        catalog: &ion_of_notes::model::WorkspaceCatalog,
    ) -> std::io::Result<()> {
        self.entered
            .lock()
            .unwrap()
            .send(catalog.clone())
            .map_err(std::io::Error::other)?;
        self.release
            .lock()
            .unwrap()
            .recv_timeout(std::time::Duration::from_secs(15))
            .map_err(std::io::Error::other)?
    }
}

/// Catalog writer that reports each proposed catalog and waits for a result.
pub fn controlled_catalog_writer() -> (
    std::sync::Arc<ControlledCatalogWriter>,
    std::sync::mpsc::Receiver<ion_of_notes::model::WorkspaceCatalog>,
    std::sync::mpsc::Sender<std::io::Result<()>>,
) {
    use std::sync::{Arc, Mutex, mpsc};

    let (entered_tx, entered_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    let writer = Arc::new(ControlledCatalogWriter {
        entered: Mutex::new(entered_tx),
        release: Mutex::new(release_rx),
    });
    (writer, entered_rx, release_tx)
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
