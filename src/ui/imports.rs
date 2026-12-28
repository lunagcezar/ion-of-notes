//! Parse local documents off the UI thread and publish the results via Client.

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, TryRecvError};

use crate::app::{DesktopApi, desktop_session::DesktopCatalog};
use crate::client::Client;
use crate::model::{Page, Workspace};
use crate::workspace_import::{FILE_EXTENSIONS, read_import};

use super::{app::IonOfNotesApp, workspace_operation::WorkspaceOperation};

#[derive(Debug, Clone, PartialEq)]
pub(super) enum ImportSource {
    Files,
    Folder,
    Dropped(Vec<PathBuf>),
}

pub(super) struct ImportJob {
    session: String,
    result: Receiver<Result<Vec<Page>, String>>,
}

impl IonOfNotesApp {
    pub(super) fn start_import(&mut self, source: ImportSource) {
        if self.settings.import_job.is_some() || self.shutdown.is_active() {
            return;
        }
        let paths = match source {
            ImportSource::Files => {
                super::platform::pick_files(&[("Supported documents", FILE_EXTENSIONS)])
            }
            ImportSource::Folder => super::platform::pick_folder("Import workspace content")
                .into_iter()
                .collect(),
            ImportSource::Dropped(paths) => paths,
        };
        self.import_workspace_paths(paths);
    }

    /// Queue files or folders using the same path as a drop in Import settings.
    pub fn import_workspace_paths(&mut self, paths: Vec<PathBuf>) -> bool {
        if paths.is_empty() || self.settings.import_job.is_some() || self.shutdown.is_active() {
            return false;
        }
        let (sender, result) = std::sync::mpsc::channel();
        self.settings.import_job = Some(ImportJob {
            session: self.collaboration.session.clone(),
            result,
        });
        self.settings.status = None;
        std::thread::spawn(move || {
            let _ = sender.send(read_import(&paths));
        });
        true
    }

    pub(super) fn poll_import(&mut self, ctx: &egui::Context) {
        if self.shutdown.is_active() {
            return;
        }
        let Some(job) = &self.settings.import_job else {
            return;
        };
        if job.session != self.collaboration.session {
            self.settings.import_job = None;
            return;
        }
        let result = match job.result.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => {
                ctx.request_repaint_after(std::time::Duration::from_millis(80));
                return;
            }
            Err(TryRecvError::Disconnected) => Err(crate::i18n::ui_text(
                "The import worker stopped unexpectedly.",
            )),
        };
        self.settings.import_job = None;
        match result {
            Ok(pages) => {
                self.begin_workspace_operation(WorkspaceOperation::Import(pages));
                ctx.request_repaint();
            }
            Err(error) => self.finish_import(Err(error)),
        }
    }

    /// Apply an import result already acknowledged by the active workspace.
    pub fn apply_acknowledged_import(&mut self, pages: Vec<Page>) {
        self.finish_import(Ok(pages));
    }

    pub(super) fn finish_import(&mut self, response: Result<Vec<Page>, String>) {
        match response {
            Ok(pages) => {
                let count = pages.len();
                let failure = match self.apply_imported_pages(&pages) {
                    Ok(()) => None,
                    Err(apply_error) => match self.reconcile_workspace_from_server() {
                        Ok(()) => None,
                        Err(error) => Some(format!("{apply_error}; {error}")),
                    },
                };
                if let Some(error) = failure {
                    self.pending_reload = true;
                    self.settings.status = Some(crate::i18n::t_arg(
                        "import_saved_local_update_failed",
                        "detail",
                        &error,
                    ));
                    return;
                }
                self.settings
                    .imported_batches
                    .entry(self.workspace.settings.id.clone())
                    .or_default()
                    .push(count);
                self.settings.status = Some(crate::i18n::t_plural(
                    "imported_pages_one",
                    "imported_pages_other",
                    count,
                ));
            }
            Err(error) => {
                self.settings.status = Some(crate::i18n::t_arg("import_failed", "detail", &error));
            }
        }
    }

    fn apply_imported_pages(&mut self, pages: &[Page]) -> Result<(), String> {
        let mut workspace = self.workspace.clone();
        let mut committed = self.last_committed.clone();
        for page in pages {
            if workspace.page(&page.id).is_some() || committed.page(&page.id).is_some() {
                return Err(crate::i18n::t_arg(
                    "page_already_exists_locally",
                    "id",
                    &page.id,
                ));
            }
            workspace
                .add_page(page.clone())
                .map_err(|error| apply_error(&error))?;
            committed
                .add_page(page.clone())
                .map_err(|error| apply_error(&error))?;
        }
        self.workspace = workspace;
        self.last_committed = committed;
        Ok(())
    }

    fn reconcile_workspace_from_server(&mut self) -> Result<(), String> {
        let workspace = self
            .session
            .client_mut()
            .workspace()
            .map_err(|error| error.to_string())?;
        self.workspace = workspace;
        self.last_committed = self.workspace.clone();
        self.pending_edits.flushed();
        self.comments.borrow_mut().invalidate();
        *self.sidebar_rows.borrow_mut() = Default::default();
        self.collaboration.page.clear();
        if self.workspace.page(&self.current_page).is_none() {
            self.current_page = self
                .settings
                .device
                .landing(
                    &self.workspace,
                    None,
                    false,
                    self.navigation_key().as_deref(),
                )
                .pages
                .into_iter()
                .next()
                .unwrap_or_default();
            self.tabs = if self.current_page.is_empty() {
                Vec::new()
            } else {
                vec![self.current_page.clone()]
            };
            self.active_tab = 0;
            self.nav_history.clone_from(&self.tabs);
            self.nav_pos = 0;
        }
        Ok(())
    }
}

fn apply_error(error: &impl std::fmt::Display) -> String {
    crate::i18n::t_arg("imported_page_apply_failed", "detail", &error.to_string())
}

pub(super) fn write_import(
    client: &mut Client<DesktopApi>,
    catalog: &mut DesktopCatalog,
    persistent: bool,
    candidate: Option<Workspace>,
    pages: Vec<Page>,
) -> Result<Vec<Page>, String> {
    if persistent {
        catalog
            .checkpoint(candidate)
            .map_err(|error| error.to_string())?;
    }
    let imported = client
        .import_pages(&pages)
        .map_err(|error| error.to_string())?;
    if persistent
        && let DesktopApi::Local(server) = client.api()
        && let Err(error) = catalog.persist_active(&server.workspace)
    {
        tracing::warn!(%error, "could not save the local workspace catalog");
    }
    Ok(imported)
}
