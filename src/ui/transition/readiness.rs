//! Adapt editor saves and storage acknowledgments to departure readiness.

use std::sync::mpsc::TryRecvError;

use super::super::app::IonOfNotesApp;
use super::state::{DepartureReadiness, Phase};
use crate::app::{DesktopApi, desktop_session::DesktopStorageMode};
use crate::i18n::ui_text;

impl IonOfNotesApp {
    pub(super) fn departure_readiness(&mut self, now: f64, deadline: f64) -> DepartureReadiness {
        self.session.catalog_mut().poll_publication();
        if self.server.account_operations.is_pending() {
            return DepartureReadiness::Pending;
        }
        if matches!(self.storage_mode, DesktopStorageMode::Temporary { .. }) {
            return DepartureReadiness::Ready;
        }
        if let DepartureReadiness::Failed(error) = deadline_readiness(now, deadline) {
            return DepartureReadiness::Failed(error);
        }
        if self.shutdown.is_closing() && self.video_job.is_some() {
            return DepartureReadiness::Pending;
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
                None => DepartureReadiness::Pending,
            };
        }
        if self.session.catalog().has_pending_publication() {
            return DepartureReadiness::Pending;
        }
        if !workspace_operation
            && let Some(error) = self.session.catalog().save_error().map(str::to_owned)
        {
            if self.shutdown.take_catalog_retry() {
                self.session.catalog_mut().submit_retry();
                return DepartureReadiness::Pending;
            }
            let summary = ui_text("Could not save the local workspace catalog.");
            return DepartureReadiness::Failed(format!("{summary} {error}"));
        }
        if self.remote_commit_busy()
            || self.remote.crdt_updates_in_flight > 0
            || !self.pending_crdt.is_empty()
            || !self.last_committed.diff(&self.workspace).is_empty()
        {
            return DepartureReadiness::Pending;
        }
        let DesktopApi::Local(server) = self.session.client().api() else {
            return DepartureReadiness::Ready;
        };
        match server.begin_persistence_barrier() {
            Ok(Some(result)) => DepartureReadiness::LocalBarrier(result),
            Ok(None) => DepartureReadiness::Ready,
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                DepartureReadiness::Pending
            }
            Err(error) => DepartureReadiness::Failed(error.to_string()),
        }
    }

    pub(super) fn departure_barrier_readiness(&mut self, now: f64) -> DepartureReadiness {
        let Some(Phase::WaitingForLocal { deadline, result }) = self.shutdown.phase() else {
            return DepartureReadiness::Pending;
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
            Err(TryRecvError::Empty) => deadline_readiness(now, *deadline),
        }
    }
}

fn deadline_readiness(now: f64, deadline: f64) -> DepartureReadiness {
    if now < deadline {
        DepartureReadiness::Pending
    } else {
        DepartureReadiness::Failed(ui_text("Saving did not finish in time."))
    }
}
