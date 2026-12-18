//! Track local save confirmation independently from accepted editor requests.

use crate::server::{DurableRevision, WorkspaceServer};
use std::io;
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::Duration;

use super::palette::Palette;

/// Save feedback and outstanding completions for the displayed workspace.
#[derive(Default)]
pub(super) struct SessionSaves {
    pub(super) request_error: Option<String>,
    pub(super) local: LocalSave,
    pub(super) catalog_candidate: Option<crate::model::Workspace>,
}

type Confirmation = io::Result<Option<DurableRevision>>;

#[derive(Default)]
pub(super) struct LocalSave {
    observed_version: Option<u64>,
    observed_failures: u64,
    needs_confirmation: bool,
    confirmation: Option<Receiver<Confirmation>>,
    failure: Option<String>,
    retry_requested: bool,
    saved: bool,
}

impl LocalSave {
    pub(super) fn poll(
        &mut self,
        server: &WorkspaceServer,
        ctx: &egui::Context,
    ) -> Option<DurableRevision> {
        let mut confirmed = None;
        let version = server.workspace.version;
        let failures = server.async_persistence_failures();
        self.needs_confirmation |= self
            .observed_version
            .is_some_and(|previous| previous != version)
            || self.observed_failures != failures;
        self.observed_version = Some(version);
        self.observed_failures = failures;

        if let Some(confirmation) = &self.confirmation {
            match confirmation.try_recv() {
                Ok(result) => {
                    self.confirmation = None;
                    match result {
                        Ok(revision) => {
                            self.failure = None;
                            self.saved |= revision.is_some();
                            confirmed = revision;
                        }
                        Err(error) => self.remember_failure(error.to_string()),
                    }
                }
                Err(TryRecvError::Disconnected) => {
                    self.confirmation = None;
                    self.remember_failure(crate::i18n::ui_text("The persistence worker stopped."));
                }
                Err(TryRecvError::Empty) => {}
            }
        }

        if self.confirmation.is_none() {
            self.dispatch(server);
        }
        if self.is_saving() {
            ctx.request_repaint_after(Duration::from_millis(30));
        }
        confirmed
    }

    fn dispatch(&mut self, server: &WorkspaceServer) {
        if self.retry_requested {
            match server.begin_persistence_recovery() {
                Ok(()) => {
                    self.retry_requested = false;
                    self.failure = None;
                    self.needs_confirmation = true;
                }
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => return,
                Err(error) => {
                    self.retry_requested = false;
                    self.remember_failure(error.to_string());
                }
            }
        }
        if self.needs_confirmation {
            match server.begin_persistence_barrier() {
                Ok(result) => {
                    self.needs_confirmation = false;
                    self.confirmation = result;
                }
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => {}
                Err(error) => {
                    self.needs_confirmation = false;
                    self.remember_failure(error.to_string());
                }
            }
        }
    }

    fn is_saving(&self) -> bool {
        self.retry_requested || self.needs_confirmation || self.confirmation.is_some()
    }

    pub(super) fn failure(&self) -> Option<&str> {
        self.failure.as_deref()
    }

    pub(super) fn remember_failure(&mut self, detail: String) {
        self.failure = Some(detail);
        self.saved = false;
    }

    pub(super) fn take_saved(&mut self) -> bool {
        std::mem::take(&mut self.saved)
    }

    pub(super) fn has_feedback(&self) -> bool {
        self.is_saving() || self.failure.is_some()
    }

    pub(super) fn render(&mut self, ui: &mut egui::Ui, palette: &Palette) {
        if self.is_saving() {
            ui.label(crate::i18n::ui_text("Saving local changes…"));
        } else if let Some(detail) = &self.failure {
            let retry = ui.horizontal(|ui| {
                ui.label(crate::i18n::ui_text("Local changes could not be saved."))
                    .on_hover_text(detail);
                super::widgets::action_button(
                    ui,
                    &crate::i18n::ui_text("Retry save"),
                    super::widgets::ButtonStyle::Primary,
                    None,
                    palette,
                )
                .clicked()
            });
            if retry.inner {
                self.retry_requested = true;
                ui.ctx().request_repaint();
            }
        }
    }
}
