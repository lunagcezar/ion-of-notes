//! Adapt editor saves and storage acknowledgments to departure readiness.

use std::sync::mpsc::TryRecvError;

use super::super::app::IonOfNotesApp;
use super::state::{DeparturePendingReason, DepartureReadiness, Phase};
use crate::app::{DesktopApi, desktop_session::DesktopStorageMode};
use crate::i18n::ui_text;

impl IonOfNotesApp {
    /// Observable reason an in-progress departure is still pending, or `None`
    /// when no departure is waiting. Tests use this to report the exact stage
    /// that failed instead of only a generic screen message.
    pub fn pending_departure_reason(&self) -> Option<DeparturePendingReason> {
        self.shutdown.pending_departure_reason()
    }

    pub(super) fn departure_readiness(
        &mut self,
        ctx: &egui::Context,
        now: f64,
        deadline: f64,
    ) -> DepartureReadiness {
        self.session.catalog_mut().poll_publication();
        if self.server.account_operations.is_pending() {
            return DepartureReadiness::Pending(DeparturePendingReason::AccountOperation);
        }
        if self.e2ee.editor.dirty() || self.e2ee.editor.pending_write() {
            if now >= deadline {
                return DepartureReadiness::Failed(ui_text("Saving did not finish in time."));
            }
            if let Some(error) = self
                .e2ee
                .editor
                .save_blocker()
                .or_else(|| self.e2ee.editor.error())
            {
                return DepartureReadiness::Failed(error);
            }
            self.save_encrypted_editor(ctx, super::super::e2ee::editor::SaveIntent::Flush);
            if self.e2ee.editor.pending_write() {
                return DepartureReadiness::Pending(DeparturePendingReason::RemoteCommit);
            }
            if self.e2ee.editor.dirty() {
                return DepartureReadiness::Pending(DeparturePendingReason::LocalEdits);
            }
        }
        if matches!(self.storage_mode, DesktopStorageMode::Temporary { .. }) {
            return DepartureReadiness::Ready;
        }
        if now >= deadline {
            return DepartureReadiness::Failed(ui_text("Saving did not finish in time."));
        }
        if self.shutdown.is_closing() && self.video_job.is_some() {
            return DepartureReadiness::Pending(DeparturePendingReason::VideoOperation);
        }
        if let Some(error) = &self.saves.request_error {
            return DepartureReadiness::Failed(error.clone());
        }
        self.commit_edits(now, true);
        if let Some(error) = &self.saves.request_error {
            return DepartureReadiness::Failed(error.clone());
        }
        let workspace_operation = self.shutdown.has_workspace_operation();
        if !workspace_operation && self.saves.catalog_candidate.is_some() {
            return match self.saves.local.failure() {
                Some(error) => DepartureReadiness::Failed(error.to_owned()),
                None => DepartureReadiness::Pending(DeparturePendingReason::CatalogPublication),
            };
        }
        if self.session.catalog().has_pending_publication() {
            return DepartureReadiness::Pending(DeparturePendingReason::CatalogPublication);
        }
        if !workspace_operation
            && let Some(error) = self.session.catalog().save_error().map(str::to_owned)
        {
            if self.shutdown.take_catalog_retry() {
                self.session.catalog_mut().submit_retry();
                return DepartureReadiness::Pending(DeparturePendingReason::CatalogPublication);
            }
            let summary = ui_text("Could not save the local workspace catalog.");
            return DepartureReadiness::Failed(format!("{summary} {error}"));
        }
        if self.remote_commit_busy() {
            return DepartureReadiness::Pending(DeparturePendingReason::RemoteCommit);
        }
        if self.remote.crdt_updates_in_flight > 0 || !self.pending_crdt.is_empty() {
            return DepartureReadiness::Pending(DeparturePendingReason::CrdtAcknowledgment);
        }
        if !self.last_committed.diff(&self.workspace).is_empty() {
            return DepartureReadiness::Pending(DeparturePendingReason::LocalEdits);
        }
        let DesktopApi::Local(server) = self.session.client().api() else {
            return DepartureReadiness::Ready;
        };
        match server.begin_persistence_barrier() {
            Ok(Some(result)) => DepartureReadiness::LocalBarrier(result),
            Ok(None) => DepartureReadiness::Ready,
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                DepartureReadiness::Pending(DeparturePendingReason::LocalPersistence)
            }
            Err(error) => DepartureReadiness::Failed(error.to_string()),
        }
    }

    pub(super) fn departure_barrier_readiness(&mut self, now: f64) -> DepartureReadiness {
        let Some(Phase::WaitingForLocal { deadline, result }) = self.shutdown.phase() else {
            return DepartureReadiness::Pending(DeparturePendingReason::LocalPersistence);
        };
        match result.try_recv() {
            Ok(Ok(_)) => DepartureReadiness::Ready,
            Ok(Err(error)) => {
                let detail = error.to_string();
                self.saves.local.remember_failure(detail.clone());
                DepartureReadiness::Failed(detail)
            }
            Err(TryRecvError::Disconnected) => {
                DepartureReadiness::Failed(ui_text("The persistence worker stopped."))
            }
            Err(TryRecvError::Empty) => {
                if now < *deadline {
                    DepartureReadiness::Pending(DeparturePendingReason::LocalPersistence)
                } else {
                    DepartureReadiness::Failed(ui_text("Saving did not finish in time."))
                }
            }
        }
    }
}
