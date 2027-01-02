//! Server side of the application.
//!
//! `WorkspaceServer` owns all state and answers `ApiRequest`s through the
//! `WorkspaceApi` seam. `serve_forever` exposes the very same
//! contract over loopback HTTP/1.1 for the optional `--serve` mode.
//!
//! This root file is the module facade and the state owner. Route adapters
//! live in `server::routes`; one-resource use cases live in
//! `server::handlers`; shared response shaping lives in `server::response`.

use crate::auth::{self, AuthStore, NoAuthStore};
use crate::cluster::{consumption::EventConsumer, publication::PublicationQueue};
use crate::collab::{ChangeOp, CollabState, Role};
use crate::lock::LockExt;
use crate::model::Workspace;
use crate::store::{
    ClusterCrdtChanges, CollabStore, JsonCollabStore, JsonStore, NoCollabStore, NoStore,
    WorkspaceStore,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

mod authentication;
mod authorization;
mod cluster;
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
pub use ion_contract as contract;
pub mod crdt;
mod email_notifications;
mod error;
mod events;
mod handlers;
mod http;
pub mod limits;
mod mutation;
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
pub use crdt::CrdtStore;
pub use email_notifications::NotificationEmail;
pub use http::{serve_forever, serve_on};
pub use ion_contract::{
    API_VERSION, AUTH_HEADER, ApiError, ApiRequest, ApiResponse, CODE_CONFLICT, CODE_INTERNAL,
    CODE_INVALID_CURSOR, CODE_INVALID_JSON, CODE_MISSING_VERSION, CODE_NOT_FOUND,
    CODE_RATE_LIMITED, CODE_RESTRICTED_RESOURCE, CODE_SERVICE_OVERLOAD, CODE_SERVICE_UNAVAILABLE,
    CODE_UNAUTHORIZED, CODE_UNSUPPORTED_VERSION, CODE_VALIDATION_ERROR, Capability, Connection,
    ConnectionKind, Envelope, IDEMPOTENCY_HEADER, ListResponse, Method, OWNER_TOKEN,
    RequestLogEntry, RequestTransport, SUPPORTED_VERSIONS, VERSION_HEADER, new_idempotency_key,
    new_request_id, parse_bearer, version_supported,
};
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
    BlockLimit, MatchKind, RoutePolicy, route_capability, route_policies, route_policy,
};
pub use routes::openapi::openapi_document;
pub use url::url_encode;
pub use usecases::WorkspaceSnapshotSubmission;
pub use web::serve_axum;
pub use webhook_sender::{UreqWebhookSender, WebhookSender};
pub use weekly_digest::DigestDelivery;

/// REST CRDT sync request (remote clients).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CrdtSyncInput {
    pub page_id: String,
    #[serde(default)]
    pub state_vector: Option<String>,
    #[serde(default)]
    pub generation: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CrdtSyncOutput {
    pub update: String,
    pub state_vector: String,
    #[serde(default)]
    pub generation: u64,
    #[serde(default)]
    pub reset_required: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CrdtUpdateInput {
    pub page_id: String,
    pub update: String,
    #[serde(default)]
    pub actor: Option<String>,
    #[serde(default)]
    pub generation: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CrdtUpdateOutput {
    pub update: String,
    #[serde(default)]
    pub generation: u64,
    #[serde(default)]
    pub reset_required: bool,
    #[serde(default)]
    pub workspace_revision: u64,
    #[serde(default)]
    pub base_revision_digest: String,
    #[serde(default)]
    pub workspace_revision_digest: String,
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

    /// Sync with checkpoint generation metadata. Transports that do not
    /// support generations keep the legacy tuple behavior (spec 563).
    fn crdt_sync_detailed(
        &mut self,
        page_id: &str,
        state_vector: Option<&[u8]>,
        generation: Option<u64>,
    ) -> Result<crate::server::crdt::CrdtSyncOutcome, String> {
        let (update, state_vector) = self.crdt_sync(page_id, state_vector)?;
        Ok(crate::server::crdt::CrdtSyncOutcome {
            update,
            state_vector,
            generation: generation.unwrap_or(0),
            reset_required: false,
        })
    }

    fn apply_crdt_update(
        &mut self,
        page_id: &str,
        update: &[u8],
        actor: &str,
    ) -> Result<Vec<u8>, String>;

    /// Apply a CRDT update with checkpoint generation metadata. Transports
    /// that do not support generations keep the legacy behavior (spec 563).
    fn apply_crdt_update_detailed(
        &mut self,
        page_id: &str,
        update: &[u8],
        actor: &str,
        generation: Option<u64>,
    ) -> Result<crate::server::crdt::CrdtUpdateOutcome, String> {
        let update = self.apply_crdt_update(page_id, update, actor)?;
        Ok(crate::server::crdt::CrdtUpdateOutcome {
            update,
            generation: generation.unwrap_or(0),
            reset_required: false,
            workspace_revision: 0,
            base_revision_digest: String::new(),
            workspace_revision_digest: String::new(),
        })
    }

    fn subscribe_realtime(
        &self,
    ) -> Option<tokio::sync::broadcast::Receiver<realtime::ServerMessage>>;

    fn publish_awareness(&mut self, awareness: realtime::Awareness) -> Result<(), String>;
}

/// Authorized video media resolved under the workspace lock (spec-465).
///
/// The descriptor carries only immutable identity and the content backend;
/// callers release the server mutex before reading a bounded range or metadata.
pub(crate) struct AuthorizedVideoMedia {
    pub(crate) content_type: String,
    pub(crate) filename: String,
    source: VideoMediaSource,
}

enum VideoMediaSource {
    Shared {
        store: Arc<dyn crate::cluster::ContentStore>,
        workspace_id: String,
        id: String,
    },
    Local {
        path: std::path::PathBuf,
    },
}

impl AuthorizedVideoMedia {
    pub(crate) fn total_len(&self) -> std::io::Result<u64> {
        let total = match &self.source {
            VideoMediaSource::Shared {
                store,
                workspace_id,
                id,
            } => store.len(workspace_id, id)?.ok_or_else(|| {
                std::io::Error::new(std::io::ErrorKind::NotFound, "media not found")
            })?,
            VideoMediaSource::Local { path } => match std::fs::metadata(path) {
                Ok(metadata) if metadata.is_file() => metadata.len(),
                Ok(_) => {
                    return Err(std::io::Error::new(
                        std::io::ErrorKind::NotFound,
                        "media not found",
                    ));
                }
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                    return Err(std::io::Error::new(
                        std::io::ErrorKind::NotFound,
                        "media not found",
                    ));
                }
                Err(error) => return Err(error),
            },
        };
        if total > crate::media::MAX_VIDEO_BYTES as u64 {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "video exceeds its byte limit",
            ));
        }
        Ok(total)
    }

    pub(crate) fn read_range(&self, offset: u64, len: usize) -> std::io::Result<Vec<u8>> {
        match &self.source {
            VideoMediaSource::Shared {
                store,
                workspace_id,
                id,
            } => store
                .read_range(workspace_id, id, offset, len)?
                .ok_or_else(|| {
                    std::io::Error::new(std::io::ErrorKind::NotFound, "media not found")
                }),
            VideoMediaSource::Local { path } => {
                use std::io::{Read as _, Seek as _, SeekFrom};

                let mut file = std::fs::File::open(path)?;
                file.seek(SeekFrom::Start(offset))?;
                let mut bytes = Vec::with_capacity(len.min(1024 * 1024));
                file.take(len as u64).read_to_end(&mut bytes)?;
                Ok(bytes)
            }
        }
    }
}

/// Composite seam for transports that support both requests and collaboration.
pub trait WorkspaceApi: RequestTransport + CollabTransport {}

impl<T: RequestTransport + CollabTransport> WorkspaceApi for T {}

/// Owns all workspace state. Persistence is injected through the
/// `WorkspaceStore` and `CollabStore` ports, so the core never depends on a
/// concrete backend. Collaboration state (accounts, permissions, sync log,
/// versions) is kept beside the workspace and exposed through the decided API.
pub(super) fn default_cluster_maintenance_interval() -> Duration {
    std::env::var("ION_OF_NOTES_CLUSTER_MAINTENANCE_INTERVAL_SECS")
        .ok()
        .and_then(|value| value.parse::<u64>().ok())
        .map(Duration::from_secs)
        .filter(|duration| !duration.is_zero())
        .unwrap_or(Duration::from_secs(60))
}

pub struct WorkspaceServer {
    pub workspace: Workspace,
    pub collab: CollabState,
    persistence: Persistence,
    auth: services::AuthService,
    runtime: Runtime,
    webhooks: services::WebhookService,
    notification_emails: Option<std::sync::mpsc::SyncSender<NotificationEmail>>,
    email_tests: BTreeMap<String, std::sync::Arc<email_notifications::EmailTest>>,
    realtime: realtime::RealtimeHub,
    crdt: crdt::CrdtStore,
    /// Published immutable read snapshot; updated by writes (spec-151).
    snapshot_cell: Arc<std::sync::RwLock<Option<WorkspaceSnapshot>>>,
    last_snapshot_publish: std::sync::Mutex<std::time::Instant>,
    publish_reads: std::sync::atomic::AtomicBool,
    public_url: Option<String>,
    email_token_requests: BTreeMap<String, std::time::Instant>,
    cluster: Option<crate::cluster::ClusterWiring>,
    cluster_consumer: EventConsumer,
    cluster_pending: PublicationQueue,
    cluster_recovery: crate::cluster::RecoveryMetrics,
    content_store: Option<Arc<dyn crate::cluster::ContentStore>>,
    cluster_maintenance: Option<Arc<dyn crate::cluster::ClusterMaintenance>>,
    cluster_maintenance_interval: Duration,
}

mod persistence;
use persistence::Persistence;
pub use persistence::{DurableRevision, PersistenceHealth};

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
    cluster_mutation: std::sync::Mutex<Option<persistence::PendingMutation>>,
    cluster_write: std::sync::Mutex<Option<crate::cluster::ClusterWriteContext>>,
    /// Last durable workspace snapshot accepted by the clustered store, used
    /// to compute page-level structural diffs via copy-on-write handles.
    persisted_workspace: std::sync::Mutex<Option<crate::model::Workspace>>,
    /// Copy-on-write workspace baseline used to advance every changed page's
    /// edit revision at the shared mutation boundary (spec 0796).
    edit_revision_baseline: std::sync::Mutex<crate::model::Workspace>,
    /// Authoritative workspace/collaboration revisions matched to the last
    /// coherent shared projection load or successful fenced write (spec 511).
    cluster_projection: std::sync::Mutex<Option<crate::store::ClusterRevisions>>,
    /// Per-page content markers captured with the coherent projection so a
    /// later revision change can load only affected pages (spec 559).
    cluster_page_markers: std::sync::Mutex<Option<std::collections::BTreeMap<String, String>>>,
    /// A failed or uncertain clustered persistence attempt requires a fresh
    /// authoritative reload before this node may reuse or serve its projection
    /// (spec 527).
    cluster_recovery_required: std::sync::atomic::AtomicBool,
    rate_limiter: Box<dyn RateLimitPolicy>,
    login_limiter: RateLimiter,
    shared_rate_store: Option<Arc<dyn crate::store::RateLimitStore>>,
    uploads_dir: std::path::PathBuf,
    upload_max_file_bytes: u64,
    upload_quota_bytes: u64,
    actor: Option<String>,
    session_cache: std::sync::Mutex<SessionCache>,
    realtime_tickets: std::sync::Mutex<TicketStore>,
    media_tickets: std::sync::Mutex<MediaTicketStore>,
    idempotent_responses: std::sync::Mutex<IdempotencyCache>,
    idempotent_writes_since_prune: std::sync::atomic::AtomicU64,
    defer_publication: bool,
    deferred_effects: Vec<DeferredEffect>,
    persistence_recovery: Option<PendingPersistenceRecovery>,
}

struct PendingPersistenceRecovery {
    identity: crate::cluster::ClusterMutationIdentity,
    baseline_workspace_version: u64,
    baseline_collab_version: u64,
    deferred_effects: Vec<DeferredEffect>,
}

enum DeferredEffect {
    DomainEvent(events::DomainEvent),
    RealtimeChange(crate::collab::Change),
    RealtimeCrdtReset {
        page_id: String,
        update: Vec<u8>,
        generation: u64,
    },
    RealtimeComment {
        page_id: String,
        actor: String,
        comment_id: String,
    },
    Snapshot,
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

const DEFAULT_IDEMPOTENCY_CACHE_ENTRIES: usize = 1024;
const MEMORY_MUTATION_IDENTITY_LIMIT: usize = 16_384;
const DEFAULT_IDEMPOTENCY_CACHE_BYTES: usize = 8 * 1024 * 1024;
const DEFAULT_IDEMPOTENCY_RETENTION_SECS: u64 = 24 * 60 * 60;
pub(super) const IDEMPOTENCY_PRUNE_INTERVAL: u64 = 64;

struct IdempotencyCacheEntry {
    stored: crate::store::StoredIdempotentResponse,
    inserted_at: std::time::Instant,
    bytes: usize,
}

impl IdempotencyCacheEntry {
    fn expired(&self, now: std::time::Instant, retention: Duration) -> bool {
        now.duration_since(self.inserted_at) >= retention
            || mutation_receipt_expired(self.stored.created_at, retention)
    }
}

fn mutation_receipt_expired(created_at: u64, retention: Duration) -> bool {
    created_at != 0 && Duration::from_secs(unix_seconds().saturating_sub(created_at)) >= retention
}

struct IdempotencyCache {
    memory_outcomes: std::collections::BTreeMap<String, crate::cluster::ClusterMutationOutcome>,
    memory_outcome_order: std::collections::VecDeque<(String, std::time::Instant)>,
    entries: std::collections::BTreeMap<String, IdempotencyCacheEntry>,
    order: std::collections::VecDeque<String>,
    bytes: usize,
    max_entries: usize,
    max_bytes: usize,
    retention: Duration,
    evictions: u64,
    expired: u64,
}

/// Observable bounds and activity of the in-memory idempotency response cache
/// (spec 0702).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct IdempotencyCacheStats {
    pub entries: usize,
    pub bytes: usize,
    pub max_entries: usize,
    pub max_bytes: usize,
    pub retention_secs: u64,
    pub evictions: u64,
    pub expired: u64,
}

impl IdempotencyCache {
    fn new() -> Self {
        Self {
            memory_outcomes: std::collections::BTreeMap::new(),
            memory_outcome_order: std::collections::VecDeque::new(),
            entries: std::collections::BTreeMap::new(),
            order: std::collections::VecDeque::new(),
            bytes: 0,
            max_entries: DEFAULT_IDEMPOTENCY_CACHE_ENTRIES,
            max_bytes: DEFAULT_IDEMPOTENCY_CACHE_BYTES,
            retention: Duration::from_secs(DEFAULT_IDEMPOTENCY_RETENTION_SECS),
            evictions: 0,
            expired: 0,
        }
    }

    fn configure(&mut self, max_entries: usize, max_bytes: usize, retention: Duration) {
        self.max_entries = max_entries.max(1);
        self.max_bytes = max_bytes.max(1);
        self.retention = retention;
        self.purge_expired(std::time::Instant::now());
        while self.entries.len() > self.max_entries || self.bytes > self.max_bytes {
            self.evict_oldest();
        }
    }

    fn retention(&self) -> Duration {
        self.retention
    }

    fn admit_memory_mutation(
        &mut self,
        key: &str,
        now: std::time::Instant,
    ) -> Result<Option<crate::cluster::ClusterMutationOutcome>, ()> {
        while let Some((expired, _)) = self
            .memory_outcome_order
            .pop_front_if(|(_, committed)| now.duration_since(*committed) >= self.retention)
        {
            self.memory_outcomes.remove(&expired);
        }
        let outcome = self.memory_outcomes.get(key).cloned();
        if outcome.is_none() && self.memory_outcomes.len() >= MEMORY_MUTATION_IDENTITY_LIMIT {
            return Err(());
        }
        Ok(outcome)
    }

    fn remember_memory_mutation(
        &mut self,
        key: &str,
        outcome: crate::cluster::ClusterMutationOutcome,
        now: std::time::Instant,
    ) {
        self.memory_outcomes.insert(key.to_owned(), outcome);
        self.memory_outcome_order.push_back((key.to_owned(), now));
    }

    fn entry_bytes(key: &str, stored: &crate::store::StoredIdempotentResponse) -> usize {
        // Both the lookup map and eviction order own a copy of the key.
        stored.body.len() + stored.fingerprint.len() + 2 * key.len() + 64
    }

    fn remove(&mut self, key: &str) -> Option<IdempotencyCacheEntry> {
        let entry = self.entries.remove(key)?;
        self.bytes = self.bytes.saturating_sub(entry.bytes);
        self.order.retain(|item| item != key);
        Some(entry)
    }

    fn evict_oldest(&mut self) {
        while let Some(key) = self.order.pop_front() {
            if let Some(entry) = self.entries.remove(&key) {
                self.bytes = self.bytes.saturating_sub(entry.bytes);
                self.evictions = self.evictions.saturating_add(1);
                return;
            }
        }
    }

    fn purge_expired(&mut self, now: std::time::Instant) {
        let retention = self.retention;
        let mut expired_keys = Vec::new();
        for (key, entry) in &self.entries {
            if entry.expired(now, retention) {
                expired_keys.push(key.clone());
            }
        }
        for key in expired_keys {
            self.remove(&key);
            self.expired = self.expired.saturating_add(1);
        }
    }

    fn get(
        &mut self,
        key: &str,
        now: std::time::Instant,
    ) -> Option<crate::store::StoredIdempotentResponse> {
        let retention = self.retention;
        let expired = self
            .entries
            .get(key)
            .is_some_and(|entry| entry.expired(now, retention));
        if expired {
            self.remove(key);
            self.expired = self.expired.saturating_add(1);
            return None;
        }
        self.entries.get(key).map(|entry| entry.stored.clone())
    }

    fn insert(
        &mut self,
        key: String,
        stored: crate::store::StoredIdempotentResponse,
        now: std::time::Instant,
    ) {
        self.purge_expired(now);
        self.remove(&key);
        let bytes = Self::entry_bytes(&key, &stored);
        if bytes > self.max_bytes {
            return;
        }
        while self.entries.len() >= self.max_entries
            || self.bytes.saturating_add(bytes) > self.max_bytes
        {
            self.evict_oldest();
        }
        self.bytes = self.bytes.saturating_add(bytes);
        self.order.push_back(key.clone());
        self.entries.insert(
            key,
            IdempotencyCacheEntry {
                stored,
                inserted_at: now,
                bytes,
            },
        );
    }

    fn stats(&self) -> IdempotencyCacheStats {
        IdempotencyCacheStats {
            entries: self.entries.len(),
            bytes: self.bytes,
            max_entries: self.max_entries,
            max_bytes: self.max_bytes,
            retention_secs: self.retention.as_secs(),
            evictions: self.evictions,
            expired: self.expired,
        }
    }
}

pub(super) fn unix_seconds() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0)
}

/// Short-lived reusable media tickets (spec-352).
///
/// A browser `<video>` element cannot attach an `Authorization` header to its
/// range requests, so the signed-in page exchanges its session for a ticket
/// bound to one validated video blob. Unlike WebSocket tickets, the ticket is
/// reusable until it expires because seeking issues multiple range requests.
struct MediaTicket {
    connection: Connection,
    blob_id: String,
    expires_at: std::time::Instant,
}

struct MediaTicketStore {
    entries: std::collections::HashMap<String, MediaTicket>,
    order: std::collections::VecDeque<String>,
    cap: usize,
}

/// Lifetime of a media stream ticket in seconds.
pub const MEDIA_TICKET_TTL_SECS: u64 = 120;
const MEDIA_TICKET_TTL: Duration = Duration::from_secs(MEDIA_TICKET_TTL_SECS);

impl MediaTicketStore {
    fn new() -> Self {
        Self {
            entries: std::collections::HashMap::new(),
            order: std::collections::VecDeque::new(),
            cap: TICKET_CAP,
        }
    }

    fn issue(&mut self, connection: Connection, blob_id: &str, now: std::time::Instant) -> String {
        self.prune(now);
        if self.entries.len() >= self.cap
            && let Some(oldest) = self.order.pop_front()
        {
            self.entries.remove(&oldest);
        }
        let ticket = format!("mt_{}", uuid::Uuid::new_v4());
        self.order.push_back(ticket.clone());
        self.entries.insert(
            ticket.clone(),
            MediaTicket {
                connection,
                blob_id: blob_id.to_string(),
                expires_at: now + MEDIA_TICKET_TTL,
            },
        );
        ticket
    }

    fn redeem(
        &mut self,
        ticket: &str,
        blob_id: &str,
        now: std::time::Instant,
    ) -> Option<Connection> {
        let entry = self.entries.get(ticket)?;
        if entry.expires_at <= now {
            self.entries.remove(ticket);
            self.order.retain(|key| key != ticket);
            return None;
        }
        (entry.blob_id == blob_id).then(|| entry.connection.clone())
    }

    fn prune(&mut self, now: std::time::Instant) {
        let expired: Vec<String> = self
            .entries
            .iter()
            .filter(|(_, entry)| entry.expires_at <= now)
            .map(|(key, _)| key.clone())
            .collect();
        for key in expired {
            self.entries.remove(&key);
            self.order.retain(|item| item != &key);
        }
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
/// Default per-file limit for non-video uploads; video uses its own media cap.
pub const DEFAULT_UPLOAD_MAX_BYTES: u64 = crate::media::MAX_ATTACHMENT_BYTES;
/// Default total upload storage per workspace (best effort, see `prune_uploads`).
pub const DEFAULT_UPLOAD_QUOTA_BYTES: u64 = 1024 * 1024 * 1024;
/// Maximum simultaneous pending uploads before the server refuses new ones.
pub const MAX_PENDING_UPLOADS: usize = 64;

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
        let persisted_workspace = workspace.clone();
        let edit_revision_baseline = workspace.clone();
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
                snapshot_store: None,
                cluster_documents: None,
                async_writer: None,
                health: std::sync::atomic::AtomicU8::new(
                    persistence::PersistenceHealth::Healthy as u8,
                ),
                flush_timeout_millis: std::sync::atomic::AtomicU64::new(30_000),
            },
            auth: services::AuthService::new(Box::new(auth_store)),
            runtime: Runtime {
                connections,
                request_log: Vec::new(),
                request_log_cap: DEFAULT_REQUEST_LOG_CAP,
                plan: Plan::Free,
                block_count_override: None,
                block_count_baseline: 0,
                overloaded: false,
                simulate_write_timeout: false,
                cluster_mutation: std::sync::Mutex::new(None),
                cluster_write: std::sync::Mutex::new(None),
                persisted_workspace: std::sync::Mutex::new(Some(persisted_workspace)),
                edit_revision_baseline: std::sync::Mutex::new(edit_revision_baseline),
                cluster_projection: std::sync::Mutex::new(None),
                cluster_page_markers: std::sync::Mutex::new(None),
                cluster_recovery_required: std::sync::atomic::AtomicBool::new(false),
                rate_limiter: Box::new(RateLimiter::for_plan(Plan::Free, Duration::from_secs(60))),
                login_limiter: RateLimiter::new(
                    DEFAULT_LOGIN_PER_CLIENT,
                    DEFAULT_LOGIN_PER_WORKSPACE,
                    Duration::from_secs(60),
                ),
                shared_rate_store: None,
                uploads_dir: crate::store::uploads_dir(),
                upload_max_file_bytes: DEFAULT_UPLOAD_MAX_BYTES,
                upload_quota_bytes: DEFAULT_UPLOAD_QUOTA_BYTES,
                actor: None,
                session_cache: std::sync::Mutex::new(SessionCache::new()),
                realtime_tickets: std::sync::Mutex::new(TicketStore::new()),
                media_tickets: std::sync::Mutex::new(MediaTicketStore::new()),
                idempotent_responses: std::sync::Mutex::new(IdempotencyCache::new()),
                idempotent_writes_since_prune: std::sync::atomic::AtomicU64::new(0),
                defer_publication: false,
                deferred_effects: Vec::new(),
                persistence_recovery: None,
            },
            webhooks: services::WebhookService::new(),
            notification_emails: None,
            email_tests: BTreeMap::new(),
            realtime: realtime::RealtimeHub::new(256),
            crdt: crdt::CrdtStore::new(),
            snapshot_cell: Arc::new(std::sync::RwLock::new(None)),
            last_snapshot_publish: std::sync::Mutex::new(
                std::time::Instant::now() - Duration::from_secs(1),
            ),
            publish_reads: std::sync::atomic::AtomicBool::new(false),
            public_url: std::env::var("ION_OF_NOTES_PUBLIC_URL")
                .ok()
                .map(|url| url.trim().trim_end_matches('/').to_string())
                .filter(|url| !url.is_empty()),
            email_token_requests: BTreeMap::new(),
            cluster: None,
            cluster_consumer: EventConsumer::default(),
            cluster_pending: PublicationQueue::default(),
            cluster_recovery: crate::cluster::RecoveryMetrics::default(),
            content_store: None,
            cluster_maintenance: None,
            cluster_maintenance_interval: default_cluster_maintenance_interval(),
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
    /// clone happens on the write path, not in a reader (spec-151). A write
    /// that did not change the collaboration version reuses the previous
    /// published collaboration snapshot instead of cloning it (spec-373).
    pub fn publish_snapshot(&self) {
        if !self
            .publish_reads
            .load(std::sync::atomic::Ordering::Relaxed)
        {
            return;
        }
        let version = self.workspace.version;
        let collab_version = self.collab.version;
        let Ok(mut cell) = self.snapshot_cell.write() else {
            return;
        };
        if let Some(previous) = cell.as_ref() {
            if previous.version == version && previous.collab_version == collab_version {
                return;
            }
            let collab = if previous.collab_version == collab_version {
                Arc::clone(&previous.collab)
            } else {
                Arc::new(self.collab.clone())
            };
            let workspace = if previous.version == version {
                Arc::clone(&previous.workspace)
            } else {
                Arc::new(self.workspace.clone())
            };
            *cell = Some(WorkspaceSnapshot {
                workspace,
                collab,
                version,
                collab_version,
            });
            return;
        }
        *cell = Some(WorkspaceSnapshot {
            workspace: Arc::new(self.workspace.clone()),
            collab: Arc::new(self.collab.clone()),
            version,
            collab_version,
        });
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

    pub(super) fn begin_deferred_publication(&mut self) {
        self.runtime.deferred_effects.clear();
        self.runtime.defer_publication = true;
    }

    pub(super) fn deferring_publication(&self) -> bool {
        self.runtime.defer_publication
    }

    pub(super) fn discard_deferred_publication(&mut self) {
        self.runtime.deferred_effects.clear();
        self.runtime.defer_publication = false;
    }

    fn take_deferred_publication(&mut self) -> Vec<DeferredEffect> {
        self.runtime.defer_publication = false;
        std::mem::take(&mut self.runtime.deferred_effects)
    }

    pub(super) fn commit_deferred_publication(&mut self) {
        let effects = self.take_deferred_publication();
        self.apply_deferred_effects(effects);
    }

    fn apply_deferred_effects(&mut self, effects: Vec<DeferredEffect>) {
        for effect in effects {
            match effect {
                DeferredEffect::DomainEvent(event) => self.emit_domain_event(event),
                DeferredEffect::RealtimeChange(change) => self.realtime.publish_change(change),
                DeferredEffect::RealtimeCrdtReset {
                    page_id,
                    update,
                    generation,
                } => self
                    .realtime
                    .publish_crdt_reset(&page_id, &update, generation),
                DeferredEffect::RealtimeComment {
                    page_id,
                    actor,
                    comment_id,
                } => self.realtime.publish_comment(page_id, actor, comment_id),
                DeferredEffect::Snapshot => self.publish_snapshot(),
            }
        }
    }

    pub(super) fn publish_comment_realtime(
        &mut self,
        page_id: String,
        actor: String,
        comment_id: String,
    ) {
        if self.deferring_publication() {
            self.runtime
                .deferred_effects
                .push(DeferredEffect::RealtimeComment {
                    page_id,
                    actor,
                    comment_id,
                });
        } else {
            self.realtime.publish_comment(page_id, actor, comment_id);
        }
    }

    pub(super) fn publish_or_defer_change(
        &mut self,
        change: crate::collab::Change,
        checkpoint_notices: Vec<(String, Vec<u8>, u64)>,
    ) {
        if self.deferring_publication() {
            self.runtime
                .deferred_effects
                .push(DeferredEffect::RealtimeChange(change));
            for (page_id, update, generation) in checkpoint_notices {
                self.runtime
                    .deferred_effects
                    .push(DeferredEffect::RealtimeCrdtReset {
                        page_id,
                        update,
                        generation,
                    });
            }
            self.runtime.deferred_effects.push(DeferredEffect::Snapshot);
            return;
        }
        self.realtime.publish_change(change);
        for (page_id, update, generation) in checkpoint_notices {
            self.realtime
                .publish_crdt_reset(&page_id, &update, generation);
        }
        self.publish_snapshot();
    }

    pub(super) fn publish_or_defer_crdt_reset(
        &mut self,
        page_id: &str,
        update: &[u8],
        generation: u64,
    ) {
        if self.deferring_publication() {
            self.runtime
                .deferred_effects
                .push(DeferredEffect::RealtimeCrdtReset {
                    page_id: page_id.to_string(),
                    update: update.to_vec(),
                    generation,
                });
        } else {
            self.realtime
                .publish_crdt_reset(page_id, update, generation);
        }
    }

    pub(super) fn publish_or_defer_snapshot(&mut self, throttled: bool) {
        if self.deferring_publication() {
            self.runtime.deferred_effects.push(DeferredEffect::Snapshot);
        } else if throttled {
            self.publish_snapshot_throttled();
        } else {
            self.publish_snapshot();
        }
    }

    pub fn snapshot(&self) -> &Workspace {
        &self.workspace
    }

    /// Whether this server requires a persisted session token.
    pub fn requires_auth(&self) -> bool {
        self.auth.requires_auth()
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
        let Some(session) = self.auth.resolve_session(&token_hash)? else {
            return self.resolve_api_token_connection(token, &token_hash);
        };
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

    fn resolve_api_token_connection(
        &self,
        token: &str,
        token_hash: &str,
    ) -> io::Result<Option<Connection>> {
        let Some(api_token) = self.auth.find_api_token(token_hash)? else {
            return Ok(None);
        };
        if auth::api_token_is_expired_at(&api_token, &crate::model::now_iso()) {
            return Ok(None);
        }
        let Some(member) = self
            .collab
            .members
            .iter()
            .find(|member| member.id == api_token.member_id)
        else {
            return Ok(None);
        };
        let role_capabilities = capabilities_for_role(member.role);
        let mut capabilities = BTreeSet::new();
        for scope in &api_token.scopes {
            let mut granted = |capability: Capability| {
                if role_capabilities.contains(&capability) {
                    capabilities.insert(capability);
                }
            };
            match scope.as_str() {
                "content:read" => granted(Capability::ReadContent),
                "content:write" => {
                    granted(Capability::UpdateContent);
                    granted(Capability::InsertContent);
                }
                "comments:read" => granted(Capability::ReadComments),
                "comments:write" => granted(Capability::InsertComments),
                "users:read" => {
                    if role_capabilities.contains(&Capability::UserInfoWithEmail)
                        || role_capabilities.contains(&Capability::UserInfoWithoutEmail)
                    {
                        capabilities.insert(Capability::UserInfoWithoutEmail);
                    }
                }
                "users:email" => granted(Capability::UserInfoWithEmail),
                _ => {}
            }
        }
        let mut connection = Connection::new(
            format!("token-{}", api_token.id),
            token,
            member.id.clone(),
            self.workspace.settings.id.clone(),
            capabilities,
        );
        connection.kind = ConnectionKind::Api;
        Ok(Some(connection))
    }

    /// Drop a cached session (logout or explicit revocation).
    pub fn invalidate_session(&self, token: &str) {
        let token_hash = auth::hash_token(token);
        self.runtime.session_cache.lock_or_log().remove(&token_hash);
        self.cluster_publish(crate::cluster::ClusterEvent::AuthChanged {
            node_id: self
                .cluster
                .as_ref()
                .map(|cluster| cluster.node_id().to_string())
                .unwrap_or_else(|| "local".to_string()),
            member_id: None,
        });
    }

    /// Remove every session for one member and clear the in-memory auth caches
    /// (password change/reset, spec-152).
    pub fn revoke_member_sessions(&mut self, member_id: &str) -> std::io::Result<()> {
        self.auth.delete_member_sessions(member_id)?;
        self.clear_session_caches();
        self.cluster_publish(crate::cluster::ClusterEvent::AuthChanged {
            node_id: self
                .cluster
                .as_ref()
                .map(|cluster| cluster.node_id().to_string())
                .unwrap_or_else(|| "local".to_string()),
            member_id: Some(member_id.to_string()),
        });
        Ok(())
    }

    fn clear_session_caches(&self) {
        self.runtime.session_cache.lock_or_log().clear();
        self.runtime.realtime_tickets.lock_or_log().clear();
        self.runtime.media_tickets.lock_or_log().clear();
    }

    /// Issue a reusable short-lived ticket for one validated media blob.
    pub fn issue_media_ticket(&self, connection: &Connection, blob_id: &str) -> String {
        self.runtime.media_tickets.lock_or_log().issue(
            connection.clone(),
            blob_id,
            std::time::Instant::now(),
        )
    }

    /// Redeem a media ticket for the blob it was issued for.
    pub fn redeem_media_ticket(&self, ticket: &str, blob_id: &str) -> Option<Connection> {
        self.runtime
            .media_tickets
            .lock_or_log()
            .redeem(ticket, blob_id, std::time::Instant::now())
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

    /// Configure the bounded in-memory idempotency cache and durable receipt
    /// retention window (spec 0702).
    pub fn configure_idempotency_cache(
        &mut self,
        max_entries: usize,
        max_bytes: usize,
        retention: Duration,
    ) {
        if let Ok(mut cache) = self.runtime.idempotent_responses.lock() {
            cache.configure(max_entries, max_bytes, retention);
        }
    }

    /// Current idempotency cache bounds and counters for metrics/tests.
    pub fn idempotency_cache_stats(&self) -> IdempotencyCacheStats {
        self.runtime
            .idempotent_responses
            .lock()
            .map(|cache| cache.stats())
            .unwrap_or(IdempotencyCacheStats {
                entries: 0,
                bytes: 0,
                max_entries: 0,
                max_bytes: 0,
                retention_secs: 0,
                evictions: 0,
                expired: 0,
            })
    }

    /// Remove durable idempotency receipts older than the configured retention
    /// window and return the number removed (spec 0702).
    pub fn prune_idempotent_responses(&self) -> std::io::Result<usize> {
        let Some(store) = self.persistence.snapshot_store.as_ref() else {
            return Ok(0);
        };
        let retention = self
            .runtime
            .idempotent_responses
            .lock()
            .map(|cache| cache.retention().as_secs())
            .unwrap_or(DEFAULT_IDEMPOTENCY_RETENTION_SECS);
        let cutoff = unix_seconds().saturating_sub(retention);
        store.prune_idempotent_responses(&self.workspace.settings.id, cutoff)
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
        self.webhooks.set_allow_insecure(allow);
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

    /// Validate startup/readiness upload storage: writable, regular directory
    /// and inside an explicitly configured data root.
    pub fn validate_upload_storage(&self) -> std::io::Result<()> {
        if self.content_store.is_some() {
            return Ok(());
        }
        crate::store::validate_upload_directory(&self.runtime.uploads_dir)
    }

    /// Validate every runtime dependency required to serve requests: upload
    /// storage or shared content backend, cluster revision storage and shared
    /// rate limiting. Local deployments need no external probe.
    pub fn validate_readiness(&self) -> std::io::Result<()> {
        self.validate_upload_storage()?;
        if let Some(store) = &self.content_store {
            store.health()?;
        }
        if let Some(cluster) = &self.cluster {
            cluster.revision().revision(&self.workspace.settings.id)?;
        }
        if let Some(store) = &self.runtime.shared_rate_store {
            store.health()?;
        }
        Ok(())
    }

    /// Override the directory that stores uploaded file content (spec-138).
    pub fn use_uploads_dir(&mut self, dir: std::path::PathBuf) {
        self.runtime.uploads_dir = dir;
    }

    /// Read a validated stored video blob for the desktop viewer (spec-352).
    ///
    /// Only ids recorded as video uploads in the workspace are readable; the
    /// path is derived from the uploads directory and the id, never from a
    /// caller-supplied path.
    pub fn read_video_blob(&self, id: &str) -> Result<Vec<u8>, String> {
        if self.video_upload(id).is_none() {
            return Err("media not found".to_owned());
        }
        self.read_video_file(id).map_err(|error| error.to_string())
    }

    pub(crate) fn read_video_for_session(
        &self,
        id: &str,
        bearer: Option<&str>,
    ) -> Result<Vec<u8>, (u16, &'static str)> {
        let mut request = ApiRequest::new(Method::Get, "/api/v2/media/blob", None);
        if let Some(bearer) = bearer {
            request = request.with_header(AUTH_HEADER, format!("Bearer {bearer}"));
        }
        let connection = self
            .authenticate_local_or_session(&request)
            .map_err(|error| (error.status(), error.message()))?;
        self.authorized_video_upload(&connection, id)?;
        self.read_video_file(id)
            .map_err(|error| match error.kind() {
                std::io::ErrorKind::NotFound => (404, "media not found"),
                std::io::ErrorKind::InvalidData => (422, "video exceeds its byte limit"),
                _ => (503, "could not read stored video"),
            })
    }

    fn video_upload(&self, id: &str) -> Option<&crate::model::FileUpload> {
        if !crate::media::valid_video_blob_id(id) {
            return None;
        }
        self.workspace.file_uploads.iter().find(|upload| {
            upload.id == id
                && upload
                    .content_type
                    .as_deref()
                    .is_some_and(|mime| mime.starts_with("video/"))
        })
    }

    fn authorized_video_upload(
        &self,
        connection: &Connection,
        id: &str,
    ) -> Result<&crate::model::FileUpload, (u16, &'static str)> {
        if !connection.has(Capability::ReadContent) {
            return Err((403, "read content capability is required"));
        }
        let upload = self.video_upload(id).ok_or((404, "media not found"))?;
        if let Some(page_id) = upload.page_id.as_deref()
            && !self.can_read_page(connection, page_id)
        {
            return Err((403, "read access to this page is not allowed"));
        }
        Ok(upload)
    }

    pub(crate) fn authorized_video_media(
        &self,
        connection: &Connection,
        id: &str,
    ) -> Result<AuthorizedVideoMedia, (u16, &'static str)> {
        let upload = self.authorized_video_upload(connection, id)?;
        let source = if let Some(store) = &self.content_store {
            VideoMediaSource::Shared {
                store: Arc::clone(store),
                workspace_id: self.workspace.settings.id.clone(),
                id: id.to_string(),
            }
        } else {
            VideoMediaSource::Local {
                path: self.runtime.uploads_dir.join(id),
            }
        };
        Ok(AuthorizedVideoMedia {
            content_type: upload.content_type.clone().unwrap_or_default(),
            filename: upload.filename.clone().unwrap_or_else(|| id.to_string()),
            source,
        })
    }

    fn read_video_file(&self, id: &str) -> std::io::Result<Vec<u8>> {
        use std::io::{self, Read as _};

        let budget = crate::media::MAX_VIDEO_BYTES;
        let bytes = if let Some(store) = &self.content_store {
            store
                .get(&self.workspace.settings.id, id)?
                .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "media not found"))?
        } else {
            let mut bytes = Vec::new();
            std::fs::File::open(self.uploads_dir().join(id))?
                .take(budget as u64 + 1)
                .read_to_end(&mut bytes)?;
            bytes
        };
        if bytes.len() > budget {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "video exceeds its byte limit",
            ));
        }
        Ok(bytes)
    }

    /// Directory that stores uploaded file content.
    pub fn uploads_dir(&self) -> &std::path::Path {
        &self.runtime.uploads_dir
    }

    /// Persist one upload body atomically and return its size.
    pub fn store_upload_content(&self, upload_id: &str, content: &[u8]) -> std::io::Result<u64> {
        self.store_upload_content_limit(upload_id, content, self.runtime.upload_max_file_bytes)
    }

    /// Persist one validated video body using the shared video media limit.
    pub fn store_video_content(&self, upload_id: &str, content: &[u8]) -> std::io::Result<u64> {
        self.store_upload_content_limit(upload_id, content, crate::media::MAX_VIDEO_BYTES as u64)
    }

    fn store_upload_content_limit(
        &self,
        upload_id: &str,
        content: &[u8],
        max_bytes: u64,
    ) -> std::io::Result<u64> {
        let size = content.len() as u64;
        if size > max_bytes {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                format!("file exceeds the {max_bytes} byte upload limit"),
            ));
        }
        if self.upload_usage().saturating_add(size) > self.runtime.upload_quota_bytes {
            return Err(std::io::Error::new(
                std::io::ErrorKind::StorageFull,
                "workspace upload quota exhausted",
            ));
        }
        if let Some(store) = &self.content_store {
            store.put(&self.workspace.settings.id, upload_id, content)?;
            return Ok(size);
        }
        let dir = &self.runtime.uploads_dir;
        std::fs::create_dir_all(dir)?;
        let target = dir.join(upload_id);
        let temporary = dir.join(format!("{upload_id}.tmp"));
        {
            use std::io::Write as _;
            let mut file = std::fs::File::create(&temporary)?;
            file.write_all(content)?;
            file.sync_all()?;
        }
        if let Err(error) = std::fs::rename(&temporary, &target) {
            if target.exists() {
                std::fs::remove_file(&target)?;
                std::fs::rename(&temporary, &target)?;
            } else {
                let _ = std::fs::remove_file(&temporary);
                return Err(error);
            }
        }
        crate::ops::sync_directory(dir)?;
        Ok(content.len() as u64)
    }

    /// Size of the stored body for one upload, if it was written.
    pub fn upload_content_len(&self, upload_id: &str) -> Option<u64> {
        if let Some(store) = &self.content_store {
            return store
                .len(&self.workspace.settings.id, upload_id)
                .ok()
                .flatten();
        }
        std::fs::metadata(self.runtime.uploads_dir.join(upload_id))
            .ok()
            .filter(|metadata| metadata.is_file())
            .map(|metadata| metadata.len())
    }

    /// Remove one stored upload body from the active content backend.
    pub fn remove_upload_content(&self, upload_id: &str) -> std::io::Result<()> {
        if let Some(store) = &self.content_store {
            return store.delete(&self.workspace.settings.id, upload_id);
        }
        let lock_path = crate::ops::lock_path_for_uploads(&self.runtime.uploads_dir);
        let _storage_lock = crate::ops::StorageLock::exclusive(&lock_path)?;
        match std::fs::remove_file(self.runtime.uploads_dir.join(upload_id)) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(error),
        }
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
        let lock_path = crate::ops::lock_path_for_uploads(&self.runtime.uploads_dir);
        let Ok(_storage_lock) = crate::ops::StorageLock::exclusive(&lock_path) else {
            return false;
        };
        let now = jiff::Timestamp::now();
        let directory = self.runtime.uploads_dir.clone();
        let content_store = self.content_store.clone();
        let workspace_id = self.workspace.settings.id.clone();
        let before = self.workspace.file_uploads.len();
        self.workspace.file_uploads.retain(|upload| {
            let expired = upload.status == crate::model::UploadStatus::Pending
                && upload
                    .expiry_time
                    .as_deref()
                    .and_then(|value| value.parse::<jiff::Timestamp>().ok())
                    .is_some_and(|expiry| expiry < now);
            if expired {
                if let Some(store) = &content_store {
                    let _ = store.delete(&workspace_id, &upload.id);
                } else {
                    let _ = std::fs::remove_file(directory.join(&upload.id));
                }
            }
            !expired
        });
        let ids: std::collections::HashSet<&str> = self
            .workspace
            .file_uploads
            .iter()
            .map(|upload| upload.id.as_str())
            .collect();
        if let Some(store) = &content_store {
            if let Ok(names) = store.list(&workspace_id) {
                for name in names {
                    if name.ends_with(".tmp") || !ids.contains(name.as_str()) {
                        let _ = store.delete(&workspace_id, &name);
                    }
                }
            }
        } else if let Ok(entries) = std::fs::read_dir(&directory) {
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

    /// Prepare a page mutation through the shared admission/normalization
    /// pipeline using persisted revision or deleted-id tombstone policy.
    pub(in crate::server) fn prepare_page_mutation(
        &self,
        previous: Option<&crate::model::Page>,
        candidate: crate::model::Page,
    ) -> Result<mutation::PreparedPageMutation, String> {
        let initial = self.collab.initial_page_edit_revision(&candidate.id);
        mutation::prepare_page_mutation(&self.workspace, previous, candidate, initial)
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
        self.webhooks.set_sender(Arc::new(sender));
    }

    /// Clone the sender handle so a worker can deliver outside the server lock.
    pub(crate) fn webhook_sender(&self) -> Arc<dyn WebhookSender> {
        self.webhooks.sender()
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

    /// Single write path (DRY): bump the version, append one sync-log entry,
    /// and persist both documents. Every mutation goes through here and reports
    /// a storage failure to the caller instead of hiding it (spec-015).
    fn write(&mut self, op: ChangeOp, page_id: &str) -> std::io::Result<()> {
        self.commit_write(
            op,
            page_id,
            None,
            crate::cluster::ClusterWriteScope::Full,
            false,
        )
    }

    /// Write path for a structural mutation that may affect several pages,
    /// parent markers or the complete page order (spec 0797).
    pub(in crate::server) fn write_structural(
        &mut self,
        op: ChangeOp,
        page_id: &str,
    ) -> std::io::Result<()> {
        self.commit_write(
            op,
            page_id,
            None,
            crate::cluster::ClusterWriteScope::Full,
            true,
        )
    }

    /// Write path for a single page mutation whose only page-tree impact is
    /// that page. Clustered adapters may write only this page's rows.
    fn write_page(&mut self, op: ChangeOp, page_id: &str) -> std::io::Result<()> {
        self.commit_write(
            op,
            page_id,
            None,
            crate::cluster::ClusterWriteScope::Page(page_id.to_string()),
            false,
        )
    }

    /// Write path for a single block mutation (spec-133).
    fn write_block(&mut self, op: ChangeOp, page_id: &str, block_id: &str) -> std::io::Result<()> {
        self.commit_write(
            op,
            page_id,
            Some(block_id),
            crate::cluster::ClusterWriteScope::Block {
                page_id: page_id.to_string(),
                block_id: block_id.to_string(),
            },
            false,
        )
    }

    fn commit_write(
        &mut self,
        op: ChangeOp,
        page_id: &str,
        block_id: Option<&str>,
        scope: crate::cluster::ClusterWriteScope,
        force_full: bool,
    ) -> std::io::Result<()> {
        let full_snapshot = matches!(op, ChangeOp::Replace) || force_full;
        let result = self.commit_with_persistence(
            op,
            page_id,
            |server| {
                if matches!(op, ChangeOp::Replace) {
                    server.persist()
                } else if full_snapshot {
                    server.schedule_full_persist()
                } else {
                    server.schedule_persist(page_id, block_id)
                }
            },
            scope,
            force_full,
        );
        if result.is_err() {
            self.reload_after_failure();
        }
        result
    }

    /// Advance the edit token of every existing page whose content changed
    /// since the last committed mutation boundary (spec 0796). Copy-on-write
    /// page handles make unchanged pages cheap to detect.
    fn bump_changed_page_revisions(&mut self) {
        let baseline = self.runtime.edit_revision_baseline.lock_or_log().clone();
        let plan = crate::model::WorkspaceMutationPlan::between(&baseline, &self.workspace);
        for id in plan.changed_pages {
            match (baseline.page(&id), self.workspace.page_mut(&id)) {
                (Some(old), Some(page)) => {
                    let (revision, _) = mutation::normalized_revision(old, page);
                    page.edit_revision = revision;
                }
                (None, Some(page)) => {
                    // New or recreated ids start above any deleted revision so
                    // pre-delete edit tokens cannot target the new incarnation.
                    page.edit_revision = self.collab.initial_page_edit_revision(&id);
                }
                _ => {}
            }
        }
    }

    fn remember_edit_revision_baseline(&self) {
        *self.runtime.edit_revision_baseline.lock_or_log() = self.workspace.clone();
    }

    fn commit_with_persistence(
        &mut self,
        op: ChangeOp,
        page_id: &str,
        persist: impl FnOnce(&Self) -> std::io::Result<()>,
        scope: crate::cluster::ClusterWriteScope,
        force_full: bool,
    ) -> std::io::Result<()> {
        self.ensure_persistence_write_admitted()?;
        let revision_baseline = self.runtime.edit_revision_baseline.lock_or_log().clone();
        let mutation_plan =
            crate::model::WorkspaceMutationPlan::between(&revision_baseline, &self.workspace);
        for id in &mutation_plan.removed_pages {
            if let Some(removed) = revision_baseline.page(id) {
                self.collab
                    .record_page_revision_tombstone(id, removed.edit_revision);
            }
        }
        self.bump_changed_page_revisions();
        self.workspace.bump_version();
        let actor = self.current_actor();
        let full_snapshot = matches!(op, ChangeOp::Replace) || force_full;
        let change = self.collab.record(op, page_id, &actor);
        self.collab
            .record_confirmation_scope(change.seq, &mutation_plan);
        if self.has_cluster() {
            let hydrated = if full_snapshot {
                self.hydrate_cluster_crdt_documents()
            } else {
                self.hydrate_cluster_crdt_page(page_id)
            };
            if let Err(error) = hydrated {
                return Err(std::io::Error::other(error));
            }
        }
        // Plan the history-preserving CRDT replacement before persistence so
        // clustered peers can apply the exact same transition in event order
        // instead of re-seeding from the latest durable snapshot (spec-445).
        let planned = if full_snapshot {
            self.crdt.plan_reseed_all(&self.workspace)
        } else {
            self.crdt.plan_reseed_page(&self.workspace, page_id)
        };
        let mut reseed_error = None;
        let plan = match planned {
            Ok(plan) => plan,
            Err(error) => {
                reseed_error = Some(error);
                crdt::CrdtReseedPlan::default()
            }
        };
        let checkpoint_notices = if reseed_error.is_none() {
            plan.checkpoint_notices()
        } else {
            Vec::new()
        };
        if let Some(cluster) = &self.cluster {
            use base64::Engine as _;
            let reseeds = plan
                .docs
                .iter()
                .map(|prepared| crate::cluster::CrdtReseed {
                    page_id: prepared.page_id.clone(),
                    update: base64::engine::general_purpose::STANDARD.encode(&prepared.update),
                    reset: prepared.reset,
                    generation: prepared.generation,
                })
                .collect();
            let mut crdt_changes = ClusterCrdtChanges::default();
            if reseed_error.is_none() {
                crdt_changes.documents = plan
                    .docs
                    .iter()
                    .map(|prepared| (prepared.page_id.clone(), prepared.encoded_state()))
                    .collect();
                crdt_changes.removed = plan.resets.clone();
            } else if full_snapshot {
                crdt_changes.removed = self.crdt.page_ids();
            } else {
                crdt_changes.removed.push(page_id.to_string());
            }
            self.persist_cluster_event_with_crdt_scoped(
                Some(&self.workspace),
                crate::cluster::ClusterEvent::ChangeWithReseed {
                    node_id: cluster.node_id().to_string(),
                    change: change.clone(),
                    reseeds,
                },
                &crdt_changes,
                &scope,
            )?;
        } else {
            persist(self)?;
        }
        // A REST write is the structure source of truth; rebuild existing
        // CRDT documents from the new snapshot with a fresh generation client
        // id instead of reusing a prior document's client id and clocks.
        if let Some(error) = reseed_error {
            if full_snapshot {
                tracing::warn!(%error, "full workspace CRDT reseed failed; dropping documents");
                self.crdt.reset_all();
            } else {
                tracing::warn!(%error, page_id, "page CRDT reseed failed; dropping document");
                self.crdt.reset_page(page_id);
            }
        } else {
            self.crdt.apply_reseed_plan(plan);
        }
        self.publish_or_defer_change(change, checkpoint_notices);
        self.remember_edit_revision_baseline();
        Ok(())
    }

    /// Set the retained CRDT history operation budget before a checkpoint is
    /// installed on the next mutation or authoritative replacement (spec 563).
    pub fn set_crdt_checkpoint_history_ops(&mut self, operations: usize) {
        self.crdt.set_checkpoint_history_ops(operations);
    }

    /// Sync one page's CRDT text after an optional state vector.
    pub fn crdt_sync(
        &mut self,
        page_id: &str,
        state_vector: Option<&[u8]>,
    ) -> Result<(Vec<u8>, Vec<u8>), String> {
        let outcome = self.crdt_sync_with_generation(page_id, state_vector, None)?;
        if outcome.reset_required && state_vector.is_some() {
            return Err("CRDT generation changed; resynchronize the page".to_string());
        }
        Ok((outcome.update, outcome.state_vector))
    }

    /// Sync one page's CRDT text including checkpoint generation state so the
    /// caller can discard a stale local document before applying a full reset
    /// update (spec 563).
    pub fn crdt_sync_with_generation(
        &mut self,
        page_id: &str,
        state_vector: Option<&[u8]>,
        known_generation: Option<u64>,
    ) -> Result<crdt::CrdtSyncOutcome, String> {
        self.ensure_cluster_crdt_page(page_id)?;
        self.crdt.ensure_page(&self.workspace, page_id)?;
        self.crdt
            .sync_with_generation(&self.workspace, page_id, state_vector, known_generation)
    }

    /// Apply a CRDT update, project the merged text and persist the snapshot.
    pub fn apply_crdt_update(
        &mut self,
        page_id: &str,
        update: &[u8],
        actor: &str,
    ) -> Result<Vec<u8>, String> {
        self.apply_crdt_update_with_generation(page_id, update, actor, None)
            .map(|outcome| outcome.update)
    }

    /// Apply a CRDT update and report whether the server installed a compact
    /// checkpoint generation (spec 563). A caller that supplies a stale
    /// generation is rejected instead of merging incompatible operations.
    pub fn apply_crdt_update_with_generation(
        &mut self,
        page_id: &str,
        update: &[u8],
        actor: &str,
        known_generation: Option<u64>,
    ) -> Result<crdt::CrdtUpdateOutcome, String> {
        self.ensure_cluster_crdt_page(page_id)?;
        self.crdt.ensure_page(&self.workspace, page_id)?;
        if let Some(known) = known_generation {
            let current = self
                .crdt
                .generation(page_id)
                .ok_or_else(|| format!("page not found: {page_id}"))?;
            if known != current {
                return Err("CRDT generation changed; resynchronize the page".to_string());
            }
        }
        let revision_baseline = self.runtime.edit_revision_baseline.lock_or_log().clone();
        let previous = self.workspace.page(page_id).cloned();
        let merged = self.crdt.apply_update(&self.workspace, page_id, update)?;
        self.crdt.project(&mut self.workspace, page_id)?;
        if let Some(previous) = &previous
            && let Some(current) = self.workspace.page(page_id).cloned()
        {
            let mut comparable = current.clone();
            comparable.edit_revision = previous.edit_revision;
            if comparable != *previous
                && let Some(slot) = self.workspace.page_mut(page_id)
            {
                slot.edit_revision = previous.edit_revision.saturating_add(1);
            }
            let current = self.workspace.page(page_id).cloned().unwrap_or(current);
            crate::model::rebase_comments_between_pages(
                &mut self.workspace.comments,
                previous,
                &current,
            );
        }
        let checkpoint = if self.crdt.checkpoint_needed(page_id) {
            self.crdt.plan_checkpoint_page(&self.workspace, page_id)?
        } else {
            None
        };
        let broadcast_update = checkpoint
            .as_ref()
            .map_or_else(|| merged.clone(), |prepared| prepared.update.clone());
        let mutation_plan =
            crate::model::WorkspaceMutationPlan::between(&revision_baseline, &self.workspace);
        let base_revision_digest = self.workspace.revision_digest.clone();
        self.workspace.bump_version();
        let change = self.collab.record(ChangeOp::Update, page_id, actor);
        self.collab
            .record_confirmation_scope(change.seq, &mutation_plan);
        let persisted = if let Some(cluster) = &self.cluster {
            use base64::Engine as _;
            let mut crdt_changes = ClusterCrdtChanges::default();
            if let Some(prepared) = &checkpoint {
                crdt_changes
                    .documents
                    .push((page_id.to_string(), prepared.encoded_state()));
            } else if let Some(bytes) = self.crdt.encoded_document_state(page_id) {
                crdt_changes.documents.push((page_id.to_string(), bytes));
            }
            self.persist_cluster_event_with_crdt(
                Some(&self.workspace),
                crate::cluster::ClusterEvent::CrdtUpdate {
                    node_id: cluster.node_id().to_string(),
                    page_id: page_id.to_string(),
                    update: base64::engine::general_purpose::STANDARD.encode(&broadcast_update),
                },
                &crdt_changes,
            )
        } else {
            self.schedule_persist(page_id, None)
        };
        if let Err(error) = persisted {
            self.reload_after_failure();
            self.crdt.reset_page(page_id);
            return Err(error.to_string());
        }
        self.remember_edit_revision_baseline();
        let outcome = if let Some(prepared) = checkpoint {
            let generation = prepared.generation;
            let update = prepared.update.clone();
            self.crdt.apply_reseed_plan(crdt::CrdtReseedPlan {
                docs: vec![prepared],
                resets: Vec::new(),
            });
            self.publish_or_defer_crdt_reset(page_id, &update, generation);
            crdt::CrdtUpdateOutcome {
                update,
                generation,
                reset_required: true,
                workspace_revision: self.workspace.version,
                base_revision_digest,
                workspace_revision_digest: self.workspace.revision_digest.clone(),
            }
        } else {
            crdt::CrdtUpdateOutcome {
                update: merged,
                generation: self.crdt.generation(page_id).unwrap_or(0),
                reset_required: false,
                workspace_revision: self.workspace.version,
                base_revision_digest,
                workspace_revision_digest: self.workspace.revision_digest.clone(),
            }
        };
        self.publish_or_defer_snapshot(true);
        Ok(outcome)
    }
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
