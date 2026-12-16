//! Local profile and authenticated connection lifecycle for the desktop.

#[cfg(feature = "desktop")]
use super::build_remote_desktop;
use super::{
    Client, DesktopApi, Workspace, build_desktop_catalog_at_paths, fallback_desktop, io, store,
};
use crate::model::WorkspaceCatalog;
#[cfg(feature = "desktop")]
use crate::remote::{self, RemoteSession};
use std::path::PathBuf;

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
        Self::prepare(&mut client);
        LocalSession {
            client,
            workspace,
            catalog,
            catalog_path,
            error,
        }
    }

    pub(crate) fn prepare(client: &mut Client<DesktopApi>) {
        if let DesktopApi::Local(server) = client.api_mut() {
            server.enable_async_persistence();
        }
    }

    #[cfg(feature = "desktop")]
    pub(crate) fn flush_local(client: &Client<DesktopApi>) -> io::Result<()> {
        if let DesktopApi::Local(server) = client.api() {
            server.flush_persistence()?;
        }
        Ok(())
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
