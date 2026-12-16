//! Coordinate save confirmation before closing, changing transports or
//! running a workspace operation.
//!
//! State, coordination rules, presentation and recovery actions live in
//! separate modules so transition rules can evolve without rendering code.

mod coordinator;
mod presentation;
mod recovery;
mod state;

pub(in crate::ui) use coordinator::Shutdown;
pub(in crate::ui) use state::ClientTransition;

use std::sync::mpsc::TryRecvError;

use super::app::NotionApp;
use super::palette::Palette;
use super::workspace_operation::WorkspaceOperation;
use crate::app::DesktopApi;
use crate::i18n::ui_text;
use state::{Departure, OperationProgress, POLL_INTERVAL, Phase, SAVE_DEADLINE, WorkingOperation};

impl NotionApp {
    pub(in crate::ui) fn request_close(&mut self, ctx: &egui::Context) {
        if self.screenshot.is_some() && !self.shutdown.has_workspace_operation() {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        } else if let Some(active) = &mut self.shutdown.active {
            if matches!(active.intent, Departure::ChangeClient(_)) {
                active.intent = Departure::Close;
                self.cancel_client_transition_status();
                ctx.request_repaint();
            } else if matches!(active.intent, Departure::Workspace(_)) {
                active.close_after = true;
                ctx.request_repaint();
            }
        } else if !self.shutdown.closed {
            let phase = if self.has_unexported_temporary_edits() {
                Phase::ConfirmTemporaryDiscard
            } else {
                Phase::Starting
            };
            self.shutdown.begin_close(phase);
            ctx.request_repaint();
        }
    }

    pub(in crate::ui) fn begin_client_transition(&mut self, transition: ClientTransition) {
        self.shutdown.begin_client_transition(transition);
    }

    pub(super) fn begin_workspace_operation(&mut self, operation: WorkspaceOperation) -> bool {
        self.shutdown.begin_workspace_operation(operation)
    }

    pub(super) fn handle_shutdown(&mut self, ui: &mut egui::Ui) -> bool {
        if self.screenshot.is_some() && !self.shutdown.is_active() {
            return false;
        }
        let ctx = ui.ctx().clone();
        let palette = Palette::for_theme(self.settings.dark)
            .with_high_contrast(self.settings.device.high_contrast);
        if self.shutdown.closed {
            return true;
        }
        if ctx.input(|input| input.viewport().close_requested()) {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.request_close(&ctx);
        }
        if !self.shutdown.is_active() {
            return false;
        }

        if !self.shutdown.owns_workspace_handles() {
            let now = ctx.input(|input| input.time);
            self.poll_remote(now);
            self.advance_shutdown(now);
        }
        match self.shutdown.phase() {
            Some(Phase::Ready) => {
                let mut active = self.shutdown.take_active().expect("ready departure");
                match active.intent {
                    Departure::Workspace(ref mut operation) => {
                        match operation.start(self) {
                            Ok(receiver) => {
                                active.phase = Phase::Working(WorkingOperation::new(
                                    receiver,
                                    ctx.input(|input| input.time),
                                ));
                                self.shutdown.active = Some(active);
                            }
                            Err(error) => {
                                if let Departure::Workspace(operation) = active.intent {
                                    operation.finish(self, Err(error.to_string()));
                                }
                            }
                        }
                        ctx.request_repaint();
                    }
                    Departure::ChangeClient(transition) => {
                        self.finish_client_transition(transition);
                        ctx.request_repaint();
                    }
                    Departure::Close => {
                        self.shutdown.closed = true;
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                }
            }
            Some(Phase::Working(working)) => {
                let now = ctx.input(|input| input.time);
                let progress = working.progress(now);
                let elapsed = working.elapsed_seconds(now);
                match working.receiver.try_recv() {
                    Ok((handles, result)) => {
                        self.session.install(handles);
                        let active = self.shutdown.take_active().expect("working departure");
                        if let Departure::Workspace(operation) = active.intent {
                            operation.finish(self, result);
                        }
                        if active.close_after {
                            self.request_close(&ctx);
                        }
                        ctx.request_repaint();
                    }
                    Err(TryRecvError::Empty) => {
                        let operation =
                            self.shutdown
                                .active
                                .as_ref()
                                .and_then(|active| match &active.intent {
                                    Departure::Workspace(operation) => Some(operation),
                                    _ => None,
                                });
                        let Some(operation) = operation else {
                            ctx.request_repaint_after(POLL_INTERVAL);
                            return true;
                        };
                        let label = operation.working_label();
                        if progress == OperationProgress::Delayed {
                            let closing = self
                                .shutdown
                                .active
                                .as_ref()
                                .is_some_and(|active| active.close_after);
                            let choice =
                                presentation::render_delayed(ui, &palette, label, elapsed, closing);
                            self.apply_delayed_choice(choice, &ctx);
                        } else {
                            presentation::render_progress(ui, &palette, label);
                        }
                        ctx.request_repaint_after(POLL_INTERVAL);
                    }
                    Err(TryRecvError::Disconnected) => {
                        self.recovery_message = None;
                        self.session.mark_recovery();
                        self.shutdown
                            .set_phase(Phase::WorkerStopped { exported: false });
                        ctx.request_repaint();
                    }
                }
            }
            Some(Phase::WorkerStopped { exported }) => {
                let exported = *exported;
                let unsaved = !self.workspace.diff(&self.last_committed).is_empty();
                let detail = self.recovery_message.clone();
                let choice = presentation::render_worker_stopped(
                    ui,
                    &palette,
                    detail.as_deref(),
                    unsaved,
                    exported,
                );
                self.apply_worker_stopped_choice(choice, unsaved, exported, &ctx);
            }
            Some(Phase::ConfirmTemporaryDiscard) => {
                let choice = presentation::render_temporary_discard(ui, &palette);
                self.apply_temporary_discard_choice(choice, &ctx);
            }
            Some(Phase::Failed(detail)) => {
                let detail = detail.clone();
                let catalog_error = self.session.catalog().save_error().is_some();
                let choice = presentation::render_failed(ui, &palette, &detail, catalog_error);
                self.apply_failed_choice(choice, &ctx);
            }
            _ => {
                let label = match self.shutdown.active.as_ref().map(|active| &active.intent) {
                    Some(Departure::Workspace(operation)) => operation.waiting_label(),
                    Some(Departure::ChangeClient(_)) => "Saving before changing connection…",
                    _ => "Saving before closing…",
                };
                presentation::render_waiting(ui, &palette, label);
                ctx.request_repaint_after(POLL_INTERVAL);
            }
        }
        true
    }

    fn advance_shutdown(&mut self, now: f64) {
        if matches!(self.shutdown.phase(), Some(Phase::Starting)) {
            self.shutdown
                .set_phase(Phase::Saving(now + SAVE_DEADLINE.as_secs_f64()));
        }
        match self.shutdown.phase() {
            Some(Phase::Saving(deadline)) => {
                let deadline = *deadline;
                self.session.catalog_mut().poll_publication();
                if matches!(
                    self.storage_mode,
                    crate::app::desktop_session::DesktopStorageMode::Temporary { .. }
                ) {
                    self.shutdown.set_phase(Phase::Ready);
                    return;
                }
                if !self.check_shutdown_deadline(now, deadline) {
                    return;
                }
                if let Some(error) = &self.saves.request_error {
                    self.shutdown.set_phase(Phase::Failed(error.clone()));
                    return;
                }
                self.commit_edits(now, true);
                if let Some(error) = &self.saves.request_error {
                    self.shutdown.set_phase(Phase::Failed(error.clone()));
                    return;
                }
                if !self.shutdown.has_workspace_operation()
                    && self.saves.catalog_candidate.is_some()
                {
                    if let Some(error) = self.saves.local.failure() {
                        self.shutdown.set_phase(Phase::Failed(error.to_owned()));
                    }
                    return;
                }
                if self.session.catalog().has_pending_publication() {
                    return;
                }
                if !self.shutdown.has_workspace_operation()
                    && let Some(error) = self.session.catalog().save_error().map(str::to_owned)
                {
                    let retried = self
                        .shutdown
                        .active
                        .as_ref()
                        .is_some_and(|active| active.catalog_retried);
                    if retried {
                        let summary = ui_text("Could not save the local workspace catalog.");
                        self.shutdown
                            .set_phase(Phase::Failed(format!("{summary} {error}")));
                    } else {
                        if let Some(active) = &mut self.shutdown.active {
                            active.catalog_retried = true;
                        }
                        self.session.catalog_mut().submit_retry();
                    }
                    return;
                }
                if self.remote_commit_busy()
                    || self.remote.crdt_updates_in_flight > 0
                    || !self.pending_crdt.is_empty()
                    || !self.last_committed.diff(&self.workspace).is_empty()
                {
                    return;
                }
                let barrier = match self.session.client().api() {
                    DesktopApi::Local(server) => Some(server.begin_persistence_barrier()),
                    DesktopApi::Remote(_) => None,
                };
                match barrier {
                    None => self.shutdown.set_phase(Phase::Ready),
                    Some(Ok(Some(result))) => self
                        .shutdown
                        .set_phase(Phase::WaitingForLocal { deadline, result }),
                    Some(Ok(None)) => self.shutdown.set_phase(Phase::Ready),
                    Some(Err(error)) if error.kind() == std::io::ErrorKind::WouldBlock => {}
                    Some(Err(error)) => {
                        self.shutdown.set_phase(Phase::Failed(error.to_string()));
                    }
                }
            }
            Some(Phase::WaitingForLocal { deadline, result }) => {
                let deadline = *deadline;
                match result.try_recv() {
                    Ok(Ok(_)) => self.shutdown.set_phase(Phase::Ready),
                    Ok(Err(error)) => {
                        let detail = error.to_string();
                        self.saves.local.remember_failure(detail.clone());
                        self.shutdown.set_phase(Phase::Failed(detail));
                    }
                    Err(TryRecvError::Disconnected) => {
                        self.shutdown
                            .set_phase(Phase::Failed(ui_text("The persistence worker stopped.")));
                    }
                    Err(TryRecvError::Empty) => {
                        self.check_shutdown_deadline(now, deadline);
                    }
                }
            }
            _ => {}
        }
    }

    fn check_shutdown_deadline(&mut self, now: f64, deadline: f64) -> bool {
        if now < deadline {
            return true;
        }
        self.shutdown
            .set_phase(Phase::Failed(ui_text("Saving did not finish in time.")));
        false
    }
}
