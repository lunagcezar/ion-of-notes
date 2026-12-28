//! Prepare workspace operations and apply their acknowledged results.

use std::sync::mpsc::Receiver;

use crate::app::{
    DesktopApi,
    desktop_session::{
        DesktopCatalog, DesktopStorageMode, LocalSession, WorkspaceCompletion,
        start_workspace_operation,
    },
};
use crate::client::Client;
use crate::model::{Page, Workspace};
use uuid::Uuid;

use super::media_operation::{VideoOperation, VideoOutcome};
use super::{app::IonOfNotesApp, imports::write_import};

pub(super) enum WorkspaceOperation {
    Import(Vec<Page>),
    Catalog(CatalogChange),
    Video(VideoOperation),
}

#[derive(Clone)]
pub(super) enum CatalogChange {
    Select(String),
    Create {
        name: String,
        icon: String,
        asset: Option<crate::model::ImageAsset>,
    },
    Rename {
        name: String,
        icon: String,
        asset: Option<crate::model::ImageAsset>,
    },
    Delete(String),
}

pub(super) enum WorkspaceOutcome {
    Imported(Vec<Page>),
    CatalogChanged(Box<Workspace>),
    CatalogRecovery(Box<LocalSession>),
    Video(VideoOutcome),
}

impl WorkspaceOperation {
    pub(super) fn waiting_label(&self) -> &'static str {
        match self {
            Self::Import(_) => "Saving before importing…",
            Self::Catalog(_) => "Saving before changing workspace…",
            Self::Video(_) => "Saving before preparing video…",
        }
    }

    pub(super) fn working_label(&self) -> &'static str {
        match self {
            Self::Import(_) => "Saving imported pages…",
            Self::Catalog(_) => "Changing workspace…",
            Self::Video(operation) => operation.working_label(),
        }
    }

    pub(super) fn start(
        &mut self,
        app: &mut IonOfNotesApp,
    ) -> std::io::Result<Receiver<WorkspaceCompletion<WorkspaceOutcome>>> {
        let candidate = app.saves.catalog_candidate.clone();
        let persistent = app.storage_mode == DesktopStorageMode::Persistent;
        let work = match self {
            Self::Import(pages) => Self::Import(std::mem::take(pages)),
            Self::Catalog(change) => Self::Catalog(change.clone()),
            Self::Video(operation) => Self::Video(operation.clone()),
        };
        let result =
            start_workspace_operation(&mut app.session, move |client, catalog| match work {
                Self::Import(pages) => write_import(client, catalog, persistent, candidate, pages)
                    .map(WorkspaceOutcome::Imported),
                Self::Catalog(change) => change.commit(client, catalog, candidate),
                Self::Video(operation) => {
                    catalog
                        .checkpoint(candidate)
                        .map_err(|error| error.to_string())?;
                    operation.run_local(client).map(WorkspaceOutcome::Video)
                }
            })?;
        app.saves.catalog_candidate = None;
        Ok(result)
    }

    pub(super) fn finish(self, app: &mut IonOfNotesApp, result: Result<WorkspaceOutcome, String>) {
        match result {
            Ok(WorkspaceOutcome::Imported(pages)) => app.finish_import(Ok(pages)),
            Ok(WorkspaceOutcome::CatalogChanged(workspace)) => {
                if workspace.settings.id != app.workspace.settings.id {
                    app.remember_navigation();
                    app.show_workspace(*workspace, false);
                } else {
                    app.last_committed = (*workspace).clone();
                    app.workspace = *workspace;
                    app.workspace_dialog = None;
                    app.workspace_icon_asset = None;
                    app.workspace_menu_open = false;
                    app.page_status = None;
                }
            }
            Ok(WorkspaceOutcome::CatalogRecovery(local)) => app.install_local_session(*local),
            Ok(WorkspaceOutcome::Video(outcome)) => {
                if let Self::Video(operation) = self {
                    app.finish_video(operation, Ok(outcome));
                }
            }
            Err(error) => match self {
                Self::Import(_) => app.finish_import(Err(error)),
                Self::Catalog(_) => {
                    app.page_status = Some(error.clone());
                    if app.settings.open {
                        app.settings.status = Some(error);
                    } else if app.workspace_dialog.is_none() {
                        app.workspace_menu_open = true;
                    }
                }
                Self::Video(operation) => app.finish_video(operation, Err(error)),
            },
        }
    }
}

impl CatalogChange {
    fn commit(
        self,
        client: &mut Client<DesktopApi>,
        catalog: &mut DesktopCatalog,
        candidate: Option<Workspace>,
    ) -> Result<WorkspaceOutcome, String> {
        catalog
            .checkpoint(candidate)
            .map_err(|error| error.to_string())?;

        let DesktopApi::Local(server) = client.api() else {
            return Err(crate::i18n::ui_text(
                "Workspace catalog changes require a local profile.",
            ));
        };
        let current = server.workspace.clone();
        let collaboration = server.collab().clone();
        let mut proposed = catalog.with_active(&current);
        match self {
            Self::Select(id) => {
                if !proposed.switch(&id) {
                    return Err(crate::i18n::ui_text(
                        "The selected workspace is no longer in the catalog.",
                    ));
                }
            }
            Self::Create { name, icon, asset } => {
                let mut workspace = Workspace::seed(&name);
                workspace.settings.id = Uuid::new_v4().to_string();
                workspace.settings.icon = icon;
                if let Some(asset) = asset {
                    workspace.upsert_asset(asset);
                }
                proposed.add(workspace);
            }
            Self::Rename { name, icon, asset } => {
                let mut workspace = current.clone();
                workspace.name = name;
                workspace.settings.icon = icon;
                if let Some(asset) = asset {
                    workspace.upsert_asset(asset);
                }
                proposed.replace(workspace);
            }
            Self::Delete(id) => {
                if !proposed.remove(&id) {
                    return Err(crate::i18n::ui_text(
                        "The workspace cannot be removed from the catalog.",
                    ));
                }
            }
        }
        match catalog.transition(client, proposed) {
            Ok(workspace) => Ok(WorkspaceOutcome::CatalogChanged(Box::new(workspace))),
            Err(error) => {
                let DesktopApi::Local(server) = client.api() else {
                    return Err(error.to_string());
                };
                let mut active = server.workspace.clone();
                active.version = current.version;
                if active == current {
                    return Err(error.to_string());
                }

                // Publication and rollback both failed. Keep the departing
                // document available without writing against the target store.
                let recovery = crate::server::WorkspaceServer::with_stores(
                    current.clone(),
                    collaboration,
                    crate::store::NoStore,
                    crate::store::NoCollabStore,
                );
                Ok(WorkspaceOutcome::CatalogRecovery(Box::new(LocalSession {
                    client: Client::new(DesktopApi::Local(Box::new(recovery))),
                    catalog: catalog.with_active(&current),
                    catalog_path: None,
                    workspace: current,
                    error: Some(error),
                })))
            }
        }
    }
}

impl IonOfNotesApp {
    /// Request a catalog selection. The editor installs the target after the
    /// operation confirms storage across subsequent frames.
    pub fn activate_local_workspace(&mut self, id: &str) -> bool {
        if self.workspace.settings.id == id {
            return true;
        }
        if !self
            .session
            .catalog()
            .summaries()
            .iter()
            .any(|workspace| workspace.id == id)
        {
            return false;
        }
        self.queue_catalog_change(CatalogChange::Select(id.into()))
    }

    pub(in crate::ui) fn queue_catalog_change(&mut self, change: CatalogChange) -> bool {
        let unavailable = match self.storage_mode {
            DesktopStorageMode::Remote => {
                Some("Local workspaces are available after disconnecting from the server.")
            }
            DesktopStorageMode::Temporary { .. } => {
                Some("Restore local storage before changing workspaces.")
            }
            DesktopStorageMode::Persistent => None,
        };
        if let Some(reason) = unavailable {
            self.page_status = Some(crate::i18n::ui_text(reason));
            return false;
        }
        self.begin_workspace_operation(WorkspaceOperation::Catalog(change))
    }
}
