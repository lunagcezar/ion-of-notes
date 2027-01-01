//! Application composition root (bootstrap).
//!
//! This is the only module that wires concrete adapters to the core ports
//! (Dependency Inversion). It loads or seeds the workspace and collaboration
//! documents, builds the `WorkspaceServer` with both JSON persistence
//! adapters, and wraps it in the `Client`. `main.rs` and the desktop window
//! ask this layer for a ready-made object graph instead of assembling it
//! themselves, so the wiring exists once (DRY) and has a single reason to
//! change (SRP).
//!
//! Direction of dependencies: `app -> client -> server -> model` and
//! `server -> store`. The domain never depends on this outer layer, and no
//! egui type appears here.

use crate::auth::{self, Account, AuthStore, NoAuthStore};
use crate::client::{Client, ClientError, MediaTransport};
use crate::collab::{CollabState, Role};
use crate::model::{Workspace, WorkspaceCatalog, now_iso};
use crate::remote::RemoteApi;
use crate::server::realtime::{Awareness, ServerMessage};
use crate::server::{ApiRequest, ApiResponse, CollabTransport, RequestTransport, WorkspaceServer};
use crate::store::{self, SqliteStore};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::Receiver;

pub mod desktop_session;
pub mod media_staging;
#[cfg(all(feature = "native-tray", any(windows, target_os = "linux")))]
pub mod native_tray;
pub mod platform;
#[cfg(all(feature = "native-tray", any(windows, target_os = "linux")))]
pub mod server_tray;
pub use desktop_session::transition_local_workspace;

/// The desktop transport: local in-process server or remote HTTP/WebSocket.
pub enum DesktopApi {
    Local(Box<WorkspaceServer>),
    Remote(RemoteApi),
}

/// Validation and adapter rules for the server login flow.
pub fn validate_server_url(url: &str) -> Result<(), String> {
    crate::remote::validate_remote_url(url)
}

/// Parse a server URL list for failover (spec 0674) through the app facade so
/// UI modules do not depend on the remote adapter directly.
pub fn parse_server_endpoints(input: &str) -> Result<Vec<String>, String> {
    crate::remote::parse_server_endpoints(input)
}

/// Remembered remote login metadata exposed to UI controllers through the
/// application facade.
pub type RememberedServerSession = crate::remote::RemoteSession;

/// One typed remote account mutation executed off the UI thread.
pub enum RemoteAccountOperation {
    ChangePassword {
        current_password: String,
        new_password: String,
    },
    ResetPassword {
        email: String,
        new_password: String,
    },
}

/// Typed result of a background account mutation.
pub enum RemoteAccountOutcome {
    PasswordChanged(Result<crate::auth::SessionResponse, String>),
    PasswordReset(Result<(), String>),
    Registered(Result<crate::auth::SessionResponse, String>),
}

/// Register an invited account on a background job (spec-418).
pub fn spawn_remote_registration(
    url: String,
    email: String,
    password: String,
    invite_token: String,
) -> io::Result<Receiver<RemoteAccountOutcome>> {
    let (result, completed) = std::sync::mpsc::channel();
    std::thread::Builder::new()
        .name("desktop-registration".into())
        .spawn(move || {
            let outcome = crate::remote::register_account(&url, &email, &password, &invite_token);
            let _ = result.send(RemoteAccountOutcome::Registered(outcome));
        })?;
    Ok(completed)
}

impl DesktopApi {
    /// Whether this desktop client uses the remote transport.
    pub fn is_remote(&self) -> bool {
        matches!(self, Self::Remote(_))
    }

    /// The active remote endpoint after any failover (spec 0674).
    pub fn active_remote_url(&self) -> Option<String> {
        match self {
            Self::Remote(remote) => Some(remote.base_url()),
            Self::Local(_) => None,
        }
    }

    /// Build a detached remote client for a background worker. The returned
    /// client owns the same endpoint/session without exposing transport types.
    pub fn detached_remote_client(&self) -> Option<Client<DesktopApi>> {
        let Self::Remote(remote) = self else {
            return None;
        };
        let token = remote.rest().token().to_owned();
        Some(Client::with_token(Self::Remote(remote.clone()), token))
    }

    /// Run one blocking job on a detached remote client; `Ok(None)` is local.
    pub fn spawn_remote_job<T: Send + 'static>(
        &self,
        job: impl FnOnce(&mut Client<DesktopApi>) -> T + Send + 'static,
    ) -> io::Result<Option<Receiver<T>>> {
        let Some(mut client) = self.detached_remote_client() else {
            return Ok(None);
        };
        let (result, completed) = std::sync::mpsc::channel();
        std::thread::Builder::new()
            .name("desktop-remote-job".into())
            .spawn(move || {
                let _ = result.send(job(&mut client));
            })?;
        Ok(Some(completed))
    }

    /// Run one password change/reset on a detached remote client. `Ok(None)`
    /// means the current connection is local.
    pub fn spawn_remote_account_job(
        &self,
        operation: RemoteAccountOperation,
    ) -> io::Result<Option<Receiver<RemoteAccountOutcome>>> {
        let Self::Remote(remote) = self else {
            return Ok(None);
        };
        let rest = remote.rest();
        let (result, completed) = std::sync::mpsc::channel();
        std::thread::Builder::new()
            .name("desktop-account-job".into())
            .spawn(move || {
                let outcome = match operation {
                    RemoteAccountOperation::ChangePassword {
                        current_password,
                        new_password,
                    } => RemoteAccountOutcome::PasswordChanged(
                        rest.change_password(&current_password, &new_password),
                    ),
                    RemoteAccountOperation::ResetPassword {
                        email,
                        new_password,
                    } => RemoteAccountOutcome::PasswordReset(
                        rest.reset_password(&email, &new_password),
                    ),
                };
                let _ = result.send(outcome);
            })?;
        Ok(Some(completed))
    }

    /// Start a remote logout when connected; reports a failed revocation.
    pub fn spawn_remote_logout(&self, on_error: impl FnOnce(String) + Send + 'static) -> bool {
        let Self::Remote(remote) = self else {
            return false;
        };
        let rest = remote.rest();
        std::thread::spawn(move || {
            if let Err(error) = rest.log_out() {
                on_error(error);
            }
        });
        true
    }
}

impl MediaTransport for DesktopApi {
    fn download_video_content(
        &self,
        id: &str,
        bearer: Option<&str>,
    ) -> Result<Vec<u8>, ClientError> {
        match self {
            DesktopApi::Local(server) => {
                server
                    .read_video_for_session(id, bearer)
                    .map_err(|(status, message)| {
                        if status == 404 {
                            ClientError::NotFound(id.to_owned())
                        } else {
                            ClientError::Http(status, message.into())
                        }
                    })
            }
            DesktopApi::Remote(remote) => remote.download_video_content(id, bearer),
        }
    }
}

impl RequestTransport for DesktopApi {
    fn handle(&mut self, request: &ApiRequest) -> ApiResponse {
        match self {
            DesktopApi::Local(server) => server.handle(request),
            DesktopApi::Remote(remote) => remote.handle(request),
        }
    }
}

impl CollabTransport for DesktopApi {
    fn crdt_sync(
        &mut self,
        page_id: &str,
        state_vector: Option<&[u8]>,
    ) -> Result<(Vec<u8>, Vec<u8>), String> {
        match self {
            DesktopApi::Local(server) => server.crdt_sync(page_id, state_vector),
            DesktopApi::Remote(remote) => remote.crdt_sync(page_id, state_vector),
        }
    }

    fn crdt_sync_detailed(
        &mut self,
        page_id: &str,
        state_vector: Option<&[u8]>,
        generation: Option<u64>,
    ) -> Result<crate::server::crdt::CrdtSyncOutcome, String> {
        match self {
            DesktopApi::Local(server) => {
                server.crdt_sync_with_generation(page_id, state_vector, generation)
            }
            DesktopApi::Remote(remote) => {
                remote.crdt_sync_detailed(page_id, state_vector, generation)
            }
        }
    }

    fn apply_crdt_update(
        &mut self,
        page_id: &str,
        update: &[u8],
        actor: &str,
    ) -> Result<Vec<u8>, String> {
        match self {
            DesktopApi::Local(server) => server.apply_crdt_update(page_id, update, actor),
            DesktopApi::Remote(remote) => remote.apply_crdt_update(page_id, update, actor),
        }
    }

    fn apply_crdt_update_detailed(
        &mut self,
        page_id: &str,
        update: &[u8],
        actor: &str,
        generation: Option<u64>,
    ) -> Result<crate::server::crdt::CrdtUpdateOutcome, String> {
        match self {
            DesktopApi::Local(server) => {
                server.apply_crdt_update_with_generation(page_id, update, actor, generation)
            }
            DesktopApi::Remote(remote) => {
                remote.apply_crdt_update_detailed(page_id, update, actor, generation)
            }
        }
    }

    fn subscribe_realtime(&self) -> Option<tokio::sync::broadcast::Receiver<ServerMessage>> {
        match self {
            DesktopApi::Local(server) => server.subscribe_realtime(),
            DesktopApi::Remote(remote) => remote.subscribe_realtime(),
        }
    }

    fn publish_awareness(&mut self, awareness: Awareness) -> Result<(), String> {
        match self {
            DesktopApi::Local(server) => server.publish_awareness(awareness),
            DesktopApi::Remote(remote) => remote.publish_awareness(awareness),
        }
    }
}

/// Derive a collaboration path for a caller-supplied workspace path.
///
/// This keeps `build_*_at` testable and isolated: `workspace.json` becomes
/// `workspace.collab.json`, while production uses `store::collab_path()`.
fn collab_path_for(workspace_path: &Path) -> PathBuf {
    workspace_path.with_extension("collab.json")
}

/// Compose the object graph for the `--serve` loopback API server.
pub fn build_server() -> io::Result<WorkspaceServer> {
    build_server_at_paths(store::data_path(), store::collab_path())
}

/// Compose a server backed by the JSON files derived from `path`.
pub fn build_server_at(path: PathBuf) -> io::Result<WorkspaceServer> {
    let collab_path = collab_path_for(&path);
    build_server_at_paths(path, collab_path)
}

/// Compose a server backed by explicit workspace and collaboration paths.
///
/// A corrupt or unreadable workspace is an error, not a reason to seed and
/// overwrite it.
pub fn build_server_at_paths(
    workspace_path: PathBuf,
    collab_path: PathBuf,
) -> io::Result<WorkspaceServer> {
    let workspace = store::load_or_seed(&workspace_path)?;
    WorkspaceServer::with_paths(workspace, workspace_path, collab_path)
}

/// Compose and run the Axum API server for `--serve`.
///
/// The desktop binary and the server-only binary share this wiring, so the
/// JSON/SQLite choice and the listener startup exist once.
pub fn serve(addr: &str, database: Option<PathBuf>) -> io::Result<()> {
    crate::server::serve_axum(addr, compose_http_server(database)?)
}

pub(crate) fn compose_http_server(database: Option<PathBuf>) -> io::Result<WorkspaceServer> {
    let vars: std::collections::BTreeMap<String, String> = std::env::vars().collect();
    let config = crate::cluster::deployment_from_env(&vars).map_err(invalid_configuration)?;
    let resolved = crate::cluster::resolve_runtime_backend(
        config.as_ref(),
        crate::cluster::RuntimeFeatures::compiled(cfg!(feature = "postgres")),
        database.as_deref(),
        &vars,
    )
    .map_err(invalid_configuration)?;
    let mut server = match resolved.database {
        crate::cluster::RuntimeDatabase::Postgres(url) => {
            #[cfg(feature = "postgres")]
            {
                match config
                    .as_ref()
                    .filter(|config| {
                        config.mode == crate::cluster::DeploymentMode::MultiNodeSelfHosted
                    })
                    .and_then(|config| config.node_id.as_deref())
                {
                    Some(node_id) => build_server_postgres_clustered(
                        &url,
                        node_id,
                        resolved.shared_content_dir.clone(),
                    )?,
                    None => build_server_postgres(&url)?,
                }
            }
            #[cfg(not(feature = "postgres"))]
            {
                let _ = url;
                return Err(io::Error::new(
                    io::ErrorKind::Unsupported,
                    "PostgreSQL adapter is not compiled into this binary",
                ));
            }
        }
        crate::cluster::RuntimeDatabase::Sqlite => {
            let path = database.ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "SQLite backend requires --database",
                )
            })?;
            build_server_sqlite(path)?
        }
        crate::cluster::RuntimeDatabase::JsonFiles => build_server()?,
    };
    configure_redis(&mut server, resolved.redis_url.as_deref(), &vars)?;
    configure_idempotency_cache(&mut server, &vars)?;
    server.validate_readiness()?;
    Ok(server)
}

fn configure_idempotency_cache(
    server: &mut WorkspaceServer,
    vars: &std::collections::BTreeMap<String, String>,
) -> io::Result<()> {
    let parse = |name: &str| -> io::Result<Option<u64>> {
        vars.get(name)
            .map(|value| {
                value.parse::<u64>().map_err(|_| {
                    io::Error::new(
                        io::ErrorKind::InvalidInput,
                        format!("{name} must be a non-negative integer"),
                    )
                })
            })
            .transpose()
    };
    let entries = parse("ION_OF_NOTES_IDEMPOTENCY_CACHE_ENTRIES")?;
    let bytes = parse("ION_OF_NOTES_IDEMPOTENCY_CACHE_BYTES")?;
    let retention = parse("ION_OF_NOTES_IDEMPOTENCY_RETENTION_SECS")?;
    if entries.is_none() && bytes.is_none() && retention.is_none() {
        return Ok(());
    }
    let stats = server.idempotency_cache_stats();
    let entries = entries
        .map(|value| usize::try_from(value).unwrap_or(usize::MAX))
        .unwrap_or(stats.max_entries);
    let bytes = bytes
        .map(|value| usize::try_from(value).unwrap_or(usize::MAX))
        .unwrap_or(stats.max_bytes);
    let retention = std::time::Duration::from_secs(retention.unwrap_or(stats.retention_secs));
    server.configure_idempotency_cache(entries, bytes, retention);
    Ok(())
}

fn invalid_configuration(errors: Vec<crate::cluster::DeploymentError>) -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidInput,
        errors
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join("; "),
    )
}

/// Compose a server backed by PostgreSQL, migrating the JSON documents when the
/// database is empty.
#[cfg(feature = "postgres")]
pub fn build_server_postgres(url: &str) -> io::Result<WorkspaceServer> {
    let (server, _) = build_server_postgres_store(url)?;
    Ok(server)
}

#[cfg(feature = "postgres")]
fn build_server_postgres_store(url: &str) -> io::Result<(WorkspaceServer, store::PostgresStore)> {
    let postgres = store::PostgresStore::open(url)?;
    let server = build_server_for_postgres(&postgres)?;
    Ok((server, postgres))
}

#[cfg(feature = "postgres")]
fn build_server_for_postgres(postgres: &store::PostgresStore) -> io::Result<WorkspaceServer> {
    let workspace_path = store::data_path();
    let collab_path = store::collab_path();
    let shared = Arc::new(postgres.shared_adapters());
    let startup_budget = crate::cluster::PublicationMaintenanceBudget::new(
        crate::cluster::postgres::PUBLICATION_PRUNE_MAINTENANCE_BUDGET,
    )
    .with_time_budget(std::time::Duration::from_secs(1));
    match shared.prune_expired_publications_all_budgeted(startup_budget) {
        Ok(progress) if progress.has_more => {
            tracing::warn!(
                deleted = progress.deleted_rows,
                scanned = progress.scanned_workspaces,
                "publication identity startup sweep budget reached before completion"
            );
        }
        Ok(_) => {}
        Err(error) => {
            tracing::warn!(%error, "expired publication identity startup sweep failed");
        }
    }
    let (workspace, collab) = postgres.initialize_or_load_snapshot(
        || store::load_or_seed(&workspace_path),
        || store::load_collab_or_seed(&collab_path),
    )?;
    seed_owner_account(postgres, &collab, None)?;
    let mut server = WorkspaceServer::with_stores_and_auth(
        workspace,
        collab,
        postgres.clone(),
        postgres.clone(),
        postgres.clone(),
    );
    server.use_cluster_document_store(postgres.clone());
    server.attach_cluster_maintenance(shared);
    Ok(server)
}

/// Compose a multi-node PostgreSQL server with shared cluster coordination.
#[cfg(feature = "postgres")]
pub fn build_server_postgres_clustered(
    url: &str,
    node_id: &str,
    shared_content_dir: Option<PathBuf>,
) -> io::Result<WorkspaceServer> {
    let (mut server, postgres) = build_server_postgres_store(url)?;
    let shared = Arc::new(postgres.shared_adapters());
    let content: Arc<dyn crate::cluster::ContentStore> = match shared_content_dir {
        Some(directory) => Arc::new(crate::cluster::LocalContentStore::new(directory)),
        None => shared.clone(),
    };
    server.attach_cluster(crate::cluster::ClusterWiring::new(
        node_id,
        shared.clone(),
        content,
        shared.clone(),
        shared.clone(),
    ));
    server.attach_cluster_maintenance(shared);
    Ok(server)
}

/// Replace the shared rate limiter with Redis when the resolver selected it.
fn configure_redis(
    server: &mut WorkspaceServer,
    redis_url: Option<&str>,
    vars: &std::collections::BTreeMap<String, String>,
) -> io::Result<()> {
    #[cfg(feature = "redis")]
    if let Some(url) = redis_url {
        let store = store::RedisRateLimitStore::open(url)?;
        let parse_u32 = |name: &str| -> io::Result<Option<u32>> {
            vars.get(name)
                .map(|value| {
                    value.parse::<u32>().map_err(|_| {
                        io::Error::new(
                            io::ErrorKind::InvalidInput,
                            format!("{name} must be a non-negative integer"),
                        )
                    })
                })
                .transpose()
        };
        let parse_u64 = |name: &str| -> io::Result<Option<u64>> {
            vars.get(name)
                .map(|value| {
                    value.parse::<u64>().map_err(|_| {
                        io::Error::new(
                            io::ErrorKind::InvalidInput,
                            format!("{name} must be a non-negative integer"),
                        )
                    })
                })
                .transpose()
        };
        let connection = parse_u32("ION_OF_NOTES_RATE_LIMIT_CONNECTION")?;
        let workspace = parse_u32("ION_OF_NOTES_RATE_LIMIT_WORKSPACE")?;
        let window = parse_u64("ION_OF_NOTES_RATE_LIMIT_WINDOW_SECS")?;
        if connection.is_some() || workspace.is_some() || window.is_some() {
            let connection = connection.unwrap_or(180);
            let workspace = workspace.unwrap_or(connection.saturating_mul(10));
            let window = std::time::Duration::from_secs(window.unwrap_or(60).max(1));
            server.configure_shared_rate_limits(Arc::new(store), connection, workspace, window);
        } else {
            server.use_shared_rate_limits(Arc::new(store));
        }
    }
    let _ = (server, redis_url, vars);
    Ok(())
}

/// Compose a server backed by SQLite, migrating the default JSON documents
/// when the database is empty.
pub fn build_server_sqlite(database: PathBuf) -> io::Result<WorkspaceServer> {
    build_server_sqlite_at(database, store::data_path(), store::collab_path())
}

/// Compose a SQLite server with explicit JSON migration sources.
pub fn build_server_sqlite_at(
    database: PathBuf,
    workspace_path: PathBuf,
    collab_path: PathBuf,
) -> io::Result<WorkspaceServer> {
    build_server_sqlite_at_with_password(database, workspace_path, collab_path, None)
}

/// Compose a SQLite server with an explicit first-run owner password.
pub fn build_server_sqlite_at_with_password(
    database: PathBuf,
    workspace_path: PathBuf,
    collab_path: PathBuf,
    owner_password: Option<&str>,
) -> io::Result<WorkspaceServer> {
    let sqlite = SqliteStore::open(&database)?;
    let workspace = match sqlite.load_workspace()? {
        Some(workspace) => workspace,
        None => {
            let workspace = store::load_or_seed(&workspace_path)?;
            sqlite.persist_workspace(&workspace)?;
            workspace
        }
    };
    let collab = match sqlite.load_collab()? {
        Some(collab) => collab,
        None => {
            let collab = store::load_collab_or_seed(&collab_path)?;
            sqlite.persist_collab(&collab)?;
            collab
        }
    };
    seed_owner_account(&sqlite, &collab, owner_password)?;
    let shared_rate_store = Arc::new(sqlite.clone());
    let snapshot_store = sqlite.clone();
    let mut server = WorkspaceServer::with_stores_and_auth(
        workspace,
        collab,
        sqlite.clone(),
        sqlite.clone(),
        sqlite,
    );
    server.use_snapshot_store(snapshot_store);
    server.use_shared_rate_limits(shared_rate_store);
    Ok(server)
}

fn seed_owner_account<A: AuthStore>(
    store: &A,
    collab: &CollabState,
    explicit_password: Option<&str>,
) -> io::Result<()> {
    let Some(owner) = collab
        .members
        .iter()
        .find(|member| member.role == Role::Owner)
    else {
        return Ok(());
    };
    let email = owner.email.to_lowercase();
    if store.find_account(&email)?.is_some() {
        return Ok(());
    }
    let password = match explicit_password {
        Some(value) => auth::require_owner_password(Some(value.to_string()), false)?,
        None => owner_password()?,
    };
    let password_hash = auth::hash_password(&password).map_err(io::Error::other)?;
    store.upsert_account(&Account {
        id: format!("account-{}", owner.id),
        member_id: owner.id.clone(),
        email,
        password_hash,
        created_at: now_iso(),
    })?;
    if std::env::var_os("ION_OF_NOTES_OWNER_PASSWORD").is_none()
        && std::env::var_os("ION_OF_NOTES_OWNER_PASSWORD_FILE").is_none()
        && explicit_password.is_none()
    {
        eprintln!(
            "warning: seeded the owner account with the development password; set ION_OF_NOTES_OWNER_PASSWORD or ION_OF_NOTES_OWNER_PASSWORD_FILE"
        );
    }
    Ok(())
}

/// Resolve the first-run owner password: explicit environment variable first,
/// then a Docker/Kubernetes secret file. Production mode fails closed; the
/// development default requires `ION_OF_NOTES_ALLOW_DEFAULT_PASSWORD=1`.
fn owner_password() -> io::Result<String> {
    if let Ok(value) = std::env::var("ION_OF_NOTES_OWNER_PASSWORD") {
        return auth::require_owner_password(Some(value), false);
    }
    if let Ok(path) = std::env::var("ION_OF_NOTES_OWNER_PASSWORD_FILE") {
        let value = auth::read_password_file(Path::new(&path))?;
        return auth::require_owner_password(Some(value), false);
    }
    let allow_default = std::env::var("ION_OF_NOTES_ALLOW_DEFAULT_PASSWORD")
        .ok()
        .as_deref()
        == Some("1");
    if allow_default {
        eprintln!(
            "warning: using the development owner password; set ION_OF_NOTES_OWNER_PASSWORD or ION_OF_NOTES_OWNER_PASSWORD_FILE"
        );
    }
    auth::require_owner_password(None, allow_default)
}

/// Compose the object graph for the desktop window.
pub fn build_desktop() -> io::Result<(Client<DesktopApi>, Workspace)> {
    let (client, workspace, _) = build_desktop_catalog()?;
    Ok((client, workspace))
}

/// Compose the desktop client plus the persisted workspace catalog (spec-058).
pub fn build_desktop_catalog() -> io::Result<(
    Client<DesktopApi>,
    Workspace,
    crate::model::WorkspaceCatalog,
)> {
    build_desktop_catalog_sqlite_at(store::desktop_database_path())
}

fn remove_sqlite_database(path: &Path) {
    let _ = std::fs::remove_file(path);
    for suffix in ["-wal", "-shm"] {
        let sidecar = PathBuf::from(format!("{}{suffix}", path.display()));
        let _ = std::fs::remove_file(sidecar);
    }
}

fn sqlite_desktop_server(
    workspace: Workspace,
    collab: CollabState,
    sqlite: SqliteStore,
) -> WorkspaceServer {
    let snapshot_store = sqlite.clone();
    let rate_store = Arc::new(sqlite.clone());
    let mut server = WorkspaceServer::with_stores_and_auth(
        workspace,
        collab,
        sqlite.clone(),
        sqlite,
        NoAuthStore,
    );
    server.use_snapshot_store(snapshot_store);
    server.use_shared_rate_limits(rate_store);
    server
}

/// Compose the default desktop client from SQLite. A missing or empty
/// database is seeded with the neutral demo workspace; no legacy JSON profile
/// migration is performed.
pub fn build_desktop_catalog_sqlite_at(
    database_path: PathBuf,
) -> io::Result<(Client<DesktopApi>, Workspace, WorkspaceCatalog)> {
    let database_existed = database_path.exists();
    let result = (|| -> io::Result<(Client<DesktopApi>, Workspace, WorkspaceCatalog)> {
        let sqlite = SqliteStore::open(&database_path)?;
        if let Some(catalog) = sqlite.load_desktop_catalog()? {
            let active = catalog.active().cloned().ok_or_else(|| {
                io::Error::new(io::ErrorKind::InvalidData, "desktop catalog is empty")
            })?;
            let collab = sqlite.load_collab()?.unwrap_or_else(CollabState::new);
            let server = sqlite_desktop_server(active.clone(), collab, sqlite);
            let mut client = Client::new(DesktopApi::Local(Box::new(server)));
            let workspace = client.workspace().unwrap_or(active);
            return Ok((client, workspace, catalog));
        }
        if sqlite.load_workspace()?.is_some() || sqlite.load_collab()?.is_some() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "desktop database exists without catalog metadata",
            ));
        }
        let workspace = Workspace::seed("ion-of-notes");
        let catalog = WorkspaceCatalog::new(workspace.clone());
        let collab = CollabState::new();
        sqlite.persist_workspace(&workspace)?;
        sqlite.persist_collab(&collab)?;
        sqlite.save_desktop_catalog(&catalog)?;
        let server = sqlite_desktop_server(workspace.clone(), collab, sqlite);
        let mut client = Client::new(DesktopApi::Local(Box::new(server)));
        let active = client.workspace().unwrap_or(workspace);
        Ok((client, active, catalog))
    })();
    match result {
        Ok(value) => Ok(value),
        Err(error) => {
            if !database_existed {
                remove_sqlite_database(&database_path);
            }
            Err(error)
        }
    }
}

/// Compose the desktop client and catalog from explicit paths.
pub fn build_desktop_catalog_at_paths(
    workspace_path: PathBuf,
    collab_path: PathBuf,
) -> io::Result<(
    Client<DesktopApi>,
    Workspace,
    crate::model::WorkspaceCatalog,
)> {
    let catalog_path = workspace_path.with_file_name("workspaces.json");
    let mut catalog = store::load_catalog_or_seed(&catalog_path, &workspace_path)?;
    let selected = catalog
        .active()
        .expect("validated nonempty workspace catalog");
    let active = match store::load(&workspace_path) {
        Ok(durable)
            if durable.settings.id == selected.settings.id
                && durable.version > selected.version =>
        {
            durable
        }
        Ok(_) => selected.clone(),
        Err(error) if error.kind() == io::ErrorKind::NotFound => selected.clone(),
        Err(error) => return Err(error),
    };
    catalog.active_id = active.settings.id.clone();
    catalog.replace(active.clone());
    let mut client = Client::new(DesktopApi::Local(Box::new(WorkspaceServer::with_paths(
        active.clone(),
        workspace_path,
        collab_path,
    )?)));
    let workspace = client.workspace().unwrap_or(active);
    Ok((client, workspace, catalog))
}

/// Compose a remote desktop client over HTTP and WebSocket.
pub fn build_remote_desktop(
    base_url: &str,
    token: &str,
) -> Result<(Client<DesktopApi>, Workspace), String> {
    build_remote_desktop_endpoints(&[base_url.to_string()], token)
}

/// Compose a remote desktop client with ordered failover endpoints (spec 0674).
pub fn build_remote_desktop_endpoints(
    endpoints: &[String],
    token: &str,
) -> Result<(Client<DesktopApi>, Workspace), String> {
    if endpoints.is_empty() {
        return Err("enter at least one server URL".to_string());
    }
    for endpoint in endpoints {
        crate::remote::validate_remote_url(endpoint)?;
    }
    let remote = RemoteApi::connect_endpoints(endpoints, token)?;
    let mut client = Client::with_token(DesktopApi::Remote(remote), token);
    let workspace = client.workspace().map_err(|error| error.to_string())?;
    Ok((client, workspace))
}

/// Compose a desktop client backed by the JSON files derived from `path`.
pub fn build_desktop_at(path: PathBuf) -> io::Result<(Client<DesktopApi>, Workspace)> {
    let collab_path = collab_path_for(&path);
    build_desktop_at_paths(path, collab_path)
}

/// Compose a desktop client backed by explicit workspace and collaboration
/// paths.
pub fn build_desktop_at_paths(
    workspace_path: PathBuf,
    collab_path: PathBuf,
) -> io::Result<(Client<DesktopApi>, Workspace)> {
    let loaded = store::load_or_seed(&workspace_path)?;
    let mut client = Client::new(DesktopApi::Local(Box::new(WorkspaceServer::with_paths(
        loaded.clone(),
        workspace_path,
        collab_path,
    )?)));
    let workspace = client.workspace().unwrap_or(loaded);
    Ok((client, workspace))
}

/// In-memory desktop client used when the durable workspace cannot be read.
///
/// It never writes, so the corrupt or unreadable file stays available for
/// recovery. The window can still open and tell the user what happened.
pub fn fallback_desktop() -> (
    Client<DesktopApi>,
    Workspace,
    crate::model::WorkspaceCatalog,
) {
    let workspace = Workspace::seed("ion-of-notes");
    let catalog = crate::model::WorkspaceCatalog::new(workspace.clone());
    let client = Client::new(DesktopApi::Local(Box::new(WorkspaceServer::new(
        workspace.clone(),
    ))));
    (client, workspace, catalog)
}
