//! Background account operation controller (spec 468).
//!
//! Owns the active remote account job, immutable submitted values, session
//! identity, duplicate prevention, completion policy and departure visibility.
//! Rendering consumes only the narrow [`AccountOperationView`].

use std::sync::mpsc::Receiver;

use crate::app::RemoteAccountOutcome;
use crate::ui::app::ServerCredentials;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum AccountOperationAction {
    ChangePassword,
    ResetPassword,
    Register,
}

impl AccountOperationAction {
    pub(super) fn busy_label(self) -> &'static str {
        match self {
            Self::ChangePassword => "Changing password...",
            Self::ResetPassword => "Resetting member password...",
            Self::Register => "Creating account...",
        }
    }
}

/// Narrow rendering projection of the account operation controller.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct AccountOperationView {
    pub(super) busy: bool,
    pub(super) action: Option<AccountOperationAction>,
}

pub(super) enum AccountJobPurpose {
    ChangePassword {
        url: String,
        email: String,
        new_password: String,
    },
    ResetPassword,
    Register {
        url: String,
        email: String,
        password: String,
    },
}

impl AccountJobPurpose {
    pub(super) fn action(&self) -> AccountOperationAction {
        match self {
            Self::ChangePassword { .. } => AccountOperationAction::ChangePassword,
            Self::ResetPassword => AccountOperationAction::ResetPassword,
            Self::Register { .. } => AccountOperationAction::Register,
        }
    }

    /// Clear sensitive submitted or draft credentials according to the
    /// operation's completion policy.
    pub(super) fn clear_sensitive(&self, credentials: &mut ServerCredentials) {
        match self {
            Self::ChangePassword { .. } => {
                credentials.current_password.clear();
                credentials.new_password.clear();
                credentials.confirm_password.clear();
            }
            Self::ResetPassword => {
                credentials.reset_password.clear();
            }
            Self::Register { .. } => {
                credentials.password.clear();
                credentials.invite_token.clear();
            }
        }
    }
}

pub(super) struct AccountJob {
    pub(super) session: String,
    pub(super) purpose: AccountJobPurpose,
    pub(super) receiver: Receiver<RemoteAccountOutcome>,
}

pub(super) enum AccountPoll {
    Idle,
    StaleSession,
    WorkerStopped {
        purpose: AccountJobPurpose,
    },
    Completed {
        purpose: AccountJobPurpose,
        outcome: RemoteAccountOutcome,
    },
}

#[derive(Default)]
pub(super) struct AccountOperations {
    job: Option<AccountJob>,
}

impl AccountOperations {
    pub(super) fn is_pending(&self) -> bool {
        self.job.is_some()
    }

    pub(super) fn blocks(&self, server_busy: bool) -> bool {
        server_busy || self.is_pending()
    }

    pub(super) fn action(&self) -> Option<AccountOperationAction> {
        self.job.as_ref().map(|job| job.purpose.action())
    }

    pub(super) fn view(&self, server_busy: bool) -> AccountOperationView {
        AccountOperationView {
            busy: self.blocks(server_busy),
            action: self.action(),
        }
    }

    /// Admit one background operation, rejecting duplicates.
    pub(super) fn submit(&mut self, job: AccountJob) -> bool {
        if self.job.is_some() {
            return false;
        }
        self.job = Some(job);
        true
    }

    /// Abandon a job when its session is intentionally replaced (disconnect/logout).
    pub(super) fn discard(&mut self) {
        self.job = None;
    }

    /// Poll the active job and preserve the session ownership boundary.
    pub(super) fn poll(&mut self, current_session: &str) -> AccountPoll {
        let Some(job) = &self.job else {
            return AccountPoll::Idle;
        };
        let outcome = match job.receiver.try_recv() {
            Ok(outcome) => Some(outcome),
            Err(std::sync::mpsc::TryRecvError::Empty) => return AccountPoll::Idle,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => None,
        };
        let job = self.job.take().expect("checked account job");
        if job.session != current_session {
            return AccountPoll::StaleSession;
        }
        match outcome {
            Some(outcome) => AccountPoll::Completed {
                purpose: job.purpose,
                outcome,
            },
            None => AccountPoll::WorkerStopped {
                purpose: job.purpose,
            },
        }
    }
}
