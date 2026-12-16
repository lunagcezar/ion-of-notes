//! Coordinate save confirmation before closing or changing transports.

use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::Duration;

use super::app::NotionApp;
use super::constants::SPACE_24;
use super::palette::Palette;
use super::widgets::{ButtonStyle, action_button};
use super::workspace_operation::{WorkspaceOperation, WorkspaceOutcome};
use crate::app::{
    DesktopApi,
    desktop_session::{ServerConnection, WorkspaceCompletion},
};
use crate::i18n::{t_arg, ui_text};
use crate::server::DurableRevision;

const SAVE_DEADLINE: Duration = Duration::from_secs(30);
const OPERATION_DELAY_DEADLINE: Duration = Duration::from_secs(30);
const POLL_INTERVAL: Duration = Duration::from_millis(30);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum OperationProgress {
    Running,
    Delayed,
}

struct WorkingOperation {
    receiver: Receiver<WorkspaceCompletion<WorkspaceOutcome>>,
    started_at: f64,
}

impl WorkingOperation {
    fn progress(&self, now: f64) -> OperationProgress {
        if now - self.started_at >= OPERATION_DELAY_DEADLINE.as_secs_f64() {
            OperationProgress::Delayed
        } else {
            OperationProgress::Running
        }
    }

    fn elapsed_seconds(&self, now: f64) -> u64 {
        (now - self.started_at).max(0.0) as u64
    }
}

pub(super) enum ClientTransition {
    Connect(Box<ServerConnection>),
    Disconnect,
}

enum Departure {
    Close,
    ChangeClient(ClientTransition),
    Workspace(WorkspaceOperation),
}

#[derive(Default)]
pub(super) struct Shutdown {
    active: Option<PendingDeparture>,
    closed: bool,
}

struct PendingDeparture {
    intent: Departure,
    phase: Phase,
    close_after: bool,
    catalog_retried: bool,
}

enum Phase {
    Starting,
    Saving(f64),
    WaitingForLocal {
        deadline: f64,
        result: Receiver<std::io::Result<Option<DurableRevision>>>,
    },
    Working(WorkingOperation),
    WorkerStopped {
        exported: bool,
    },
    Failed(String),
    ConfirmTemporaryDiscard,
    Ready,
}

impl Shutdown {
    pub(super) fn is_active(&self) -> bool {
        self.active.is_some() || self.closed
    }

    pub(super) fn has_workspace_operation(&self) -> bool {
        self.active
            .as_ref()
            .is_some_and(|active| matches!(active.intent, Departure::Workspace(_)))
    }

    pub(super) fn owns_workspace_handles(&self) -> bool {
        matches!(
            self.phase(),
            Some(Phase::Working(_) | Phase::WorkerStopped { .. })
        )
    }

    pub(super) fn mark_recovery_exported(&mut self) {
        if let Some(active) = &mut self.active
            && let Phase::WorkerStopped { exported } = &mut active.phase
        {
            *exported = true;
        }
    }

    fn phase(&self) -> Option<&Phase> {
        self.active.as_ref().map(|active| &active.phase)
    }

    fn set_phase(&mut self, phase: Phase) {
        if let Some(active) = &mut self.active {
            active.phase = phase;
        }
    }
}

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
            self.shutdown.active = Some(PendingDeparture {
                intent: Departure::Close,
                phase,
                close_after: false,
                catalog_retried: false,
            });
            ctx.request_repaint();
        }
    }

    pub(in crate::ui) fn begin_client_transition(&mut self, transition: ClientTransition) {
        if !self.shutdown.is_active() {
            self.shutdown.active = Some(PendingDeparture {
                intent: Departure::ChangeClient(transition),
                phase: Phase::Starting,
                close_after: false,
                catalog_retried: false,
            });
        }
    }

    pub(super) fn begin_workspace_operation(&mut self, operation: WorkspaceOperation) -> bool {
        if self.shutdown.is_active() {
            return false;
        }
        self.shutdown.active = Some(PendingDeparture {
            intent: Departure::Workspace(operation),
            phase: Phase::Starting,
            close_after: false,
            catalog_retried: false,
        });
        true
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
                let mut active = self.shutdown.active.take().expect("ready departure");
                match active.intent {
                    Departure::Workspace(ref mut operation) => {
                        match operation.start(self) {
                            Ok(receiver) => {
                                active.phase = Phase::Working(WorkingOperation {
                                    receiver,
                                    started_at: ctx.input(|input| input.time),
                                });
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
                        let active = self.shutdown.active.take().expect("working departure");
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
                            let (keep_waiting, export, close_after) = egui::CentralPanel::default()
                                .frame(recovery_frame(&palette))
                                .show(ui, |ui| {
                                    ui.heading(ui_text(
                                        "This operation is taking longer than expected.",
                                    ));
                                    ui.label(ui_text(label));
                                    ui.label(t_arg(
                                        "elapsed_seconds",
                                        "seconds",
                                        &elapsed.to_string(),
                                    ));
                                    if closing {
                                        ui.label(ui_text(
                                            "The window will close after the operation finishes.",
                                        ));
                                    }
                                    let keep = action_button(
                                        ui,
                                        &ui_text("Keep waiting"),
                                        ButtonStyle::Primary,
                                        None,
                                        &palette,
                                    )
                                    .clicked();
                                    let export = action_button(
                                        ui,
                                        &ui_text("Export recovery copy"),
                                        ButtonStyle::Small,
                                        None,
                                        &palette,
                                    )
                                    .clicked();
                                    let close_after = !closing
                                        && action_button(
                                            ui,
                                            &ui_text("Close after this operation"),
                                            ButtonStyle::Small,
                                            None,
                                            &palette,
                                        )
                                        .clicked();
                                    (keep, export, close_after)
                                })
                                .inner;
                            if export {
                                self.apply_recovery_action(
                                    super::temporary_workspace::RecoveryAction::Export,
                                );
                            }
                            if close_after {
                                self.request_close(&ctx);
                            }
                            if keep_waiting {
                                ctx.request_repaint();
                            }
                        } else {
                            egui::CentralPanel::default()
                                .frame(recovery_frame(&palette))
                                .show(ui, |ui| {
                                    ui.spinner();
                                    ui.label(ui_text(label));
                                });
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
                let (export, reopen, close) = egui::CentralPanel::default()
                    .frame(recovery_frame(&palette))
                    .show(ui, |ui| {
                        ui.heading(ui_text("The workspace operation worker stopped."));
                        if let Some(detail) = detail {
                            ui.colored_label(palette.danger, detail);
                        }
                        ui.label(ui_text(
                            "Export a recovery copy of the visible draft before reopening or closing.",
                        ));
                        let export = action_button(
                            ui,
                            &ui_text("Export recovery copy"),
                            ButtonStyle::Primary,
                            None,
                            &palette,
                        )
                        .clicked();
                        let reopen = action_button(
                            ui,
                            &ui_text("Reopen profile"),
                            ButtonStyle::Small,
                            None,
                            &palette,
                        )
                        .clicked();
                        let (close_label, close_style) = if unsaved && !exported {
                            (
                                "Close and discard unsaved changes",
                                ButtonStyle::Danger,
                            )
                        } else {
                            ("Close", ButtonStyle::Small)
                        };
                        let close = action_button(
                            ui,
                            &ui_text(close_label),
                            close_style,
                            None,
                            &palette,
                        )
                        .clicked();
                        (export, reopen, close)
                    })
                    .inner;
                if export {
                    self.apply_recovery_action(super::temporary_workspace::RecoveryAction::Export);
                    ctx.request_repaint();
                } else if reopen {
                    if unsaved && !exported {
                        self.recovery_message =
                            Some(ui_text("Export your recovery copy before reopening."));
                    } else {
                        let local = self.desktop_session.open_local();
                        self.shutdown.active = None;
                        self.recovery_message = None;
                        self.install_local_session(local);
                    }
                    ctx.request_repaint();
                } else if close {
                    self.shutdown.closed = true;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
            Some(Phase::ConfirmTemporaryDiscard) => {
                let (keep_editing, export, discard) = egui::CentralPanel::default()
                    .frame(recovery_frame(&palette))
                    .show(ui, |ui| {
                        ui.heading(ui_text("Temporary changes will be lost."));
                        let keep = action_button(
                            ui,
                            &ui_text("Keep editing"),
                            ButtonStyle::Primary,
                            None,
                            &palette,
                        )
                        .clicked();
                        let export = action_button(
                            ui,
                            &ui_text("Export recovery copy"),
                            ButtonStyle::Small,
                            None,
                            &palette,
                        )
                        .clicked();
                        let discard = action_button(
                            ui,
                            &ui_text("Close and discard temporary changes"),
                            ButtonStyle::Danger,
                            None,
                            &palette,
                        )
                        .clicked();
                        (keep, export, discard)
                    })
                    .inner;
                if keep_editing || export {
                    self.shutdown.active = None;
                    if export {
                        self.apply_recovery_action(
                            super::temporary_workspace::RecoveryAction::Export,
                        );
                    }
                    ctx.request_repaint();
                } else if discard {
                    self.shutdown.active = None;
                    self.shutdown.closed = true;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
            Some(Phase::Failed(detail)) => {
                let (keep_editing, retry_catalog) = egui::CentralPanel::default()
                    .frame(recovery_frame(&palette))
                    .show(ui, |ui| {
                        ui.heading(ui_text("Could not finish saving."));
                        ui.colored_label(palette.danger, detail);
                        let keep = action_button(
                            ui,
                            &ui_text("Keep editing"),
                            ButtonStyle::Primary,
                            None,
                            &palette,
                        )
                        .clicked();
                        let retry = self.session.catalog().save_error().is_some()
                            && action_button(
                                ui,
                                &ui_text("Retry catalog save"),
                                ButtonStyle::Small,
                                None,
                                &palette,
                            )
                            .clicked();
                        (keep, retry)
                    })
                    .inner;
                if keep_editing {
                    if self
                        .shutdown
                        .active
                        .take()
                        .is_some_and(|active| matches!(active.intent, Departure::ChangeClient(_)))
                    {
                        self.cancel_client_transition_status();
                    }
                    ctx.request_repaint();
                } else if retry_catalog {
                    if let Some(active) = &mut self.shutdown.active {
                        active.catalog_retried = false;
                    }
                    self.shutdown.set_phase(Phase::Starting);
                    ctx.request_repaint();
                }
            }
            _ => {
                egui::CentralPanel::default()
                    .frame(recovery_frame(&palette))
                    .show(ui, |ui| {
                        let label = match self.shutdown.active.as_ref().map(|active| &active.intent)
                        {
                            Some(Departure::Workspace(operation)) => operation.waiting_label(),
                            Some(Departure::ChangeClient(_)) => {
                                "Saving before changing connection…"
                            }
                            _ => "Saving before closing…",
                        };
                        ui.label(ui_text(label));
                    });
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
                        let summary =
                            crate::i18n::ui_text("Could not save the local workspace catalog.");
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
                        self.shutdown.set_phase(Phase::Failed(crate::i18n::ui_text(
                            "The persistence worker stopped.",
                        )));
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
        self.shutdown.set_phase(Phase::Failed(crate::i18n::ui_text(
            "Saving did not finish in time.",
        )));
        false
    }
}

fn recovery_frame(palette: &Palette) -> egui::Frame {
    egui::Frame::NONE
        .fill(palette.content)
        .inner_margin(egui::Margin::symmetric(SPACE_24 as i8, SPACE_24 as i8))
}
