//! Local profile and authenticated connection lifecycle for the desktop.

#[cfg(any(feature = "desktop", feature = "android"))]
use super::build_remote_desktop_endpoints;
use super::{
    Client, DesktopApi, Workspace, build_desktop_catalog_at_paths, build_desktop_catalog_sqlite_at,
    fallback_desktop, io, store,
};
use crate::model::{WorkspaceCatalog, WorkspaceSummary};
#[cfg(any(feature = "desktop", feature = "android"))]
use crate::remote::{self, RemoteSession};
use crate::server::RequestTransport;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};

pub struct DesktopSession {
    workspace_path: PathBuf,
    collab_path: PathBuf,
    sqlite_database: Option<PathBuf>,
}

pub struct LocalSession {
    pub client: Client<DesktopApi>,
    pub workspace: Workspace,
    pub catalog: WorkspaceCatalog,
    pub catalog_path: Option<PathBuf>,
    pub error: Option<io::Error>,
    pub(crate) can_start_new_profile: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DesktopStorageMode {
    Persistent,
    Temporary {
        reason: String,
        can_start_new_profile: bool,
    },
    Remote,
}

impl LocalSession {
    pub fn storage_mode(&self) -> DesktopStorageMode {
        self.error
            .as_ref()
            .map_or(DesktopStorageMode::Persistent, |error| {
                DesktopStorageMode::Temporary {
                    reason: error.to_string(),
                    can_start_new_profile: self.can_start_new_profile,
                }
            })
    }
}

/// Durable target for the desktop workspace catalog.
pub trait CatalogWriter: Send + Sync {
    /// Replace the persisted catalog with `catalog`.
    fn write(&self, path: &Path, catalog: &WorkspaceCatalog) -> io::Result<()>;
}

/// JSON-file catalog writer used outside injected tests.
#[derive(Debug, Default, Clone, Copy)]
pub struct JsonCatalogWriter;

impl CatalogWriter for JsonCatalogWriter {
    fn write(&self, path: &Path, catalog: &WorkspaceCatalog) -> io::Result<()> {
        store::save_catalog(path, catalog)
    }
}

struct SqliteCatalogWriter {
    database: PathBuf,
}

impl CatalogWriter for SqliteCatalogWriter {
    fn write(&self, _path: &Path, catalog: &WorkspaceCatalog) -> io::Result<()> {
        store::SqliteStore::open(&self.database)?.save_desktop_catalog(catalog)
    }
}

fn is_sqlite_catalog_path(path: &Path) -> bool {
    path.extension().and_then(|extension| extension.to_str()) == Some("sqlite3")
}

fn save_catalog_target(path: &Path, catalog: &WorkspaceCatalog) -> io::Result<()> {
    if is_sqlite_catalog_path(path) {
        store::SqliteStore::open(path)?.save_desktop_catalog(catalog)
    } else {
        store::save_catalog(path, catalog)
    }
}

/// Published local workspace catalog and optional durable target.
pub struct DesktopCatalog {
    published: WorkspaceCatalog,
    path: Option<PathBuf>,
    writer: Arc<dyn CatalogWriter>,
    failed: Option<FailedCatalogSave>,
    publication: Option<CatalogPublication>,
}

struct FailedCatalogSave {
    proposed: WorkspaceCatalog,
    message: String,
}

#[derive(Default)]
struct CatalogPublication {
    requests: Option<Sender<CatalogRequest>>,
    in_flight: Option<InFlightPublication>,
    queued: Option<WorkspaceCatalog>,
}

struct CatalogRequest {
    proposed: WorkspaceCatalog,
    reply: Sender<io::Result<()>>,
}

struct InFlightPublication {
    proposed: WorkspaceCatalog,
    reply: Receiver<io::Result<()>>,
}

impl CatalogPublication {
    fn spawn(path: PathBuf, writer: Arc<dyn CatalogWriter>) -> io::Result<Self> {
        let (requests, incoming) = channel::<CatalogRequest>();
        std::thread::Builder::new()
            .name("catalog-publication".into())
            .spawn(move || {
                while let Ok(request) = incoming.recv() {
                    let result = writer.write(&path, &request.proposed);
                    let _ = request.reply.send(result);
                }
            })?;
        Ok(Self {
            requests: Some(requests),
            in_flight: None,
            queued: None,
        })
    }

    fn is_pending(&self) -> bool {
        self.in_flight.is_some() || self.queued.is_some()
    }
}

impl DesktopCatalog {
    pub fn new(published: WorkspaceCatalog, path: Option<PathBuf>) -> Self {
        let writer: Arc<dyn CatalogWriter> = match &path {
            Some(path) if is_sqlite_catalog_path(path) => Arc::new(SqliteCatalogWriter {
                database: path.clone(),
            }),
            _ => Arc::new(JsonCatalogWriter),
        };
        Self::with_writer(published, path, writer)
    }

    /// Create a catalog that writes through an injected persistence adapter.
    pub fn with_writer(
        published: WorkspaceCatalog,
        path: Option<PathBuf>,
        writer: Arc<dyn CatalogWriter>,
    ) -> Self {
        Self {
            published,
            path,
            writer,
            failed: None,
            publication: None,
        }
    }

    pub fn active(&self) -> Option<&Workspace> {
        self.published.active()
    }

    pub fn summaries(&self) -> Vec<WorkspaceSummary> {
        self.published.summaries()
    }

    pub fn with_active(&self, workspace: &Workspace) -> WorkspaceCatalog {
        let mut proposed = self.published.clone();
        proposed.active_id.clone_from(&workspace.settings.id);
        proposed.replace(workspace.clone());
        proposed
    }

    /// Queue the active workspace for publication without waiting for storage.
    pub fn submit_active(&mut self, workspace: &Workspace) {
        let proposed = self.with_active(workspace);
        self.submit(proposed);
    }

    /// Publish the active workspace and wait for its durable result.
    ///
    /// This is for worker-thread operations such as imports and transitions;
    /// UI frames use [`Self::submit_active`] and [`Self::poll_publication`].
    pub fn persist_active(&mut self, workspace: &Workspace) -> io::Result<()> {
        let proposed = self.with_active(workspace);
        self.publish_blocking(proposed)
    }

    pub fn save_error(&self) -> Option<&str> {
        self.failed.as_ref().map(|failed| failed.message.as_str())
    }

    /// Whether a queued or in-flight catalog publication is still pending.
    pub fn has_pending_publication(&self) -> bool {
        self.publication
            .as_ref()
            .is_some_and(CatalogPublication::is_pending)
    }

    /// Collect a completed publication and start the next queued proposal.
    pub fn poll_publication(&mut self) {
        let completed = self.publication.as_ref().and_then(|publication| {
            let in_flight = publication.in_flight.as_ref()?;
            match in_flight.reply.try_recv() {
                Ok(result) => Some((in_flight.proposed.clone(), result)),
                Err(TryRecvError::Empty) => None,
                Err(TryRecvError::Disconnected) => Some((
                    in_flight.proposed.clone(),
                    Err(io::Error::other("the catalog publication worker stopped")),
                )),
            }
        });
        if let Some((written, result)) = completed {
            if let Some(publication) = &mut self.publication {
                publication.in_flight = None;
            }
            self.finish_publication(written, result);
        }
        self.dispatch_next();
    }

    /// Queue a retry of the last failed proposal without waiting for storage.
    pub fn submit_retry(&mut self) {
        if let Some(failed) = self.failed.take() {
            self.submit(failed.proposed);
        }
    }

    /// Retry the most recent accepted workspace without reading editor state.
    pub fn retry(&mut self) -> io::Result<()> {
        match self.failed.take() {
            Some(failed) => self.publish_blocking(failed.proposed),
            None => {
                self.wait_until_idle();
                match &self.failed {
                    Some(failed) => Err(io::Error::other(failed.message.clone())),
                    None => Ok(()),
                }
            }
        }
    }

    fn submit(&mut self, proposed: WorkspaceCatalog) {
        let Some(path) = self.path.clone() else {
            self.published = proposed;
            self.failed = None;
            return;
        };
        if self.publication.is_none() {
            match CatalogPublication::spawn(path, Arc::clone(&self.writer)) {
                Ok(publication) => self.publication = Some(publication),
                Err(error) => {
                    self.failed = Some(FailedCatalogSave {
                        proposed,
                        message: error.to_string(),
                    });
                    return;
                }
            }
        }
        self.failed = None;
        if let Some(publication) = &mut self.publication {
            publication.queued = Some(proposed);
        }
        self.dispatch_next();
    }

    fn publish_blocking(&mut self, proposed: WorkspaceCatalog) -> io::Result<()> {
        self.submit(proposed.clone());
        self.wait_until_idle();
        match &self.failed {
            Some(failed) if failed.proposed == proposed => {
                Err(io::Error::other(failed.message.clone()))
            }
            _ => Ok(()),
        }
    }

    fn dispatch_next(&mut self) {
        let failed = {
            let Some(publication) = &mut self.publication else {
                return;
            };
            if publication.in_flight.is_some() {
                return;
            }
            let Some(proposed) = publication.queued.take() else {
                return;
            };
            let (reply, result) = channel();
            let request = CatalogRequest {
                proposed: proposed.clone(),
                reply,
            };
            let sent = publication
                .requests
                .as_ref()
                .is_some_and(|requests| requests.send(request).is_ok());
            if sent {
                publication.in_flight = Some(InFlightPublication {
                    proposed,
                    reply: result,
                });
                None
            } else {
                Some(proposed)
            }
        };
        if let Some(proposed) = failed {
            self.publication = None;
            self.failed = Some(FailedCatalogSave {
                proposed,
                message: "the catalog publication worker stopped".into(),
            });
        }
    }

    fn wait_until_idle(&mut self) {
        loop {
            self.dispatch_next();
            let completed = {
                let Some(publication) = &self.publication else {
                    return;
                };
                let Some(in_flight) = &publication.in_flight else {
                    if publication.queued.is_none() {
                        return;
                    }
                    continue;
                };
                match in_flight.reply.recv() {
                    Ok(result) => Some((in_flight.proposed.clone(), result)),
                    Err(_) => Some((
                        in_flight.proposed.clone(),
                        Err(io::Error::other("the catalog publication worker stopped")),
                    )),
                }
            };
            if let Some((written, result)) = completed {
                if let Some(publication) = &mut self.publication {
                    publication.in_flight = None;
                }
                self.finish_publication(written, result);
            }
        }
    }

    fn finish_publication(&mut self, written: WorkspaceCatalog, result: io::Result<()>) {
        match result {
            Ok(()) => {
                self.published = written;
                self.failed = None;
            }
            Err(error) => {
                self.failed = Some(FailedCatalogSave {
                    proposed: written,
                    message: error.to_string(),
                });
            }
        }
    }

    #[cfg(any(feature = "desktop", feature = "android"))]
    pub(crate) fn checkpoint(&mut self, candidate: Option<Workspace>) -> io::Result<()> {
        match candidate {
            Some(workspace) => self.persist_active(&workspace),
            None => self.retry(),
        }
    }

    #[cfg(any(feature = "desktop", feature = "android"))]
    pub(crate) fn transition(
        &mut self,
        client: &mut Client<DesktopApi>,
        proposed: WorkspaceCatalog,
    ) -> io::Result<Workspace> {
        let DesktopApi::Local(server) = client.api() else {
            return Err(io::Error::other(
                "cannot change the local catalog from a remote session",
            ));
        };
        server.flush_persistence()?;
        self.retry()?;
        transition_local_workspace(client, &mut self.published, proposed, self.path.as_deref())
    }
}

/// The active client and catalog owned together by the desktop session.
pub struct DesktopSessionHandles {
    pub client: Client<DesktopApi>,
    pub catalog: DesktopCatalog,
}

/// Exclusive ownership state of the desktop session handles.
///
/// A workspace operation removes the handles from the desktop instead of
/// replacing them with temporary placeholders. The compiler and the explicit
/// state make calls that require an available session fail at one boundary.
pub enum SessionOwnership {
    Available(Box<DesktopSessionHandles>),
    InOperation,
    Recovery,
}

impl SessionOwnership {
    pub fn available(&self) -> Option<&DesktopSessionHandles> {
        match self {
            Self::Available(handles) => Some(handles.as_ref()),
            Self::InOperation | Self::Recovery => None,
        }
    }

    fn available_mut(&mut self) -> Option<&mut DesktopSessionHandles> {
        match self {
            Self::Available(handles) => Some(handles.as_mut()),
            Self::InOperation | Self::Recovery => None,
        }
    }

    pub fn client(&self) -> &Client<DesktopApi> {
        &self
            .available()
            .expect("desktop client is unavailable while a workspace operation owns it")
            .client
    }

    pub fn client_mut(&mut self) -> &mut Client<DesktopApi> {
        &mut self
            .available_mut()
            .expect("desktop client is unavailable while a workspace operation owns it")
            .client
    }

    pub fn catalog(&self) -> &DesktopCatalog {
        &self
            .available()
            .expect("desktop catalog is unavailable while a workspace operation owns it")
            .catalog
    }

    pub fn catalog_mut(&mut self) -> &mut DesktopCatalog {
        &mut self
            .available_mut()
            .expect("desktop catalog is unavailable while a workspace operation owns it")
            .catalog
    }

    #[cfg(any(feature = "desktop", feature = "android"))]
    fn take(&mut self) -> Option<DesktopSessionHandles> {
        let current = std::mem::replace(self, Self::InOperation);
        match current {
            Self::Available(handles) => Some(*handles),
            other => {
                *self = other;
                None
            }
        }
    }

    #[cfg(any(feature = "desktop", feature = "android"))]
    pub(crate) fn install(&mut self, handles: DesktopSessionHandles) {
        *self = Self::Available(Box::new(handles));
    }

    #[cfg(any(feature = "desktop", feature = "android"))]
    pub(crate) fn mark_recovery(&mut self) {
        *self = Self::Recovery;
    }
}

#[cfg(any(feature = "desktop", feature = "android"))]
pub(crate) type WorkspaceCompletion<T> = (DesktopSessionHandles, Result<T, String>);

/// Give a workspace operation exclusive use of the client and catalog off the
/// desktop thread. The caller must suspend use of both until completion.
#[cfg(any(feature = "desktop", feature = "android"))]
pub(crate) fn start_workspace_operation<T: Send + 'static>(
    session: &mut SessionOwnership,
    operation: impl FnOnce(&mut Client<DesktopApi>, &mut DesktopCatalog) -> Result<T, String>
    + Send
    + 'static,
) -> io::Result<std::sync::mpsc::Receiver<WorkspaceCompletion<T>>> {
    let Some(handles) = session.take() else {
        return Err(io::Error::other(
            "a workspace operation already owns the desktop session",
        ));
    };
    let (start, work) = std::sync::mpsc::channel::<DesktopSessionHandles>();
    let (complete, result) = std::sync::mpsc::channel();
    let spawned = std::thread::Builder::new()
        .name("workspace-operation".into())
        .spawn(move || {
            if let Ok(mut handles) = work.recv() {
                let outcome = operation(&mut handles.client, &mut handles.catalog);
                let _ = complete.send((handles, outcome));
            }
        });
    if let Err(error) = spawned {
        session.install(handles);
        return Err(error);
    }
    if let Err(error) = start.send(handles) {
        session.install(error.0);
        return Err(io::Error::other("the workspace operation worker stopped"));
    }
    Ok(result)
}

#[cfg(any(feature = "desktop", feature = "android"))]
pub(crate) struct ServerConnection {
    pub client: Client<DesktopApi>,
    pub workspace: Workspace,
    pub url: String,
    /// Ordered configured endpoints, active node first when failover applied
    /// only for `url`; this keeps the user's configured priority list intact
    /// for display and persistence (spec 0674).
    pub configured_urls: Vec<String>,
    pub navigation_scope: Option<String>,
    pub remembered_warning: Option<io::Error>,
    remember: Option<RemoteSession>,
}

impl Default for DesktopSession {
    fn default() -> Self {
        Self::new_sqlite(
            store::data_path(),
            store::collab_path(),
            store::desktop_database_path(),
        )
    }
}

impl DesktopSession {
    /// JSON profile session used by explicit-path callers and compatibility
    /// tests. Production defaults use [`Self::default`] (SQLite).
    pub fn new(workspace_path: PathBuf, collab_path: PathBuf) -> Self {
        Self {
            workspace_path,
            collab_path,
            sqlite_database: None,
        }
    }

    /// SQLite desktop profile session with the default local database.
    pub fn new_sqlite(
        workspace_path: PathBuf,
        collab_path: PathBuf,
        database_path: PathBuf,
    ) -> Self {
        Self {
            workspace_path,
            collab_path,
            sqlite_database: Some(database_path),
        }
    }

    fn recovery_database(&self) -> Option<PathBuf> {
        let database = self.sqlite_database.as_ref()?;
        Some(
            database
                .with_file_name("recovered-local")
                .join(database.file_name()?),
        )
    }

    /// Open a separate durable profile after SQLite rejects the original.
    /// The original database and upload directory remain available for restore.
    pub fn start_new_local_profile(&self) -> io::Result<LocalSession> {
        let current = self.open_local();
        let Some(error) = current.error else {
            return Ok(current);
        };
        let Some(recovery) = self
            .recovery_database()
            .filter(|_| current.can_start_new_profile)
        else {
            return Err(error);
        };
        let stage = crate::ops::OwnedDirectory::staging_for(&recovery)?;
        let staged_database = stage.path.join("profile.sqlite3");
        drop(build_desktop_catalog_sqlite_at(staged_database.clone())?);
        std::fs::File::open(&staged_database)?.sync_all()?;
        match std::fs::hard_link(&staged_database, &recovery) {
            Ok(()) => {
                let profile = recovery.parent().expect("recovery directory");
                crate::ops::sync_directory(profile)?;
                if let Some(parent) = profile.parent().filter(|path| !path.as_os_str().is_empty()) {
                    crate::ops::sync_directory(parent)?;
                }
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
        let recovered = self.open_local();
        match recovered.error {
            Some(error) => Err(error),
            None => Ok(recovered),
        }
    }

    pub fn open_local(&self) -> LocalSession {
        let recovery = self.recovery_database().filter(|path| {
            !std::fs::symlink_metadata(path)
                .is_err_and(|error| error.kind() == io::ErrorKind::NotFound)
        });
        let using_recovery = recovery.is_some();
        let database = recovery.as_ref().or(self.sqlite_database.as_ref());
        let loaded = if let Some(database) = database {
            build_desktop_catalog_sqlite_at(database.clone()).map(
                |(mut client, workspace, catalog)| {
                    if using_recovery && let DesktopApi::Local(server) = client.api_mut() {
                        server.use_uploads_dir(database.with_file_name("uploads"));
                    }
                    (client, workspace, catalog, Some(database.clone()))
                },
            )
        } else {
            build_desktop_catalog_at_paths(self.workspace_path.clone(), self.collab_path.clone())
                .map(|(client, workspace, catalog)| {
                    (
                        client,
                        workspace,
                        catalog,
                        Some(self.workspace_path.with_file_name("workspaces.json")),
                    )
                })
        };
        let (mut client, workspace, catalog, catalog_path, error) = match loaded {
            Ok((client, workspace, catalog, catalog_path)) => {
                (client, workspace, catalog, catalog_path, None)
            }
            Err(error) => {
                let (client, workspace, catalog) = fallback_desktop();
                (client, workspace, catalog, None, Some(error))
            }
        };
        if error.is_none() {
            Self::prepare(&mut client);
        }
        let can_start_new_profile = !using_recovery
            && database.is_some()
            && error
                .as_ref()
                .is_some_and(|error| error.kind() == io::ErrorKind::InvalidData);
        LocalSession {
            client,
            workspace,
            catalog,
            catalog_path,
            error,
            can_start_new_profile,
        }
    }

    #[cfg(any(feature = "desktop", feature = "android"))]
    pub(crate) fn is_new_profile(&self) -> bool {
        let mut paths = vec![
            self.workspace_path.clone(),
            self.collab_path.clone(),
            self.workspace_path.with_file_name("workspaces.json"),
        ];
        if let Some(database) = &self.sqlite_database {
            paths.push(database.clone());
        }
        paths.extend(self.recovery_database());
        paths.iter().all(|path| {
            std::fs::symlink_metadata(path)
                .is_err_and(|error| error.kind() == io::ErrorKind::NotFound)
        })
    }

    /// Write a portable recovery copy to a new file without replacing a profile.
    pub fn export_recovery_copy(
        &self,
        workspace: &Workspace,
        destination: &Path,
    ) -> io::Result<()> {
        use std::io::Write;
        let bytes = serde_json::to_vec_pretty(workspace).map_err(io::Error::other)?;
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(destination)?;
        let result = file.write_all(&bytes).and_then(|()| file.sync_all());
        drop(file);
        if result.is_err() {
            let _ = std::fs::remove_file(destination);
        }
        result
    }

    pub(crate) fn prepare(client: &mut Client<DesktopApi>) {
        if let DesktopApi::Local(server) = client.api_mut() {
            server.enable_async_persistence();
        }
    }

    /// Submit an editor snapshot to the active local profile's writer.
    ///
    /// A returned revision is admitted. The persistence barrier confirms
    /// whether that revision reached storage.
    #[cfg(any(feature = "desktop", feature = "android"))]
    pub fn submit_workspace_snapshot(
        client: &mut Client<DesktopApi>,
        workspace: Workspace,
    ) -> io::Result<Workspace> {
        let DesktopApi::Local(server) = client.api_mut() else {
            return Err(io::Error::other(
                "workspace snapshot requires a local session",
            ));
        };
        if server.workspace.settings.id != workspace.settings.id {
            return Err(io::Error::other(
                "workspace snapshot requires the active workspace",
            ));
        }
        server.submit_workspace_snapshot(workspace)
    }

    /// Submit an explicit snapshot with source workspace id and revision.
    #[cfg(any(feature = "desktop", feature = "android"))]
    pub fn submit_workspace_snapshot_submission(
        client: &mut Client<DesktopApi>,
        submission: crate::server::WorkspaceSnapshotSubmission,
    ) -> io::Result<Workspace> {
        let DesktopApi::Local(server) = client.api_mut() else {
            return Err(io::Error::other(
                "workspace snapshot requires a local session",
            ));
        };
        server.submit_workspace_snapshot_submission(submission)
    }

    #[cfg(any(feature = "desktop", feature = "android"))]
    pub(crate) fn connect(
        endpoints: Vec<String>,
        email: String,
        password: Option<String>,
        token: Option<String>,
        remembered: Option<RemoteSession>,
        remembered_warning: Option<io::Error>,
    ) -> Result<ServerConnection, String> {
        let (configured, attempts) = match &remembered {
            Some(session) => {
                let configured = session.configured_urls();
                let attempts = if token.is_some() {
                    session.attempt_order()
                } else {
                    endpoints.clone()
                };
                (configured, attempts)
            }
            None => (endpoints.clone(), endpoints),
        };
        if configured.is_empty() || attempts.is_empty() {
            return Err("enter at least one server URL".to_string());
        }
        let (token, remember_template, mut client_attempts) = match token {
            Some(token) => {
                let remember = remembered.map(|mut session| {
                    session.token = token.clone();
                    session.email = email.clone();
                    session
                });
                (token, remember, attempts)
            }
            None => {
                let password = password.unwrap_or_default();
                let (session, active_url) = remote::login_endpoints(&attempts, &email, &password)?;
                let mut ordered = vec![active_url.clone()];
                for endpoint in &attempts {
                    if endpoint != &active_url {
                        ordered.push(endpoint.clone());
                    }
                }
                let remember = RemoteSession {
                    base_url: configured[0].clone(),
                    email: email.clone(),
                    token: session.token.clone(),
                    failover_urls: configured.iter().skip(1).cloned().collect(),
                    last_good_url: Some(active_url),
                };
                (session.token, Some(remember), ordered)
            }
        };
        let (mut client, workspace) = build_remote_desktop_endpoints(&client_attempts, &token)?;
        let active_url = client
            .api()
            .active_remote_url()
            .unwrap_or_else(|| client_attempts.remove(0));
        let remember = remember_template.map(|mut session| {
            session.last_good_url = Some(active_url.clone());
            session
        });
        let navigation_scope = url::Url::parse(active_url.trim())
            .ok()
            .and_then(|endpoint| {
                let profile = client.account_profile().ok()?;
                Some(format!(
                    "remote:{}:{}",
                    endpoint.origin().ascii_serialization(),
                    profile.user_id
                ))
            });
        Ok(ServerConnection {
            client,
            workspace,
            url: active_url,
            configured_urls: configured,
            navigation_scope,
            remembered_warning,
            remember,
        })
    }

    #[cfg(any(feature = "desktop", feature = "android"))]
    pub(crate) fn read_remembered(&self, url: &str) -> io::Result<Option<RemoteSession>> {
        remote::load_session_with_store_checked(
            &self.session_path(),
            url,
            &crate::credential_store::SystemCredentialStore::new(),
        )
    }

    #[cfg(any(feature = "desktop", feature = "android"))]
    pub(crate) fn startup_session(&self) -> io::Result<Option<remote::RememberedSession>> {
        remote::load_remembered_session(
            &self.session_path(),
            None,
            &crate::credential_store::SystemCredentialStore::new(),
        )
    }

    #[cfg(any(feature = "desktop", feature = "android"))]
    pub(crate) fn remember(&self, connection: &ServerConnection) -> io::Result<()> {
        match &connection.remember {
            Some(session) => remote::save_session_with_store(
                &self.session_path(),
                session,
                &crate::credential_store::SystemCredentialStore::new(),
            ),
            None => Ok(()),
        }
    }

    #[cfg(any(feature = "desktop", feature = "android"))]
    pub(crate) fn forget(&self) -> io::Result<()> {
        let store = crate::credential_store::SystemCredentialStore::new();
        let path = self.session_path();
        match remote::read_saved_session_at(&path) {
            Ok(Some(metadata)) => remote::clear_session_with_store(&path, &metadata, &store),
            Ok(None) => Ok(()),
            Err(error) => remote::clear_session_at(&path).and(Err(error)),
        }
    }

    #[cfg(any(feature = "desktop", feature = "android"))]
    fn session_path(&self) -> PathBuf {
        self.workspace_path.with_file_name("remote-session.json")
    }

    #[cfg(any(feature = "desktop", feature = "android"))]
    pub(crate) fn media_staging_root(&self) -> PathBuf {
        self.workspace_path.with_file_name("media-staging")
    }

    #[cfg(any(feature = "desktop", feature = "android"))]
    pub(crate) fn start_media_cleanup(&self) {
        let root = self.media_staging_root();
        let result = std::thread::Builder::new()
            .name("media-cleanup".into())
            .spawn(move || {
                if let Err(error) =
                    super::media_staging::MediaStaging::sweep(&root, std::time::SystemTime::now())
                {
                    tracing::warn!(kind = ?error.kind(), "private media cleanup failed");
                }
            });
        if let Err(error) = result {
            tracing::warn!(kind = ?error.kind(), "could not start private media cleanup");
        }
    }
}

/// Change the local server workspace and publish the selected catalog only after
/// both writes succeed. A catalog failure restores the previous workspace.
pub fn transition_local_workspace<A: RequestTransport>(
    client: &mut Client<A>,
    catalog: &mut crate::model::WorkspaceCatalog,
    mut proposed: crate::model::WorkspaceCatalog,
    catalog_path: Option<&Path>,
) -> io::Result<Workspace> {
    let target = proposed
        .active()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "workspace catalog is empty"))?;
    let previous = client.workspace().map_err(io::Error::other)?;
    if let Some(path) = catalog_path
        && target.settings.id != previous.settings.id
    {
        let mut checkpoint = catalog.clone();
        checkpoint.active_id.clone_from(&previous.settings.id);
        checkpoint.replace(previous.clone());
        save_catalog_target(path, &checkpoint)?;
        *catalog = checkpoint;
    }

    let changed = target != &previous;
    let accepted = if changed {
        match client.replace_workspace(target) {
            Ok(accepted) => accepted,
            Err(error) => {
                let result = client.workspace().and_then(|current| {
                    if current == previous {
                        return Ok(());
                    }
                    client.replace_workspace(&previous).map(drop)
                });
                return Err(workspace_transition_error(error, result));
            }
        }
    } else {
        previous.clone()
    };
    proposed.active_id = accepted.settings.id.clone();
    proposed.replace(accepted.clone());
    if accepted.settings.id != previous.settings.id
        && proposed
            .workspaces
            .iter()
            .any(|workspace| workspace.settings.id == previous.settings.id)
    {
        proposed.replace(previous.clone());
    }

    if let Some(path) = catalog_path
        && let Err(error) = save_catalog_target(path, &proposed)
    {
        let rollback = if changed {
            client.replace_workspace(&previous).map(drop)
        } else {
            Ok(())
        };
        return Err(workspace_transition_error(error, rollback));
    }
    *catalog = proposed;
    Ok(accepted)
}

fn workspace_transition_error(
    error: impl Into<Box<dyn std::error::Error + Send + Sync>>,
    rollback: Result<(), crate::client::ClientError>,
) -> io::Error {
    let error = error.into();
    match rollback {
        Ok(()) => io::Error::other(error),
        Err(rollback) => io::Error::other(format!(
            "{error}; restoring the previous workspace failed: {rollback}"
        )),
    }
}
