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
    Catalog(Box<CatalogChange>),
    Video(VideoOperation),
}

#[derive(Clone)]
pub(super) enum CatalogChange {
    Select(String),
    Create {
        name: String,
        icon: String,
        asset: Option<crate::model::ImageAsset>,
        e2ee: bool,
        member_id: String,
        credential_store: std::sync::Arc<dyn crate::credential_store::CredentialStore>,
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
    CatalogChanged {
        workspace: Box<Workspace>,
        e2ee_setup: Option<Result<crate::e2ee::E2eeWorkspaceSetup, String>>,
    },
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
            Self::Catalog(change) => Self::Catalog(Box::new((**change).clone())),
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
            Ok(WorkspaceOutcome::CatalogChanged {
                workspace,
                e2ee_setup,
            }) => {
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
                if let Some(Err(error)) = &e2ee_setup {
                    app.open_encryption_settings();
                    app.e2ee.error = Some(error.clone());
                }
                if let Some(Ok(setup)) = e2ee_setup {
                    app.e2ee.content_key = Some(setup.content_key);
                    app.e2ee.recovery_key = Some(setup.recovery_key);
                    app.e2ee.device_id = Some(setup.device_id);
                    app.e2ee.device_public_key = Some(setup.device_public_key);
                    app.e2ee.unlock_input.clear();
                    app.e2ee.error = None;
                    app.e2ee.status = Some(crate::i18n::ui_text(
                        "End-to-end encrypted workspace created. Save the recovery key.",
                    ));
                    app.settings.open = true;
                    app.settings.page = "Encryption".to_string();
                    app.settings.query.clear();
                    app.settings.status = None;
                    app.refresh_e2ee_devices();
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
        let mut e2ee_init: Option<(
            String,
            std::sync::Arc<dyn crate::credential_store::CredentialStore>,
        )> = None;
        match self {
            Self::Select(id) => {
                if !proposed.switch(&id) {
                    return Err(crate::i18n::ui_text(
                        "The selected workspace is no longer in the catalog.",
                    ));
                }
            }
            Self::Create {
                name,
                icon,
                asset,
                e2ee,
                member_id,
                credential_store,
            } => {
                if e2ee {
                    e2ee_init = Some((member_id, std::sync::Arc::clone(&credential_store)));
                }
                let mut workspace = if e2ee {
                    let mut workspace = Workspace::default();
                    workspace.name = name;
                    workspace.settings.id = Uuid::new_v4().to_string();
                    workspace.settings.icon = icon;
                    workspace.settings.content_mode = crate::model::WorkspaceContentMode::E2ee;
                    workspace
                } else {
                    let mut workspace = Workspace::seed(&name);
                    workspace.settings.id = Uuid::new_v4().to_string();
                    workspace.settings.icon = icon;
                    workspace
                };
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
        if let Some((member, store)) = &e2ee_init {
            let target = proposed.active().ok_or("Missing workspace")?;
            crate::e2ee::prepare_setup(store.as_ref(), &target.settings.id, member)?;
        }
        match catalog.transition(client, proposed) {
            Ok(workspace) => {
                let e2ee_setup = match e2ee_init {
                    Some((member_id, credential_store)) => {
                        Some(crate::e2ee::initialize_e2ee_workspace(
                            client,
                            &workspace.settings.id,
                            &member_id,
                            credential_store.as_ref(),
                        ))
                    }
                    None => None,
                };
                Ok(WorkspaceOutcome::CatalogChanged {
                    workspace: Box::new(workspace),
                    e2ee_setup,
                })
            }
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
                    can_start_new_profile: false,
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
        self.begin_workspace_operation(WorkspaceOperation::Catalog(Box::new(change)))
    }
}
