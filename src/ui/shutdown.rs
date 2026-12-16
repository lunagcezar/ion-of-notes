//! Coordinate save confirmation before the viewport is allowed to close.

use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::{Duration, Instant};

use super::app::NotionApp;
use crate::app::{DesktopApi, desktop_session::ServerConnection};
use crate::server::DurableRevision;

const SAVE_DEADLINE: Duration = Duration::from_secs(30);
const POLL_INTERVAL: Duration = Duration::from_millis(30);

pub(super) enum ClientTransition {
    Connect(Box<ServerConnection>),
    Disconnect,
}

#[derive(Default)]
pub(super) enum Shutdown {
    #[default]
    Idle,
    Saving(Instant),
    WaitingForLocal {
        deadline: Instant,
        result: Receiver<std::io::Result<Option<DurableRevision>>>,
    },
    Failed(String),
    ConfirmTemporaryDiscard,
    Ready,
}

impl Shutdown {
    pub(super) fn is_active(&self) -> bool {
        !matches!(self, Self::Idle)
    }
}

impl NotionApp {
    pub(in crate::ui) fn request_close(&mut self, ctx: &egui::Context) {
        if self.screenshot.is_some() {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        } else if !self.shutdown.is_active() {
            self.shutdown = if self.has_unexported_temporary_edits() {
                Shutdown::ConfirmTemporaryDiscard
            } else {
                Shutdown::Saving(Instant::now() + SAVE_DEADLINE)
            };
            ctx.request_repaint();
        }
    }

    pub(in crate::ui) fn begin_client_transition(&mut self, transition: ClientTransition) {
        if !self.shutdown.is_active() {
            self.client_transition = Some(transition);
            self.shutdown = Shutdown::Saving(Instant::now() + SAVE_DEADLINE);
        }
    }

    pub(super) fn handle_shutdown(&mut self, ui: &mut egui::Ui) -> bool {
        if self.screenshot.is_some() && self.client_transition.is_none() {
            return false;
        }
        let ctx = ui.ctx().clone();
        if matches!(self.shutdown, Shutdown::Ready) {
            return true;
        }
        if ctx.input(|input| input.viewport().close_requested()) {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.request_close(&ctx);
        }
        if !self.shutdown.is_active() {
            return false;
        }

        let now = ctx.input(|input| input.time);
        self.poll_remote(now);
        self.advance_shutdown(now);
        match &self.shutdown {
            Shutdown::Ready => match self.client_transition.take() {
                Some(transition) => {
                    self.shutdown = Shutdown::Idle;
                    self.finish_client_transition(transition);
                    ctx.request_repaint();
                }
                None => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            },
            Shutdown::ConfirmTemporaryDiscard => {
                use crate::i18n::ui_text;
                let (keep_editing, export, discard) = egui::CentralPanel::default()
                    .show(ui, |ui| {
                        ui.heading(ui_text("Temporary changes will be lost."));
                        let keep = ui.button(ui_text("Keep editing")).clicked();
                        let export = ui.button(ui_text("Export recovery copy")).clicked();
                        let discard = ui
                            .button(ui_text("Close and discard temporary changes"))
                            .clicked();
                        (keep, export, discard)
                    })
                    .inner;
                if keep_editing || export {
                    self.shutdown = Shutdown::Idle;
                    if export {
                        self.apply_recovery_action(
                            super::temporary_workspace::RecoveryAction::Export,
                        );
                    }
                    ctx.request_repaint();
                } else if discard {
                    self.shutdown = Shutdown::Ready;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
            Shutdown::Failed(detail) => {
                let (keep_editing, retry_catalog) = egui::CentralPanel::default()
                    .show(ui, |ui| {
                        ui.heading(crate::i18n::ui_text("Could not finish saving."));
                        ui.label(detail);
                        let keep = ui.button(crate::i18n::ui_text("Keep editing")).clicked();
                        let retry = self.catalog.save_error().is_some()
                            && ui
                                .button(crate::i18n::ui_text("Retry catalog save"))
                                .clicked();
                        (keep, retry)
                    })
                    .inner;
                if keep_editing {
                    if self.client_transition.take().is_some() {
                        self.cancel_client_transition_status();
                    }
                    self.shutdown = Shutdown::Idle;
                    ctx.request_repaint();
                } else if retry_catalog {
                    self.shutdown = Shutdown::Saving(Instant::now() + SAVE_DEADLINE);
                    ctx.request_repaint();
                }
            }
            _ => {
                egui::CentralPanel::default().show(ui, |ui| {
                    let label = if self.client_transition.is_some() {
                        "Saving before changing connection…"
                    } else {
                        "Saving before closing…"
                    };
                    ui.label(crate::i18n::ui_text(label));
                });
                ctx.request_repaint_after(POLL_INTERVAL);
            }
        }
        true
    }

    fn advance_shutdown(&mut self, now: f64) {
        match &self.shutdown {
            Shutdown::Saving(deadline) => {
                let deadline = *deadline;
                if matches!(
                    self.storage_mode,
                    crate::app::desktop_session::DesktopStorageMode::Temporary { .. }
                ) {
                    self.shutdown = Shutdown::Ready;
                    return;
                }
                if !self.check_shutdown_deadline(deadline) {
                    return;
                }
                if let Some(error) = &self.saves.request_error {
                    self.shutdown = Shutdown::Failed(error.clone());
                    return;
                }
                self.commit_edits(now, true);
                if let Some(error) = &self.saves.request_error {
                    self.shutdown = Shutdown::Failed(error.clone());
                    return;
                }
                if self.saves.catalog_candidate.is_some() {
                    if let Some(error) = self.saves.local.failure() {
                        self.shutdown = Shutdown::Failed(error.to_owned());
                    }
                    return;
                }
                if let Err(error) = self.catalog.retry() {
                    let summary =
                        crate::i18n::ui_text("Could not save the local workspace catalog.");
                    self.shutdown = Shutdown::Failed(format!("{summary} {error}"));
                    return;
                }
                if self.remote_commit_busy()
                    || self.remote.crdt_updates_in_flight > 0
                    || !self.pending_crdt.is_empty()
                    || !self.last_committed.diff(&self.workspace).is_empty()
                {
                    return;
                }
                let DesktopApi::Local(server) = self.client.api() else {
                    self.shutdown = Shutdown::Ready;
                    return;
                };
                match server.begin_persistence_barrier() {
                    Ok(Some(result)) => {
                        self.shutdown = Shutdown::WaitingForLocal { deadline, result }
                    }
                    Ok(None) => self.shutdown = Shutdown::Ready,
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {}
                    Err(error) => self.shutdown = Shutdown::Failed(error.to_string()),
                }
            }
            Shutdown::WaitingForLocal { deadline, result } => {
                let deadline = *deadline;
                match result.try_recv() {
                    Ok(Ok(_)) => self.shutdown = Shutdown::Ready,
                    Ok(Err(error)) => {
                        let detail = error.to_string();
                        self.saves.local.remember_failure(detail.clone());
                        self.shutdown = Shutdown::Failed(detail);
                    }
                    Err(TryRecvError::Disconnected) => {
                        self.shutdown = Shutdown::Failed(crate::i18n::ui_text(
                            "The persistence worker stopped.",
                        ));
                    }
                    Err(TryRecvError::Empty) => {
                        self.check_shutdown_deadline(deadline);
                    }
                }
            }
            _ => {}
        }
    }

    fn check_shutdown_deadline(&mut self, deadline: Instant) -> bool {
        if Instant::now() < deadline {
            return true;
        }
        self.shutdown = Shutdown::Failed(crate::i18n::ui_text("Saving did not finish in time."));
        false
    }
}
