//! Parse local documents off the UI thread and publish the results via Client.

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, TryRecvError};

use crate::app::{
    DesktopApi,
    desktop_session::{
        DesktopCatalog, DesktopStorageMode, WorkspaceCompletion, start_workspace_operation,
    },
};
use crate::client::Client;
use crate::model::{Page, Workspace};
use crate::workspace_import::{FILE_EXTENSIONS, read_import};

use super::app::NotionApp;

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

impl NotionApp {
    pub(super) fn start_import(&mut self, source: ImportSource) {
        if self.settings.import_job.is_some() || self.shutdown.is_active() {
            return;
        }
        let dialog = rfd::FileDialog::new().set_title("Import workspace content");
        let paths = match source {
            ImportSource::Files => dialog
                .add_filter("Supported documents", FILE_EXTENSIONS)
                .pick_files()
                .unwrap_or_default(),
            ImportSource::Folder => dialog.pick_folder().into_iter().collect(),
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
            Err(TryRecvError::Disconnected) => {
                Err("The import worker stopped unexpectedly.".to_string())
            }
        };
        self.settings.import_job = None;
        match result {
            Ok(pages) => {
                self.begin_workspace_import(pages);
                ctx.request_repaint();
            }
            Err(error) => self.finish_import(Err(error)),
        }
    }

    pub(super) fn start_import_write(
        &mut self,
        pages: Vec<Page>,
    ) -> std::io::Result<Receiver<WorkspaceCompletion<Vec<Page>>>> {
        let candidate = self.saves.catalog_candidate.clone();
        let persistent = self.storage_mode == DesktopStorageMode::Persistent;
        let receiver = start_workspace_operation(
            &mut self.client,
            &mut self.catalog,
            move |client, catalog| write_import(client, catalog, persistent, candidate, pages),
        )?;
        self.saves.catalog_candidate = None;
        Ok(receiver)
    }

    pub(super) fn finish_import(&mut self, response: Result<Vec<Page>, String>) {
        match response {
            Ok(pages) => {
                let count = pages.len();
                for page in pages {
                    if self.workspace.page(&page.id).is_none() {
                        let _ = self.workspace.add_page(page.clone());
                    }
                    if self.last_committed.page(&page.id).is_none() {
                        let _ = self.last_committed.add_page(page);
                    }
                }
                self.settings
                    .imported_batches
                    .entry(self.workspace.settings.id.clone())
                    .or_default()
                    .push(count);
                self.settings.status = Some(format!("Imported {count} page(s)."));
            }
            Err(error) => self.settings.status = Some(format!("Import failed: {error}")),
        }
    }
}

fn write_import(
    client: &mut Client<DesktopApi>,
    catalog: &mut DesktopCatalog,
    persistent: bool,
    candidate: Option<Workspace>,
    pages: Vec<Page>,
) -> Result<Vec<Page>, String> {
    if persistent {
        if let Some(workspace) = candidate {
            catalog
                .persist_active(&workspace)
                .map_err(|error| error.to_string())?;
        } else {
            catalog.retry().map_err(|error| error.to_string())?;
        }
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
