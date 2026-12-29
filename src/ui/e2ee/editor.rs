//! In-memory editing projection for encrypted page payloads.

mod view;
pub(in crate::ui) use view::Intent;

use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::Duration;

use crate::app::DesktopApi;
use crate::client::{Client, ClientError};
use crate::i18n::ui_text;
use crate::model::{
    EncryptedE2eePageInput, Page, decrypt_workspace_pages, derive_page_key, encrypt_page_content,
};

use crate::ui::app::IonOfNotesApp;

const SAVE_DELAY: f64 = 0.45;
const JOB_POLL: Duration = Duration::from_millis(30);

struct Entry {
    page: Page,
    revision: u64,
}

enum Outcome {
    Loaded(Vec<Entry>),
    Saved(Entry),
}

enum Failure {
    Conflict,
    Message(String),
}

impl Failure {
    fn message(&self) -> String {
        match self {
            Self::Conflict => {
                ui_text("This encrypted page changed on another device. Your edits are still here.")
            }
            Self::Message(message) => message.clone(),
        }
    }

    fn save(error: ClientError) -> Self {
        match error {
            ClientError::Api(error) if error.status == 409 => Self::Conflict,
            error => Self::Message(error.to_string()),
        }
    }
}

#[derive(Default)]
pub(in crate::ui) struct Editor {
    pages: Option<Vec<Entry>>,
    selected: usize,
    dirty_since: Option<f64>,
    job: Option<Receiver<Result<Outcome, Failure>>>,
    error: Option<Failure>,
}

impl Editor {
    pub(in crate::ui) fn dirty(&self) -> bool {
        self.dirty_since.is_some()
    }

    pub(in crate::ui) fn pending_write(&self) -> bool {
        self.dirty() && self.job.is_some()
    }

    pub(in crate::ui) fn error(&self) -> Option<String> {
        self.error.as_ref().map(Failure::message)
    }

    fn entry(&mut self) -> Option<&mut Entry> {
        self.pages.as_mut()?.get_mut(self.selected)
    }

    fn complete(&mut self, result: Result<Outcome, Failure>) {
        self.job = None;
        match result {
            Ok(Outcome::Loaded(pages)) => {
                let selected_id = self.entry().map(|entry| entry.page.id.clone());
                self.selected = pages
                    .iter()
                    .position(|entry| selected_id.as_ref() == Some(&entry.page.id))
                    .unwrap_or_default();
                self.pages = Some(pages);
            }
            Ok(Outcome::Saved(saved)) => {
                if let Some(entry) = self.entry() {
                    entry.revision = saved.revision;
                    if entry.page == saved.page {
                        self.dirty_since = None;
                    }
                }
            }
            Err(error) => self.error = Some(error),
        }
    }
}

impl IonOfNotesApp {
    pub(in crate::ui) fn encrypted_pages_verified(&self) -> bool {
        self.e2ee.device_id.is_none() || self.e2ee.device_trusted
    }

    pub(in crate::ui) fn poll_encrypted_editor(&mut self, ctx: &egui::Context) {
        let Some(job) = &self.e2ee.editor.job else {
            return;
        };
        match job.try_recv() {
            Ok(result) => self.e2ee.editor.complete(result),
            Err(TryRecvError::Empty) => ctx.request_repaint_after(JOB_POLL),
            Err(TryRecvError::Disconnected) => {
                self.e2ee.editor.complete(Err(Failure::Message(ui_text(
                    "Encrypted page operation stopped.",
                ))));
            }
        }
    }

    pub(in crate::ui) fn refresh_encrypted_pages(&mut self, explicit: bool) {
        let editor = &mut self.e2ee.editor;
        if editor.dirty()
            || editor.job.is_some()
            || (!explicit && (editor.pages.is_some() || editor.error.is_some()))
            || !self.encrypted_pages_verified()
        {
            return;
        }
        let Some(key) = self.e2ee.content_key.clone() else {
            return;
        };
        let workspace = self.workspace.settings.id.clone();
        self.run_editor_job(move |client| {
            let records = client
                .list_e2ee_pages_v2()
                .map_err(|error| Failure::Message(error.to_string()))?;
            let pages = decrypt_workspace_pages(&key, &workspace, &records)
                .map_err(|_| Failure::Message(ui_text("Could not decrypt the workspace pages.")))?;
            let mut entries: Vec<_> = pages
                .into_iter()
                .zip(records)
                .map(|(page, record)| Entry {
                    page,
                    revision: record.revision,
                })
                .collect();
            entries.sort_by(|left, right| {
                (&left.page.title, &left.page.id).cmp(&(&right.page.title, &right.page.id))
            });
            Ok(Outcome::Loaded(entries))
        });
    }

    pub(in crate::ui) fn save_encrypted_editor(&mut self, ctx: &egui::Context, force: bool) {
        if !self.encrypted_pages_verified() {
            return;
        }
        let editor = &mut self.e2ee.editor;
        let Some(since) = editor.dirty_since else {
            return;
        };
        if editor.job.is_some() || (!force && editor.error.is_some()) {
            return;
        }
        let elapsed = ctx.input(|input| input.time) - since;
        if !force && elapsed < SAVE_DELAY {
            ctx.request_repaint_after(Duration::from_secs_f64(SAVE_DELAY - elapsed));
            return;
        }
        let Some(key) = self.e2ee.content_key.clone() else {
            return;
        };
        let Some(entry) = editor.entry() else {
            return;
        };
        let page = entry.page.clone();
        let expected_revision = entry.revision;
        let workspace = self.workspace.settings.id.clone();
        self.run_editor_job(move |client| {
            let key = derive_page_key(&key, &workspace, &page.id).map_err(|_| {
                Failure::Message(ui_text("Could not prepare the encrypted page key."))
            })?;
            let blob = encrypt_page_content(&page, &key, &workspace)
                .map_err(|_| Failure::Message(ui_text("Could not encrypt the page.")))?;
            let input = EncryptedE2eePageInput {
                blob,
                expected_revision: Some(expected_revision),
            };
            let saved = client
                .put_e2ee_page_v2(&page.id, &input)
                .map_err(Failure::save)?;
            Ok(Outcome::Saved(Entry {
                page,
                revision: saved.revision,
            }))
        });
        if self.e2ee.editor.job.is_some() {
            ctx.request_repaint_after(JOB_POLL);
        }
    }

    fn run_editor_job(
        &mut self,
        job: impl FnOnce(&mut Client<DesktopApi>) -> Result<Outcome, Failure> + Send + 'static,
    ) {
        self.e2ee.editor.error = None;
        if self.remote.is_remote() {
            match self.session.client().api().spawn_remote_job(job) {
                Ok(Some(receiver)) => self.e2ee.editor.job = Some(receiver),
                Ok(None) => self.e2ee.editor.complete(Err(Failure::Message(ui_text(
                    "Remote session unavailable.",
                )))),
                Err(error) => self
                    .e2ee
                    .editor
                    .complete(Err(Failure::Message(error.to_string()))),
            }
        } else {
            let result = job(self.session.client_mut());
            self.e2ee.editor.complete(result);
        }
    }
}
