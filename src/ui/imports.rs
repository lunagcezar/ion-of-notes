//! Parse local documents off the UI thread and publish the results via Client.

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, TryRecvError};

use crate::model::Page;
use crate::workspace_import::{FILE_EXTENSIONS, read_import};

use super::app::NotionApp;

#[derive(Debug, Clone, PartialEq)]
pub(super) enum ImportSource {
    Files,
    Folder,
    Dropped(Vec<PathBuf>),
}

pub(super) struct ImportJob {
    workspace_id: String,
    remote: Option<String>,
    result: Receiver<Result<Vec<Page>, String>>,
}

impl NotionApp {
    pub(super) fn start_import(&mut self, source: ImportSource) {
        if self.settings.import_job.is_some() {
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
        if paths.is_empty() {
            return;
        }
        let (sender, result) = std::sync::mpsc::channel();
        self.settings.import_job = Some(ImportJob {
            workspace_id: self.workspace.settings.id.clone(),
            remote: self.server.connected.then(|| self.server.url.clone()),
            result,
        });
        self.settings.status = None;
        std::thread::spawn(move || {
            let _ = sender.send(read_import(&paths));
        });
    }

    pub(super) fn poll_import(&mut self, ctx: &egui::Context) {
        let Some(job) = &self.settings.import_job else {
            return;
        };
        if job.workspace_id != self.workspace.settings.id
            || job.remote.as_deref() != self.server.connected.then_some(self.server.url.as_str())
        {
            self.settings.import_job = None;
            return;
        }
        if self.remote_commit_busy() {
            ctx.request_repaint_after(std::time::Duration::from_millis(80));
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
        let response = result.and_then(|pages| {
            self.client
                .import_pages(&pages)
                .map_err(|error| error.to_string())
        });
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
                if !self.server.connected {
                    self.persist_catalog();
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
