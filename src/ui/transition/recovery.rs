//! Apply recovery and departure choices to the desktop state.

use super::super::app::IonOfNotesApp;
use super::super::temporary_workspace::RecoveryAction;
use super::presentation::{
    DelayedChoice, FailedChoice, TemporaryDiscardChoice, WorkerStoppedChoice,
};

impl IonOfNotesApp {
    pub(super) fn apply_delayed_choice(&mut self, choice: DelayedChoice, ctx: &egui::Context) {
        match choice {
            DelayedChoice::None => {}
            DelayedChoice::KeepWaiting => ctx.request_repaint(),
            DelayedChoice::Export => {
                self.apply_recovery_action(RecoveryAction::Export);
            }
            DelayedChoice::CloseAfter => self.request_close(ctx),
        }
    }

    pub(super) fn apply_worker_stopped_choice(
        &mut self,
        choice: WorkerStoppedChoice,
        unsaved: bool,
        exported: bool,
        ctx: &egui::Context,
    ) {
        match choice {
            WorkerStoppedChoice::None => {}
            WorkerStoppedChoice::Export => {
                self.apply_recovery_action(RecoveryAction::Export);
                ctx.request_repaint();
            }
            WorkerStoppedChoice::Reopen => {
                if unsaved && !exported {
                    self.recovery_message = Some(crate::i18n::ui_text(
                        "Export your recovery copy before reopening.",
                    ));
                } else {
                    self.reopen_profile_after_worker_stop();
                }
                ctx.request_repaint();
            }
            WorkerStoppedChoice::Close => {
                self.shutdown.closed = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }

    fn reopen_profile_after_worker_stop(&mut self) {
        let local = self.desktop_session.open_local();
        self.shutdown.cancel_active();
        self.recovery_message = None;
        self.install_local_session(local);
    }

    pub(super) fn apply_temporary_discard_choice(
        &mut self,
        choice: TemporaryDiscardChoice,
        ctx: &egui::Context,
    ) {
        match choice {
            TemporaryDiscardChoice::None => {}
            TemporaryDiscardChoice::KeepEditing | TemporaryDiscardChoice::Export => {
                self.shutdown.cancel_active();
                if matches!(choice, TemporaryDiscardChoice::Export) {
                    self.apply_recovery_action(RecoveryAction::Export);
                }
                ctx.request_repaint();
            }
            TemporaryDiscardChoice::Discard => {
                self.shutdown.cancel_active();
                self.shutdown.closed = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }

    pub(super) fn apply_failed_choice(&mut self, choice: FailedChoice, ctx: &egui::Context) {
        match choice {
            FailedChoice::None => {}
            FailedChoice::KeepEditing => {
                if self.shutdown.take_active().is_some_and(|active| {
                    matches!(active.intent, super::state::Departure::ChangeClient(_))
                }) {
                    self.cancel_client_transition_status();
                }
                ctx.request_repaint();
            }
            FailedChoice::RetryCatalog => {
                self.shutdown.reset_catalog_retry();
                self.shutdown.set_phase(super::state::Phase::Starting);
                ctx.request_repaint();
            }
        }
    }
}
