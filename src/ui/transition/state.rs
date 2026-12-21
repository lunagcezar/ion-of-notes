//! States, intents and timing for desktop departures and workspace operations.

use std::sync::mpsc::Receiver;
use std::time::Duration;

use super::super::workspace_operation::{WorkspaceOperation, WorkspaceOutcome};
use crate::app::desktop_session::{ServerConnection, WorkspaceCompletion};
use crate::server::DurableRevision;

pub(super) const SAVE_DEADLINE: Duration = Duration::from_secs(30);
pub(super) const OPERATION_DELAY_DEADLINE: Duration = Duration::from_secs(30);
pub(super) const POLL_INTERVAL: Duration = Duration::from_millis(30);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum OperationProgress {
    Running,
    Delayed,
}

pub(super) struct WorkingOperation {
    pub(super) receiver: Receiver<WorkspaceCompletion<WorkspaceOutcome>>,
    started_at: f64,
}

impl WorkingOperation {
    pub(super) fn new(
        receiver: Receiver<WorkspaceCompletion<WorkspaceOutcome>>,
        started_at: f64,
    ) -> Self {
        Self {
            receiver,
            started_at,
        }
    }

    pub(super) fn progress(&self, now: f64) -> OperationProgress {
        if now - self.started_at >= OPERATION_DELAY_DEADLINE.as_secs_f64() {
            OperationProgress::Delayed
        } else {
            OperationProgress::Running
        }
    }

    pub(super) fn elapsed_seconds(&self, now: f64) -> u64 {
        (now - self.started_at).max(0.0) as u64
    }
}

pub(in crate::ui) enum ClientTransition {
    Connect(Box<ServerConnection>),
    Disconnect,
    LogOut,
}

pub(super) enum Departure {
    Close,
    ChangeClient(ClientTransition),
    Workspace(WorkspaceOperation),
}

/// Observable reason a departure is still waiting for confirmation. These
/// categories mirror the readiness checks instead of adding a parallel state
/// machine; diagnostics can distinguish remote work from local persistence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeparturePendingReason {
    RemoteCommit,
    CrdtAcknowledgment,
    LocalPersistence,
    CatalogPublication,
    AccountOperation,
    WorkspaceTransition,
    LocalEdits,
    VideoOperation,
}

pub(super) struct PendingDeparture {
    pub(super) intent: Departure,
    pub(super) phase: Phase,
    pub(super) close_after: bool,
    pub(super) catalog_retried: bool,
    pub(super) pending_reason: Option<DeparturePendingReason>,
}

impl PendingDeparture {
    pub(super) fn new(
        intent: Departure,
        phase: Phase,
        close_after: bool,
        catalog_retried: bool,
    ) -> Self {
        Self {
            intent,
            phase,
            close_after,
            catalog_retried,
            pending_reason: None,
        }
    }
}

pub(super) enum Phase {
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

pub(super) enum DepartureReadiness {
    Pending(DeparturePendingReason),
    LocalBarrier(Receiver<std::io::Result<Option<DurableRevision>>>),
    Failed(String),
    Ready,
}
