//! Coordination rules for departure and workspace-operation state.

use super::super::workspace_operation::WorkspaceOperation;
use super::state::{
    ClientTransition, Departure, DeparturePendingReason, DepartureReadiness, PendingDeparture,
    Phase,
};

#[derive(Default)]
pub(in crate::ui) struct Shutdown {
    pub(super) active: Option<PendingDeparture>,
    pub(super) closed: bool,
}

impl Shutdown {
    pub(in crate::ui) fn is_active(&self) -> bool {
        self.active.is_some() || self.closed
    }

    pub(in crate::ui) fn has_workspace_operation(&self) -> bool {
        self.active
            .as_ref()
            .is_some_and(|active| matches!(active.intent, Departure::Workspace(_)))
    }

    pub(in crate::ui) fn has_video_operation(&self) -> bool {
        self.active.as_ref().is_some_and(|active| {
            matches!(
                active.intent,
                Departure::Workspace(WorkspaceOperation::Video(_))
            )
        })
    }

    pub(super) fn is_closing(&self) -> bool {
        self.active
            .as_ref()
            .is_some_and(|active| matches!(active.intent, Departure::Close))
    }

    pub(in crate::ui) fn owns_workspace_handles(&self) -> bool {
        matches!(
            self.phase(),
            Some(Phase::Working(_) | Phase::WorkerStopped { .. })
        )
    }

    pub(in crate::ui) fn mark_recovery_exported(&mut self) {
        if let Some(active) = &mut self.active
            && let Phase::WorkerStopped { exported } = &mut active.phase
        {
            *exported = true;
        }
    }

    pub(super) fn phase(&self) -> Option<&Phase> {
        self.active.as_ref().map(|active| &active.phase)
    }

    pub(super) fn set_phase(&mut self, phase: Phase) {
        if let Some(active) = &mut self.active {
            active.phase = phase;
        }
    }

    pub(super) fn apply_departure_readiness(
        &mut self,
        readiness: DepartureReadiness,
        deadline: f64,
    ) {
        let next = match readiness {
            DepartureReadiness::Pending(reason) => {
                if let Some(active) = &mut self.active {
                    active.pending_reason = Some(reason);
                }
                return;
            }
            DepartureReadiness::LocalBarrier(result) => {
                if let Some(active) = &mut self.active {
                    active.pending_reason = Some(DeparturePendingReason::LocalPersistence);
                }
                Phase::WaitingForLocal { deadline, result }
            }
            DepartureReadiness::Failed(error) => Phase::Failed(error),
            DepartureReadiness::Ready => {
                if let Some(active) = &mut self.active {
                    active.pending_reason = None;
                }
                Phase::Ready
            }
        };
        self.set_phase(next);
    }

    pub(super) fn pending_departure_reason(&self) -> Option<DeparturePendingReason> {
        self.active
            .as_ref()
            .and_then(|active| active.pending_reason)
    }

    pub(super) fn take_catalog_retry(&mut self) -> bool {
        self.active
            .as_mut()
            .is_some_and(|active| !std::mem::replace(&mut active.catalog_retried, true))
    }

    pub(super) fn begin_close(&mut self, phase: Phase) {
        self.active = Some(PendingDeparture::new(Departure::Close, phase, false, false));
    }

    pub(super) fn begin_client_transition(&mut self, transition: ClientTransition) -> bool {
        if self.is_active() {
            return false;
        }
        self.active = Some(PendingDeparture::new(
            Departure::ChangeClient(transition),
            Phase::Starting,
            false,
            false,
        ));
        true
    }

    pub(super) fn begin_workspace_operation(&mut self, operation: WorkspaceOperation) -> bool {
        if self.is_active() {
            return false;
        }
        self.active = Some(PendingDeparture::new(
            Departure::Workspace(operation),
            Phase::Starting,
            false,
            false,
        ));
        true
    }

    pub(super) fn take_active(&mut self) -> Option<PendingDeparture> {
        self.active.take()
    }

    pub(super) fn cancel_active(&mut self) {
        self.active = None;
    }

    pub(super) fn reset_catalog_retry(&mut self) {
        if let Some(active) = &mut self.active {
            active.catalog_retried = false;
        }
    }
}
