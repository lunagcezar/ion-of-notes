//! Local profile and authenticated connection lifecycle for the desktop.

#[cfg(feature = "desktop")]
use super::build_remote_desktop;
use super::{
    Client, DesktopApi, Workspace, build_desktop_catalog_at_paths, fallback_desktop, io, store,
};
use crate::model::{WorkspaceCatalog, WorkspaceSummary};
#[cfg(feature = "desktop")]
use crate::remote::{self, RemoteSession};
use crate::server::RequestTransport;
use std::path::{Path, PathBuf};

pub struct DesktopSession {
    workspace_path: PathBuf,
    collab_path: PathBuf,
}

pub struct LocalSession {
    pub client: Client<DesktopApi>,
    pub workspace: Workspace,
    pub catalog: WorkspaceCatalog,
    pub catalog_path: Option<PathBuf>,
    pub error: Option<io::Error>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DesktopStorageMode {
    Persistent,
    Temporary { reason: String },
    Remote,
}

impl LocalSession {
    pub fn storage_mode(&self) -> DesktopStorageMode {
        self.error
            .as_ref()
            .map_or(DesktopStorageMode::Persistent, |error| {
                DesktopStorageMode::Temporary {
                    reason: error.to_string(),
                }
            })
    }
}

/// Published local workspace catalog and optional durable target.
pub struct DesktopCatalog {
    published: WorkspaceCatalog,
    path: Option<PathBuf>,
    failed: Option<FailedCatalogSave>,
}

struct FailedCatalogSave {
    proposed: WorkspaceCatalog,
    message: String,
}

impl DesktopCatalog {
    pub fn new(published: WorkspaceCatalog, path: Option<PathBuf>) -> Self {
        Self {
            published,
            path,
            failed: None,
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

    pub fn persist_active(&mut self, workspace: &Workspace) -> io::Result<()> {
        self.publish(self.with_active(workspace))
    }

    pub fn save_error(&self) -> Option<&str> {
        self.failed.as_ref().map(|failed| failed.message.as_str())
    }

    /// Retry the most recent accepted workspace without reading editor state.
    pub fn retry(&mut self) -> io::Result<()> {
        match self.failed.take() {
            Some(failed) => self.publish(failed.proposed),
            None => Ok(()),
        }
    }

    fn publish(&mut self, proposed: WorkspaceCatalog) -> io::Result<()> {
        if let Some(path) = &self.path
            && let Err(error) = store::save_catalog(path, &proposed)
        {
            self.failed = Some(FailedCatalogSave {
                proposed,
                message: error.to_string(),
            });
            return Err(error);
        }
        self.published = proposed;
        self.failed = None;
        Ok(())
    }

    #[cfg(feature = "desktop")]
    pub(crate) fn checkpoint(&mut self, candidate: Option<Workspace>) -> io::Result<()> {
        match candidate {
            Some(workspace) => self.persist_active(&workspace),
            None => self.retry(),
        }
    }

    #[cfg(feature = "desktop")]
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

#[cfg(feature = "desktop")]
type WorkspaceHandles = (Client<DesktopApi>, DesktopCatalog);

#[cfg(feature = "desktop")]
pub(crate) type WorkspaceCompletion<T> = (Client<DesktopApi>, DesktopCatalog, Result<T, String>);

/// Give a workspace operation exclusive use of the client and catalog off the
/// desktop thread. The caller must suspend use of both until completion.
#[cfg(feature = "desktop")]
pub(crate) fn start_workspace_operation<T: Send + 'static>(
    client: &mut Client<DesktopApi>,
    catalog: &mut DesktopCatalog,
    operation: impl FnOnce(&mut Client<DesktopApi>, &mut DesktopCatalog) -> Result<T, String>
    + Send
    + 'static,
) -> io::Result<std::sync::mpsc::Receiver<WorkspaceCompletion<T>>> {
    let (start, work) = std::sync::mpsc::channel::<WorkspaceHandles>();
    let (complete, result) = std::sync::mpsc::channel();
    std::thread::Builder::new()
        .name("workspace-operation".into())
        .spawn(move || {
            if let Ok((mut client, mut catalog)) = work.recv() {
                let outcome = operation(&mut client, &mut catalog);
                let _ = complete.send((client, catalog, outcome));
            }
        })?;

    let workspace = Workspace::new("");
    let placeholder = Client::new(DesktopApi::Local(Box::new(
        crate::server::WorkspaceServer::new(workspace.clone()),
    )));
    let handles = (
        std::mem::replace(client, placeholder),
        std::mem::replace(
            catalog,
            DesktopCatalog::new(WorkspaceCatalog::new(workspace), None),
        ),
    );
    if let Err(error) = start.send(handles) {
        (*client, *catalog) = error.0;
        return Err(io::Error::other("the workspace operation worker stopped"));
    }
    Ok(result)
}

#[cfg(feature = "desktop")]
pub(crate) struct ServerConnection {
    pub client: Client<DesktopApi>,
    pub workspace: Workspace,
    pub url: String,
    remember: Option<RemoteSession>,
}

impl Default for DesktopSession {
    fn default() -> Self {
        Self::new(store::data_path(), store::collab_path())
    }
}

impl DesktopSession {
    pub fn new(workspace_path: PathBuf, collab_path: PathBuf) -> Self {
        Self {
            workspace_path,
            collab_path,
        }
    }

    pub fn open_local(&self) -> LocalSession {
        let (mut client, workspace, catalog, catalog_path, error) =
            match build_desktop_catalog_at_paths(
                self.workspace_path.clone(),
                self.collab_path.clone(),
            ) {
                Ok((client, workspace, catalog)) => (
                    client,
                    workspace,
                    catalog,
                    Some(self.workspace_path.with_file_name("workspaces.json")),
                    None,
                ),
                Err(error) => {
                    let (client, workspace, catalog) = fallback_desktop();
                    (client, workspace, catalog, None, Some(error))
                }
            };
        if error.is_none() {
            Self::prepare(&mut client);
        }
        LocalSession {
            client,
            workspace,
            catalog,
            catalog_path,
            error,
        }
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
    #[cfg(feature = "desktop")]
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

    #[cfg(feature = "desktop")]
    pub(crate) fn connect(
        url: String,
        email: String,
        password: Option<String>,
        token: Option<String>,
    ) -> Result<ServerConnection, String> {
        let (token, remember) = match token {
            Some(token) => (token, false),
            None => {
                let password = password.unwrap_or_default();
                (remote::login(&url, &email, &password)?.token, true)
            }
        };
        let (client, workspace) = build_remote_desktop(&url, &token)?;
        let remember = remember.then(|| RemoteSession {
            base_url: url.clone(),
            email,
            token,
        });
        Ok(ServerConnection {
            client,
            workspace,
            url,
            remember,
        })
    }

    #[cfg(feature = "desktop")]
    pub(crate) fn read_remembered(&self, url: &str) -> io::Result<Option<RemoteSession>> {
        remote::read_session_at(&self.session_path(), url)
    }

    #[cfg(feature = "desktop")]
    pub(crate) fn remember(&self, connection: &ServerConnection) -> io::Result<()> {
        match &connection.remember {
            Some(session) => remote::save_session_at(&self.session_path(), session),
            None => Ok(()),
        }
    }

    #[cfg(feature = "desktop")]
    pub(crate) fn forget(&self) -> io::Result<()> {
        remote::clear_session_at(&self.session_path())
    }

    #[cfg(feature = "desktop")]
    fn session_path(&self) -> PathBuf {
        self.workspace_path.with_file_name("remote-session.json")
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
        store::save_catalog(path, &checkpoint)?;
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
        && let Err(error) = store::save_catalog(path, &proposed)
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
