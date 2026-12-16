//! Server side of the application.
//!
//! `WorkspaceServer` owns all state and answers `ApiRequest`s through the
//! `WorkspaceApi` seam. `serve_once` / `serve_forever` expose the very same
//! contract over loopback HTTP/1.1 for the optional `--serve` mode.
//!
//! This root file is the module facade and the state owner. Route adapters
//! live in `server::routes`; one-resource use cases live in
//! `server::handlers`; shared response shaping lives in `server::response`.

use crate::auth::{self, AuthStore, NoAuthStore};
use crate::collab::{ChangeOp, CollabState, Role};
use crate::lock::LockExt;
use crate::model::Workspace;
use crate::store::{
    CollabStore, JsonCollabStore, JsonStore, NoCollabStore, NoStore, WorkspaceStore,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, SyncSender};
use std::thread;
use std::time::Duration;

mod authentication;
mod authorization;
mod browser_push;
pub use authorization::ReadView;

/// Immutable workspace + collaboration pair used by read-only HTTP paths
/// (spec-150). The version pair lets the adapter reuse the snapshot until the
/// next mutation.
#[derive(Clone)]
pub struct WorkspaceSnapshot {
    pub workspace: Arc<Workspace>,
    pub collab: Arc<CollabState>,
    pub version: u64,
    pub collab_version: u64,
}

impl WorkspaceSnapshot {
    /// A borrowed read view over this snapshot.
    pub fn view(&self) -> ReadView<'_> {
        ReadView::new(&self.workspace, &self.collab)
    }
}

/// Prepared context for a v2 GET served from an immutable snapshot
/// (spec-150). The version, authentication, rate-limit, capability and route
/// authorization checks already ran under the server lock.
pub struct V2ReadContext {
    pub request_id: String,
    pub connection: Connection,
    pub path: String,
    pub query: String,
    pub snapshot: WorkspaceSnapshot,
}
mod contract;
pub mod crdt;
mod email_notifications;
mod error;
mod events;
mod handlers;
mod http;
pub mod limits;
mod pagination;
mod people;
mod rate_limit;
pub mod realtime;
mod response;
mod routes;
mod services;
mod url;
mod usecases;
pub mod web;
pub mod webhook_sender;
mod weekly_digest;

pub use authentication::AuthError;
pub use contract::{
    API_VERSION, AUTH_HEADER, ApiError, CODE_CONFLICT, CODE_INTERNAL, CODE_INVALID_CURSOR,
    CODE_INVALID_JSON, CODE_MISSING_VERSION, CODE_NOT_FOUND, CODE_RATE_LIMITED,
    CODE_RESTRICTED_RESOURCE, CODE_SERVICE_OVERLOAD, CODE_SERVICE_UNAVAILABLE, CODE_UNAUTHORIZED,
    CODE_UNSUPPORTED_VERSION, CODE_VALIDATION_ERROR, Capability, Connection, ConnectionKind,
    ListResponse, OWNER_TOKEN, RequestLogEntry, SUPPORTED_VERSIONS, VERSION_HEADER, new_request_id,
    parse_bearer, version_supported,
};
pub use crdt::CrdtStore;
pub use email_notifications::NotificationEmail;
pub use http::{format_http_response, parse_http_request, serve_forever, serve_on, serve_once};
pub use limits::{
    FREE_MULTI_MEMBER_BLOCK_LIMIT, LimitViolation, MAX_ARRAY_ITEMS, MAX_BLOCK_ELEMENTS,
    MAX_EMAIL_CHARS, MAX_EQUATION_CHARS, MAX_PHONE_CHARS, MAX_REQUEST_BYTES, MAX_RICH_TEXT_CHARS,
    MAX_URL_CHARS, Plan, RequestBudget, validate_request,
};
pub use pagination::{PageRequest, PageWindow, PaginationError, page_window, paginate};
pub use rate_limit::{
    MessageBudget, REASON_CONNECTION, REASON_WORKSPACE, RateDecision, RateLimitPolicy, RateLimiter,
    SqliteRateLimiter,
};
pub use routes::capabilities::{
    BlockLimit, MatchKind, RoutePolicy, route_capability, route_policy,
};
pub use url::url_encode;
pub use web::serve_axum;
pub use webhook_sender::{UreqWebhookSender, WebhookSender};
pub use weekly_digest::DigestDelivery;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Method {
    Get,
    Post,
    Put,
    Patch,
    Delete,
}

impl Method {
    pub fn parse(value: &str) -> Option<Self> {
        match value.to_ascii_uppercase().as_str() {
            "GET" => Some(Method::Get),
            "POST" => Some(Method::Post),
            "PUT" => Some(Method::Put),
            "PATCH" => Some(Method::Patch),
            "DELETE" => Some(Method::Delete),
            _ => None,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Method::Get => "GET",
            Method::Post => "POST",
            Method::Put => "PUT",
            Method::Patch => "PATCH",
            Method::Delete => "DELETE",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApiRequest {
    pub method: Method,
    pub path: String,
    pub body: Option<String>,
    /// Raw request bytes for binary uploads; `body` is the lossy UTF-8 view used
    /// by JSON handlers (spec-155).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body_bytes: Option<Vec<u8>>,
    #[serde(default)]
    pub headers: BTreeMap<String, String>,
    /// Best-effort client address for login rate limiting. The Axum adapter
    /// fills it from the reverse proxy headers; in-process requests leave it
    /// empty.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client_ip: Option<String>,
}

impl ApiRequest {
    pub fn new(method: Method, path: impl Into<String>, body: Option<String>) -> Self {
        Self {
            method,
            path: path.into(),
            body,
            body_bytes: None,
            headers: BTreeMap::new(),
            client_ip: None,
        }
    }

    /// Add one header, preserving the caller's spelling but looking it up
    /// case-insensitively.
    pub fn with_header(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.headers.insert(name.into(), value.into());
        self
    }

    /// Attach the client address used by login rate limiting.
    pub fn with_client_ip(mut self, ip: impl Into<String>) -> Self {
        self.client_ip = Some(ip.into());
        self
    }

    /// Case-insensitive header lookup.
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApiResponse {
    pub status: u16,
    pub body: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub request_id: Option<String>,
}

/// REST CRDT sync request (remote clients).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CrdtSyncInput {
    pub page_id: String,
    #[serde(default)]
    pub state_vector: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CrdtSyncOutput {
    pub update: String,
    pub state_vector: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CrdtUpdateInput {
    pub page_id: String,
    pub update: String,
    #[serde(default)]
    pub actor: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CrdtUpdateOutput {
    pub update: String,
}

/// The JSON envelope used for every response.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Envelope<T> {
    pub data: Option<T>,
    pub error: Option<String>,
}

impl<T> Envelope<T> {
    pub fn ok(data: T) -> Self {
        Self {
            data: Some(data),
            error: None,
        }
    }

    pub fn err(message: impl Into<String>) -> Self {
        Self {
            data: None,
            error: Some(message.into()),
        }
    }
}

/// Request/response transport seam.
pub trait RequestTransport {
    fn handle(&mut self, request: &ApiRequest) -> ApiResponse;
}

/// Collaboration transport seam (CRDT, realtime, awareness).
///
/// These methods are required: a transport that cannot provide them should
/// implement only `RequestTransport` instead of returning a runtime error.
pub trait CollabTransport {
    fn crdt_sync(
        &mut self,
        page_id: &str,
        state_vector: Option<&[u8]>,
    ) -> Result<(Vec<u8>, Vec<u8>), String>;

    fn apply_crdt_update(
        &mut self,
        page_id: &str,
        update: &[u8],
        actor: &str,
    ) -> Result<Vec<u8>, String>;

    fn subscribe_realtime(
        &self,
    ) -> Option<tokio::sync::broadcast::Receiver<realtime::ServerMessage>>;

    fn publish_awareness(&mut self, awareness: realtime::Awareness) -> Result<(), String>;
}

/// Composite seam for transports that support both requests and collaboration.
pub trait WorkspaceApi: RequestTransport + CollabTransport {}

impl<T: RequestTransport + CollabTransport> WorkspaceApi for T {}

/// Owns all workspace state. Persistence is injected through the
/// `WorkspaceStore` and `CollabStore` ports, so the core never depends on a
/// concrete backend. Collaboration state (accounts, permissions, sync log,
/// versions) is kept beside the workspace and exposed through the decided API.
pub struct WorkspaceServer {
    pub workspace: Workspace,
    pub collab: CollabState,
    persistence: Persistence,
    runtime: Runtime,
    webhooks: WebhookRuntime,
    notification_emails: Option<std::sync::mpsc::SyncSender<NotificationEmail>>,
    email_tests: BTreeMap<String, std::sync::Arc<email_notifications::EmailTest>>,
    browser_push: Option<browser_push::BrowserPush>,
    realtime: realtime::RealtimeHub,
    crdt: crdt::CrdtStore,
    /// Published immutable read snapshot; updated by writes (spec-151).
    snapshot_cell: Arc<std::sync::RwLock<Option<WorkspaceSnapshot>>>,
    last_snapshot_publish: std::sync::Mutex<std::time::Instant>,
    publish_reads: std::sync::atomic::AtomicBool,
}

/// The three injected persistence ports.
struct Persistence {
    workspace_store: Arc<dyn WorkspaceStore>,
    collab_store: Arc<dyn CollabStore>,
    auth_store: Box<dyn AuthStore>,
    snapshot_store: Option<Arc<dyn crate::store::SnapshotStore>>,
    async_writer: Option<AsyncPersist>,
}

/// Shared store handles moved into the background persistence worker.
#[derive(Clone)]
struct PersistStores {
    workspace: Arc<dyn WorkspaceStore>,
    collab: Arc<dyn CollabStore>,
    snapshot: Option<Arc<dyn crate::store::SnapshotStore>>,
}

/// Workspace version confirmed by a successful background write.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DurableRevision {
    pub workspace_version: u64,
}

type FlushResult = std::io::Result<Option<DurableRevision>>;

enum PersistJob {
    Write(Box<PersistWrite>, Option<SyncSender<std::io::Result<()>>>),
    Flush(SyncSender<FlushResult>),
}

struct PersistWrite {
    workspace: Workspace,
    collab: CollabState,
    page_id: Option<String>,
    block_id: Option<String>,
}

struct AsyncPersist {
    tx: Option<SyncSender<PersistJob>>,
    failures: Arc<AtomicU64>,
    handle: Option<thread::JoinHandle<()>>,
}

impl AsyncPersist {
    fn send(&self, job: PersistJob) -> std::io::Result<()> {
        self.sender()?
            .send(job)
            .map_err(|_| persistence_worker_stopped())
    }

    fn sender(&self) -> std::io::Result<&SyncSender<PersistJob>> {
        self.tx.as_ref().ok_or_else(persistence_worker_stopped)
    }

    fn flush(&self, timeout: Duration) -> FlushResult {
        use mpsc::{RecvTimeoutError, TrySendError};
        let start = std::time::Instant::now();
        let (ack, wait) = mpsc::sync_channel(1);
        let mut job = PersistJob::Flush(ack);
        let sender = self.sender()?;
        loop {
            match sender.try_send(job) {
                Ok(()) => break,
                Err(TrySendError::Disconnected(_)) => return Err(persistence_worker_stopped()),
                Err(TrySendError::Full(pending)) => {
                    let remaining = timeout.saturating_sub(start.elapsed());
                    if remaining.is_zero() {
                        return Err(persistence_flush_timeout());
                    }
                    thread::sleep(remaining.min(Duration::from_millis(5)));
                    job = pending;
                }
            }
        }
        wait.recv_timeout(timeout.saturating_sub(start.elapsed()))
            .map_err(|error| match error {
                RecvTimeoutError::Timeout => persistence_flush_timeout(),
                RecvTimeoutError::Disconnected => persistence_worker_stopped(),
            })?
    }
}

fn persistence_worker_stopped() -> std::io::Error {
    std::io::Error::new(std::io::ErrorKind::BrokenPipe, "persistence worker stopped")
}

fn persistence_flush_timeout() -> std::io::Error {
    std::io::Error::new(std::io::ErrorKind::TimedOut, "persistence flush timed out")
}

impl Drop for AsyncPersist {
    fn drop(&mut self) {
        // Closing the channel lets the worker drain queued jobs; joining keeps
        // the durable file complete when the window or server shuts down.
        self.tx.take();
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

/// Per-process connections, request metrics and operational limits.
struct Runtime {
    connections: Vec<Connection>,
    request_log: Vec<RequestLogEntry>,
    request_log_cap: usize,
    plan: Plan,
    block_count_override: Option<u64>,
    block_count_baseline: u64,
    overloaded: bool,
    simulate_write_timeout: bool,
    rate_limiter: Box<dyn RateLimitPolicy>,
    login_limiter: RateLimiter,
    shared_rate_store: Option<Arc<dyn crate::store::RateLimitStore>>,
    uploads_dir: std::path::PathBuf,
    upload_max_file_bytes: u64,
    upload_quota_bytes: u64,
    actor: Option<String>,
    session_cache: std::sync::Mutex<SessionCache>,
    realtime_tickets: std::sync::Mutex<TicketStore>,
}

/// Bounded, short-lived cache of resolved bearer sessions (spec-145).
///
/// The auth store remains the source of truth; the cache only avoids a store
/// round trip per request. Entries expire after [`SESSION_CACHE_TTL`] and are
/// removed on logout, so a revoked session stops working within that window.
struct SessionCache {
    entries: std::collections::HashMap<String, (Connection, std::time::Instant)>,
    order: std::collections::VecDeque<String>,
    cap: usize,
}

const SESSION_CACHE_TTL: Duration = Duration::from_secs(30);
const SESSION_CACHE_CAP: usize = 1024;

/// Single-use WebSocket connection tickets (spec-148).
///
/// A browser cannot set an `Authorization` header on a WebSocket handshake, so
/// the client exchanges its session for a short-lived ticket instead of putting
/// the session token in the URL.
struct TicketStore {
    entries: std::collections::HashMap<String, (Connection, std::time::Instant)>,
    order: std::collections::VecDeque<String>,
    cap: usize,
}

const TICKET_TTL: Duration = Duration::from_secs(30);
const TICKET_CAP: usize = 512;
/// Ticket lifetime reported to the client.
pub const REALTIME_TICKET_TTL_SECS: u64 = 30;

impl TicketStore {
    fn new() -> Self {
        Self {
            entries: std::collections::HashMap::new(),
            order: std::collections::VecDeque::new(),
            cap: TICKET_CAP,
        }
    }

    fn issue(&mut self, connection: Connection, now: std::time::Instant) -> String {
        if self.entries.len() >= self.cap
            && let Some(oldest) = self.order.pop_front()
        {
            self.entries.remove(&oldest);
        }
        let ticket = format!("rt_{}", uuid::Uuid::new_v4());
        self.order.push_back(ticket.clone());
        self.entries
            .insert(ticket.clone(), (connection, now + TICKET_TTL));
        ticket
    }

    fn redeem(
        &mut self,
        ticket: &str,
        workspace_id: &str,
        now: std::time::Instant,
    ) -> Option<Connection> {
        let (connection, expires_at) = self.entries.remove(ticket)?;
        self.order.retain(|key| key != ticket);
        (expires_at > now && connection.workspace_id == workspace_id).then_some(connection)
    }

    fn clear(&mut self) {
        self.entries.clear();
        self.order.clear();
    }
}

impl SessionCache {
    fn new() -> Self {
        Self {
            entries: std::collections::HashMap::new(),
            order: std::collections::VecDeque::new(),
            cap: SESSION_CACHE_CAP,
        }
    }

    fn get(&mut self, token_hash: &str, now: std::time::Instant) -> Option<Connection> {
        let (connection, expires_at) = self.entries.get(token_hash)?;
        if *expires_at <= now {
            self.remove(token_hash);
            return None;
        }
        Some(connection.clone())
    }

    fn insert(&mut self, token_hash: String, connection: Connection, now: std::time::Instant) {
        if self.entries.len() >= self.cap
            && let Some(oldest) = self.order.pop_front()
        {
            self.entries.remove(&oldest);
        }
        self.order.push_back(token_hash.clone());
        self.entries
            .insert(token_hash, (connection, now + SESSION_CACHE_TTL));
    }

    fn remove(&mut self, token_hash: &str) {
        self.entries.remove(token_hash);
        self.order.retain(|key| key != token_hash);
    }

    fn clear(&mut self) {
        self.entries.clear();
        self.order.clear();
    }
}

/// Keep the in-memory request log bounded (spec-073).
pub const DEFAULT_REQUEST_LOG_CAP: usize = 1000;
/// Login attempts allowed per client and per account in one window.
pub const DEFAULT_LOGIN_PER_CLIENT: u32 = 5;
pub const DEFAULT_LOGIN_PER_WORKSPACE: u32 = 100;
/// Default per-file limit; the HTTP body limit is 2 MiB.
pub const DEFAULT_UPLOAD_MAX_BYTES: u64 = 2 * 1024 * 1024;
/// Default total upload storage per workspace (best effort, see `prune_uploads`).
pub const DEFAULT_UPLOAD_QUOTA_BYTES: u64 = 1024 * 1024 * 1024;
/// Maximum simultaneous pending uploads before the server refuses new ones.
pub const MAX_PENDING_UPLOADS: usize = 64;
/// Webhook delivery state, separate from the collaboration records.
struct WebhookRuntime {
    allow_insecure: bool,
    sender: Arc<dyn WebhookSender>,
    /// False when the last outbox persistence failed; the worker then refuses
    /// to send records that a restart would not replay (spec-139).
    outbox_durable: bool,
}

impl WorkspaceServer {
    /// An in-memory server with no persistence (the null-object adapters).
    pub fn new(workspace: Workspace) -> Self {
        Self::with_stores(workspace, CollabState::new(), NoStore, NoCollabStore)
    }

    /// A server that persists workspace mutations to a JSON file.
    ///
    /// Collaboration state stays in memory; use [`Self::with_paths`] when both
    /// documents should be durable.
    pub fn with_path(workspace: Workspace, path: PathBuf) -> Self {
        Self::with_stores(
            workspace,
            CollabState::new(),
            JsonStore::new(path),
            NoCollabStore,
        )
    }

    /// A server that persists both the workspace and collaboration state.
    pub fn with_paths(
        workspace: Workspace,
        workspace_path: PathBuf,
        collab_path: PathBuf,
    ) -> io::Result<Self> {
        let collab = crate::store::load_collab_or_seed(&collab_path)?;
        Ok(Self::with_stores(
            workspace,
            collab,
            JsonStore::new(workspace_path),
            JsonCollabStore::new(collab_path),
        ))
    }

    /// Inject a workspace persistence adapter (DIP/OCP).
    pub fn with_store<S: WorkspaceStore + 'static>(workspace: Workspace, store: S) -> Self {
        Self::with_stores(workspace, CollabState::new(), store, NoCollabStore)
    }

    /// Inject both persistence adapters without changing server logic.
    pub fn with_stores<S, C>(
        workspace: Workspace,
        collab: CollabState,
        store: S,
        collab_store: C,
    ) -> Self
    where
        S: WorkspaceStore + 'static,
        C: CollabStore + 'static,
    {
        Self::with_stores_and_auth(workspace, collab, store, collab_store, NoAuthStore)
    }

    /// Inject workspace, collaboration and auth adapters.
    pub fn with_stores_and_auth<S, C, A>(
        workspace: Workspace,
        collab: CollabState,
        store: S,
        collab_store: C,
        auth_store: A,
    ) -> Self
    where
        S: WorkspaceStore + 'static,
        C: CollabStore + 'static,
        A: AuthStore + 'static,
    {
        let owner = collab.owner_id();
        let workspace_id = workspace.settings.id.clone();
        let requires_auth = auth_store.requires_auth();
        let connections = if requires_auth {
            Vec::new()
        } else {
            vec![Connection::owner(owner, workspace_id)]
        };
        Self {
            workspace,
            collab,
            persistence: Persistence {
                workspace_store: Arc::new(store),
                collab_store: Arc::new(collab_store),
                auth_store: Box::new(auth_store),
                snapshot_store: None,
                async_writer: None,
            },
            runtime: Runtime {
                connections,
                request_log: Vec::new(),
                request_log_cap: DEFAULT_REQUEST_LOG_CAP,
                plan: Plan::Free,
                block_count_override: None,
                block_count_baseline: 0,
                overloaded: false,
                simulate_write_timeout: false,
                rate_limiter: Box::new(RateLimiter::for_plan(Plan::Free, Duration::from_secs(60))),
                login_limiter: RateLimiter::new(
                    DEFAULT_LOGIN_PER_CLIENT,
                    DEFAULT_LOGIN_PER_WORKSPACE,
                    Duration::from_secs(60),
                ),
                shared_rate_store: None,
                uploads_dir: crate::store::data_path()
                    .parent()
                    .map(|dir| dir.join("uploads"))
                    .unwrap_or_else(|| std::env::temp_dir().join("ion-of-notes-uploads")),
                upload_max_file_bytes: DEFAULT_UPLOAD_MAX_BYTES,
                upload_quota_bytes: DEFAULT_UPLOAD_QUOTA_BYTES,
                actor: None,
                session_cache: std::sync::Mutex::new(SessionCache::new()),
                realtime_tickets: std::sync::Mutex::new(TicketStore::new()),
            },
            webhooks: WebhookRuntime {
                allow_insecure: false,
                sender: Arc::new(UreqWebhookSender::new()),
                outbox_durable: true,
            },
            notification_emails: None,
            email_tests: BTreeMap::new(),
            browser_push: None,
            realtime: realtime::RealtimeHub::new(256),
            crdt: crdt::CrdtStore::new(),
            snapshot_cell: Arc::new(std::sync::RwLock::new(None)),
            last_snapshot_publish: std::sync::Mutex::new(
                std::time::Instant::now() - Duration::from_secs(1),
            ),
            publish_reads: std::sync::atomic::AtomicBool::new(false),
        }
    }

    /// The shared snapshot cell used by the HTTP read fast path.
    pub fn snapshot_cell(&self) -> Arc<std::sync::RwLock<Option<WorkspaceSnapshot>>> {
        Arc::clone(&self.snapshot_cell)
    }

    /// Start publishing read snapshots on write. The HTTP adapter calls this;
    /// in-process-only servers do not pay the clone (spec-151).
    pub fn enable_read_snapshots(&self) {
        self.publish_reads
            .store(true, std::sync::atomic::Ordering::Relaxed);
        self.publish_snapshot();
    }

    /// Publish the current state for lock-free readers. Called by writes; the
    /// clone happens on the write path, not in a reader (spec-151).
    pub fn publish_snapshot(&self) {
        if !self
            .publish_reads
            .load(std::sync::atomic::Ordering::Relaxed)
        {
            return;
        }
        let snapshot = WorkspaceSnapshot {
            workspace: Arc::new(self.workspace.clone()),
            collab: Arc::new(self.collab.clone()),
            version: self.workspace.version,
            collab_version: self.collab.version,
        };
        if let Ok(mut cell) = self.snapshot_cell.write() {
            *cell = Some(snapshot);
        }
    }

    /// Best-effort publish for high-frequency CRDT updates.
    fn publish_snapshot_throttled(&self) {
        let now = std::time::Instant::now();
        let Ok(mut last) = self.last_snapshot_publish.lock() else {
            return;
        };
        if now.duration_since(*last) < Duration::from_millis(250) {
            return;
        }
        *last = now;
        drop(last);
        self.publish_snapshot();
    }

    pub fn snapshot(&self) -> &Workspace {
        &self.workspace
    }

    /// Whether this server requires a persisted session token.
    pub fn requires_auth(&self) -> bool {
        self.persistence.auth_store.requires_auth()
    }

    /// Register an additional connection (used by tests and, later, by the
    /// self-hosted session layer).
    pub fn register_connection(&mut self, connection: Connection) {
        self.runtime.connections.push(connection);
    }

    /// Clone the real-time hub (the server keeps ownership).
    pub fn realtime(&self) -> realtime::RealtimeHub {
        self.realtime.clone()
    }

    pub fn connection_for_token(&self, token: &str) -> Option<Connection> {
        self.resolve_connection(token).ok().flatten()
    }

    /// Resolve a bearer token, reporting storage failures separately from an
    /// invalid token so the HTTP layer can answer 503 instead of 401
    /// (spec-142).
    pub fn resolve_connection(&self, token: &str) -> io::Result<Option<Connection>> {
        if let Some(connection) = self.runtime.connections.iter().find(|c| c.token == token) {
            return Ok(Some(connection.clone()));
        }
        let token_hash = auth::hash_token(token);
        if let Some(connection) = self
            .runtime
            .session_cache
            .lock_or_log()
            .get(&token_hash, std::time::Instant::now())
        {
            return Ok(Some(connection));
        }
        let Some(session) = self.persistence.auth_store.find_session(&token_hash)? else {
            return Ok(None);
        };
        if auth::session_is_expired(&session) {
            let _ = self.persistence.auth_store.delete_session(&token_hash);
            return Ok(None);
        }
        let member = self
            .collab
            .members
            .iter()
            .find(|member| member.id == session.member_id);
        let connection = member.map(|member| {
            Connection::new(
                format!("session-{}", member.id),
                token,
                member.id.clone(),
                self.workspace.settings.id.clone(),
                capabilities_for_role(member.role),
            )
        });
        if let Some(connection) = &connection {
            self.runtime.session_cache.lock_or_log().insert(
                token_hash,
                connection.clone(),
                std::time::Instant::now(),
            );
        }
        Ok(connection)
    }

    /// Drop a cached session (logout or explicit revocation).
    pub fn invalidate_session(&self, token: &str) {
        let token_hash = auth::hash_token(token);
        self.runtime.session_cache.lock_or_log().remove(&token_hash);
    }

    /// Remove every session for one member and clear the in-memory auth caches
    /// (password change/reset, spec-152).
    pub fn revoke_member_sessions(&mut self, member_id: &str) -> std::io::Result<()> {
        self.persistence
            .auth_store
            .delete_member_sessions(member_id)?;
        self.clear_session_caches();
        Ok(())
    }

    fn clear_session_caches(&self) {
        self.runtime.session_cache.lock_or_log().clear();
        self.runtime.realtime_tickets.lock_or_log().clear();
    }

    /// Issue a single-use WebSocket ticket for this connection.
    pub fn issue_realtime_ticket(&self, connection: &Connection) -> String {
        self.runtime
            .realtime_tickets
            .lock_or_log()
            .issue(connection.clone(), std::time::Instant::now())
    }

    /// Redeem a WebSocket ticket for one workspace. A ticket works once,
    /// expires after 30 s and is bound to the workspace that issued it.
    pub fn redeem_realtime_ticket(&self, ticket: &str, workspace_id: &str) -> Option<Connection> {
        self.runtime.realtime_tickets.lock_or_log().redeem(
            ticket,
            workspace_id,
            std::time::Instant::now(),
        )
    }

    /// The workspace role of a connection, if its member still exists.
    pub fn role_for(&self, connection: &Connection) -> Option<Role> {
        self.collab
            .members
            .iter()
            .find(|member| member.id == connection.member_id)
            .map(|member| member.role)
    }

    /// In-memory request log for `/api/v2`; the same IDs are written to the
    /// HTTP response and (in a production adapter) to structured logs.
    pub fn request_log(&self) -> &[RequestLogEntry] {
        &self.runtime.request_log
    }

    /// Append one v2 request-log entry (used by the snapshot read fast path,
    /// which records after the response body is built).
    pub fn record_request(&mut self, request: &ApiRequest, status: u16, request_id: &str) {
        self.runtime.request_log.push(RequestLogEntry {
            request_id: request_id.to_string(),
            method: request.method.as_str().to_string(),
            path: request.path.clone(),
            status,
        });
        if self.runtime.request_log.len() > self.runtime.request_log_cap {
            let excess = self.runtime.request_log.len() - self.runtime.request_log_cap;
            self.runtime.request_log.drain(0..excess);
        }
    }

    /// Number of registered runtime connections (the demo owner only in local
    /// mode; sessions are resolved from the auth store and are not retained).
    pub fn connection_count(&self) -> usize {
        self.runtime.connections.len()
    }

    /// Bound the in-memory request log (tests and deployment configuration).
    pub fn set_request_log_cap(&mut self, cap: usize) {
        self.runtime.request_log_cap = cap.max(1);
        if self.runtime.request_log.len() > self.runtime.request_log_cap {
            let excess = self.runtime.request_log.len() - self.runtime.request_log_cap;
            self.runtime.request_log.drain(0..excess);
        }
    }

    /// Replace the login-attempt budget (tests and deployment configuration).
    pub fn configure_login_rate_limits(
        &mut self,
        per_client: u32,
        per_workspace: u32,
        window: Duration,
    ) {
        self.runtime.login_limiter = RateLimiter::new(per_client, per_workspace, window);
    }

    /// Allow loopback HTTP webhook URLs for local development and tests.
    pub fn allow_insecure_webhooks(&mut self, allow: bool) {
        self.webhooks.allow_insecure = allow;
        self.webhooks.sender.allow_private_targets(allow);
    }

    /// The workspace plan used for operational limits (not billing).
    pub fn plan(&self) -> Plan {
        self.runtime.plan
    }

    /// Change the plan and refresh the default rate budgets.
    pub fn set_plan(&mut self, plan: Plan) {
        let window = self.runtime.rate_limiter.window();
        self.runtime.plan = plan;
        self.runtime.rate_limiter = match &self.runtime.shared_rate_store {
            Some(store) => Box::new(SqliteRateLimiter::for_plan(store.clone(), plan, window)),
            None => Box::new(RateLimiter::for_plan(plan, window)),
        };
    }

    /// Override the derived block count (tests and operational tooling). Later
    /// writes still advance the count from this baseline.
    pub fn set_block_count(&mut self, blocks: u64) {
        self.runtime.block_count_baseline = self.workspace.block_count();
        self.runtime.block_count_override = Some(blocks);
    }

    /// The current workspace block count (pages count as one block each).
    pub fn block_count(&self) -> u64 {
        let actual = self.workspace.block_count();
        self.runtime
            .block_count_override
            .map(|base| {
                base.saturating_add(actual.saturating_sub(self.runtime.block_count_baseline))
            })
            .unwrap_or(actual)
    }

    /// The policy inputs for this request.
    pub fn request_budget(&self) -> RequestBudget {
        RequestBudget {
            plan: self.runtime.plan,
            members: self.collab.members.len(),
            blocks: self.block_count(),
        }
    }

    /// Replace the rate budgets (tests and deployment configuration).
    pub fn configure_rate_limits(
        &mut self,
        per_connection: u32,
        per_workspace: u32,
        window: Duration,
    ) {
        self.runtime.shared_rate_store = None;
        self.runtime.rate_limiter =
            Box::new(RateLimiter::new(per_connection, per_workspace, window));
    }

    /// Override the directory that stores uploaded file content (spec-138).
    pub fn use_uploads_dir(&mut self, dir: std::path::PathBuf) {
        self.runtime.uploads_dir = dir;
    }

    /// Directory that stores uploaded file content.
    pub fn uploads_dir(&self) -> &std::path::Path {
        &self.runtime.uploads_dir
    }

    /// Persist one upload body atomically and return its size.
    pub fn store_upload_content(&self, upload_id: &str, content: &[u8]) -> std::io::Result<u64> {
        let size = content.len() as u64;
        if size > self.runtime.upload_max_file_bytes {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                format!(
                    "file exceeds the {} byte upload limit",
                    self.runtime.upload_max_file_bytes
                ),
            ));
        }
        if self.upload_usage().saturating_add(size) > self.runtime.upload_quota_bytes {
            return Err(std::io::Error::new(
                std::io::ErrorKind::StorageFull,
                "workspace upload quota exhausted",
            ));
        }
        let dir = &self.runtime.uploads_dir;
        std::fs::create_dir_all(dir)?;
        let target = dir.join(upload_id);
        let temporary = dir.join(format!("{upload_id}.tmp"));
        std::fs::write(&temporary, content)?;
        if std::fs::rename(&temporary, &target).is_err() {
            let _ = std::fs::remove_file(&target);
            std::fs::rename(&temporary, &target)?;
        }
        Ok(content.len() as u64)
    }

    /// Size of the stored body for one upload, if it was written.
    pub fn upload_content_len(&self, upload_id: &str) -> Option<u64> {
        std::fs::metadata(self.runtime.uploads_dir.join(upload_id))
            .ok()
            .filter(|metadata| metadata.is_file())
            .map(|metadata| metadata.len())
    }

    /// Override the per-file and total upload limits (tests and operators).
    pub fn configure_upload_limits(&mut self, max_file_bytes: u64, quota_bytes: u64) {
        self.runtime.upload_max_file_bytes = max_file_bytes;
        self.runtime.upload_quota_bytes = quota_bytes;
    }

    /// Per-file upload limit.
    pub fn upload_max_file_bytes(&self) -> u64 {
        self.runtime.upload_max_file_bytes
    }

    /// Total bytes currently stored for this workspace.
    pub fn upload_usage(&self) -> u64 {
        self.workspace
            .file_uploads
            .iter()
            .filter_map(|upload| self.upload_content_len(&upload.id))
            .sum()
    }

    /// Remaining upload budget.
    pub fn upload_quota_remaining(&self) -> u64 {
        self.runtime
            .upload_quota_bytes
            .saturating_sub(self.upload_usage())
    }

    /// Number of pending uploads.
    pub fn pending_upload_count(&self) -> usize {
        self.workspace
            .file_uploads
            .iter()
            .filter(|upload| upload.status == crate::model::UploadStatus::Pending)
            .count()
    }

    /// Remove expired pending uploads and files that no upload record references.
    /// Returns true when the workspace record changed.
    pub fn prune_uploads(&mut self) -> bool {
        let now = chrono::Utc::now();
        let directory = self.runtime.uploads_dir.clone();
        let before = self.workspace.file_uploads.len();
        self.workspace.file_uploads.retain(|upload| {
            let expired = upload.status == crate::model::UploadStatus::Pending
                && upload
                    .expiry_time
                    .as_deref()
                    .and_then(|value| chrono::DateTime::parse_from_rfc3339(value).ok())
                    .is_some_and(|expiry| expiry < now);
            if expired {
                let _ = std::fs::remove_file(directory.join(&upload.id));
            }
            !expired
        });
        let ids: std::collections::HashSet<&str> = self
            .workspace
            .file_uploads
            .iter()
            .map(|upload| upload.id.as_str())
            .collect();
        if let Ok(entries) = std::fs::read_dir(&directory) {
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().into_owned();
                if name.ends_with(".tmp") || !ids.contains(name.as_str()) {
                    let _ = std::fs::remove_file(entry.path());
                }
            }
        }
        self.workspace.file_uploads.len() != before
    }

    /// Record the authenticated member that performs the current request.
    pub fn set_actor(&mut self, member_id: &str) {
        self.runtime.actor = Some(member_id.to_string());
    }

    /// The effective actor for writes: the request member or the workspace owner.
    pub fn current_actor(&self) -> String {
        self.runtime
            .actor
            .clone()
            .unwrap_or_else(|| self.collab.owner_id())
    }

    /// Use a shared rate-limit store with the current plan defaults.
    pub fn use_shared_rate_limits<S>(&mut self, store: Arc<S>)
    where
        S: crate::store::RateLimitStore + 'static,
    {
        let window = self.runtime.rate_limiter.window();
        let store: Arc<dyn crate::store::RateLimitStore> = store;
        self.runtime.shared_rate_store = Some(store.clone());
        self.runtime.rate_limiter = Box::new(SqliteRateLimiter::for_plan(
            store,
            self.runtime.plan,
            window,
        ));
    }

    /// Use a shared rate-limit store with explicit budgets (tests/deployment).
    pub fn configure_shared_rate_limits<S>(
        &mut self,
        store: Arc<S>,
        per_connection: u32,
        per_workspace: u32,
        window: Duration,
    ) where
        S: crate::store::RateLimitStore + 'static,
    {
        let store: Arc<dyn crate::store::RateLimitStore> = store;
        self.runtime.shared_rate_store = Some(store.clone());
        self.runtime.rate_limiter = Box::new(SqliteRateLimiter::new(
            store,
            per_connection,
            per_workspace,
            window,
        ));
    }

    /// Inject a custom webhook sender (tests, alternate TLS adapters).
    pub fn set_webhook_sender(&mut self, sender: impl WebhookSender + 'static) {
        self.webhooks.sender = Arc::new(sender);
    }

    /// Clone the sender handle so a worker can deliver outside the server lock.
    pub(crate) fn webhook_sender(&self) -> Arc<dyn WebhookSender> {
        Arc::clone(&self.webhooks.sender)
    }

    /// Simulate a temporarily overloaded service (`529 service_overload`).
    pub fn set_overloaded(&mut self, overloaded: bool) {
        self.runtime.overloaded = overloaded;
    }

    /// Fault injection: make the next successful write report a timeout after
    /// the change was saved (`503 service_unavailable` with retry guidance).
    pub fn simulate_write_timeout(&mut self, enabled: bool) {
        self.runtime.simulate_write_timeout = enabled;
    }
}

impl WorkspaceServer {
    /// Read-only access to accounts, permissions and the sync log.
    pub fn collab(&self) -> &CollabState {
        &self.collab
    }

    /// Persist both documents.
    pub fn persist(&self) -> std::io::Result<()> {
        if let Some(writer) = &self.persistence.async_writer {
            let (ack, wait) = mpsc::sync_channel(1);
            writer.send(PersistJob::Write(self.persist_write(None, None), Some(ack)))?;
            return wait.recv().map_err(|_| persistence_worker_stopped())?;
        }
        if let Some(store) = &self.persistence.snapshot_store {
            return store.persist_snapshots(&self.workspace, &self.collab);
        }
        self.persistence.workspace_store.persist(&self.workspace)?;
        self.persistence.collab_store.persist(&self.collab)
    }

    /// Move page/snapshot writes to one background worker. The desktop app
    /// enables this for its local in-process transport so the debounced commit
    /// never runs store I/O on the egui thread (spec-183).
    pub fn enable_async_persistence(&mut self) {
        if self.persistence.async_writer.is_some() {
            return;
        }
        let stores = PersistStores {
            workspace: Arc::clone(&self.persistence.workspace_store),
            collab: Arc::clone(&self.persistence.collab_store),
            snapshot: self.persistence.snapshot_store.clone(),
        };
        let (tx, rx) = mpsc::sync_channel::<PersistJob>(64);
        let failures = Arc::new(AtomicU64::new(0));
        let worker_failures = Arc::clone(&failures);
        let handle = thread::spawn(move || {
            let mut durable = None;
            let mut failure = None;
            while let Ok(job) = rx.recv() {
                match job {
                    PersistJob::Write(write, ack) => {
                        let result = run_persist_job(&stores, &write);
                        match &result {
                            Ok(()) => {
                                if write.page_id.is_none() {
                                    failure = None;
                                }
                                if failure.is_none() {
                                    durable = Some(DurableRevision {
                                        workspace_version: write.workspace.version,
                                    });
                                }
                            }
                            Err(error) => {
                                failure = Some((error.kind(), error.to_string()));
                                worker_failures.fetch_add(1, Ordering::Relaxed);
                                tracing::error!(%error, "background persistence failed");
                            }
                        }
                        if let Some(ack) = ack {
                            let _ = ack.send(result);
                        }
                    }
                    PersistJob::Flush(ack) => {
                        let result = match &failure {
                            Some((kind, message)) => {
                                Err(std::io::Error::new(*kind, message.clone()))
                            }
                            None => Ok(durable),
                        };
                        let _ = ack.send(result);
                    }
                }
            }
        });
        self.persistence.async_writer = Some(AsyncPersist {
            tx: Some(tx),
            failures,
            handle: Some(handle),
        });
    }

    /// Confirm writes ahead of this barrier. Returns no revision if the worker
    /// has not confirmed a write or background persistence is disabled.
    pub fn flush_persistence(&self) -> FlushResult {
        self.flush_persistence_with_timeout(Duration::from_secs(30))
    }

    /// Apply one deadline to both admission of the barrier and its acknowledgment.
    pub fn flush_persistence_with_timeout(&self, timeout: Duration) -> FlushResult {
        match &self.persistence.async_writer {
            Some(writer) => writer.flush(timeout),
            None => Ok(None),
        }
    }

    /// Number of background writes that failed since the worker started.
    pub fn async_persistence_failures(&self) -> u64 {
        self.persistence
            .async_writer
            .as_ref()
            .map(|writer| writer.failures.load(Ordering::Relaxed))
            .unwrap_or(0)
    }

    fn schedule_persist(&self, page_id: &str, block_id: Option<&str>) -> std::io::Result<()> {
        if let Some(writer) = &self.persistence.async_writer {
            return writer.send(PersistJob::Write(
                self.persist_write(Some(page_id.to_string()), block_id.map(str::to_string)),
                None,
            ));
        }
        match block_id {
            Some(block_id) => self.persist_block(page_id, block_id),
            None => self.persist_page(page_id),
        }
    }

    fn persist_write(
        &self,
        page_id: Option<String>,
        block_id: Option<String>,
    ) -> Box<PersistWrite> {
        Box::new(PersistWrite {
            workspace: self.workspace.clone(),
            collab: self.collab.clone(),
            page_id,
            block_id,
        })
    }

    /// Use an adapter that can commit workspace and collaboration state
    /// atomically (SQLite today). Without it the two ports are written in
    /// sequence.
    pub fn use_snapshot_store<S>(&mut self, store: S)
    where
        S: crate::store::SnapshotStore + 'static,
    {
        self.persistence.snapshot_store = Some(Arc::new(store));
    }

    /// Reload the durable snapshots after a failed write, when the adapters
    /// can read them back. This keeps the in-memory state from drifting ahead
    /// of the store.
    fn reload_after_failure(&mut self) {
        if let Ok(Some(workspace)) = self.persistence.workspace_store.load() {
            self.workspace = workspace;
        }
        if let Ok(Some(collab)) = self.persistence.collab_store.load() {
            self.collab = collab;
        }
        self.publish_snapshot();
    }

    /// Persist only the collaboration document.
    pub fn persist_collab(&self) -> std::io::Result<()> {
        self.persistence.collab_store.persist(&self.collab)
    }

    /// Persist one page plus metadata/collaboration (spec-114).
    fn persist_page(&self, page_id: &str) -> std::io::Result<()> {
        if let Some(store) = &self.persistence.snapshot_store {
            return store.persist_page(&self.workspace, &self.collab, page_id);
        }
        self.persistence.workspace_store.persist(&self.workspace)?;
        self.persistence.collab_store.persist(&self.collab)
    }

    /// Persist one block plus page metadata/collaboration (spec-133).
    fn persist_block(&self, page_id: &str, block_id: &str) -> std::io::Result<()> {
        if let Some(store) = &self.persistence.snapshot_store {
            return store.persist_block(&self.workspace, &self.collab, page_id, block_id);
        }
        self.persistence.workspace_store.persist(&self.workspace)?;
        self.persistence.collab_store.persist(&self.collab)
    }

    /// Single write path (DRY): bump the version, append one sync-log entry,
    /// and persist both documents. Every mutation goes through here and reports
    /// a storage failure to the caller instead of hiding it (spec-015).
    fn write(&mut self, op: ChangeOp, page_id: &str) -> std::io::Result<()> {
        self.commit_write(op, page_id, None)
    }

    /// Write path for a single block mutation (spec-133).
    fn write_block(&mut self, op: ChangeOp, page_id: &str, block_id: &str) -> std::io::Result<()> {
        self.commit_write(op, page_id, Some(block_id))
    }

    fn commit_write(
        &mut self,
        op: ChangeOp,
        page_id: &str,
        block_id: Option<&str>,
    ) -> std::io::Result<()> {
        self.workspace.bump_version();
        let actor = self.current_actor();
        let change = self.collab.record(op, page_id, &actor);
        let persisted = if page_id == "*" {
            self.persist()
        } else {
            self.schedule_persist(page_id, block_id)
        };
        if let Err(error) = persisted {
            self.reload_after_failure();
            return Err(error);
        }
        // A REST write is the structure source of truth; re-seed the CRDT text
        // from the new snapshot instead of keeping a divergent document.
        if page_id == "*" {
            self.crdt.reset_all();
        } else {
            self.crdt.reset_page(page_id);
        }
        self.realtime.publish_change(change);
        // Readers can now take this snapshot without cloning under the lock.
        self.publish_snapshot();
        Ok(())
    }

    /// Sync one page's CRDT text after an optional state vector.
    pub fn crdt_sync(
        &mut self,
        page_id: &str,
        state_vector: Option<&[u8]>,
    ) -> Result<(Vec<u8>, Vec<u8>), String> {
        self.crdt.ensure_page(&self.workspace, page_id)?;
        self.crdt.sync(&self.workspace, page_id, state_vector)
    }

    /// Apply a CRDT update, project the merged text and persist the snapshot.
    pub fn apply_crdt_update(
        &mut self,
        page_id: &str,
        update: &[u8],
        actor: &str,
    ) -> Result<Vec<u8>, String> {
        self.crdt.ensure_page(&self.workspace, page_id)?;
        let previous = self.workspace.page(page_id).cloned();
        let merged = self.crdt.apply_update(&self.workspace, page_id, update)?;
        self.crdt.project(&mut self.workspace, page_id)?;
        if let Some(previous) = &previous
            && let Some(current) = self.workspace.page(page_id).cloned()
        {
            crate::model::rebase_comments_between_pages(
                &mut self.workspace.comments,
                previous,
                &current,
            );
        }
        self.workspace.bump_version();
        self.collab.record(ChangeOp::Update, page_id, actor);
        if let Err(error) = self.schedule_persist(page_id, None) {
            self.reload_after_failure();
            self.crdt.reset_page(page_id);
            return Err(error.to_string());
        }
        self.publish_snapshot_throttled();
        Ok(merged)
    }
}

fn run_persist_job(stores: &PersistStores, job: &PersistWrite) -> std::io::Result<()> {
    if let Some(store) = &stores.snapshot {
        return match (&job.block_id, &job.page_id) {
            (Some(block_id), Some(page_id)) => {
                store.persist_block(&job.workspace, &job.collab, page_id, block_id)
            }
            (None, Some(page_id)) if page_id != "*" => {
                store.persist_page(&job.workspace, &job.collab, page_id)
            }
            _ => store.persist_snapshots(&job.workspace, &job.collab),
        };
    }
    stores.workspace.persist(&job.workspace)?;
    stores.collab.persist(&job.collab)
}

fn capabilities_for_role(role: Role) -> Vec<Capability> {
    match role {
        Role::Owner => Capability::all(),
        Role::Admin | Role::Member => vec![
            Capability::ReadContent,
            Capability::UpdateContent,
            Capability::InsertContent,
            Capability::ReadComments,
            Capability::InsertComments,
            Capability::UserInfoWithEmail,
        ],
        Role::Guest => vec![
            Capability::ReadContent,
            Capability::ReadComments,
            Capability::UserInfoWithoutEmail,
        ],
    }
}
