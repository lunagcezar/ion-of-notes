//! Background remote account mutations and their session ownership (spec-418).

use std::sync::mpsc::Receiver;

use crate::app::RemoteAccountOutcome;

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

pub(super) struct AccountJob {
    pub session: String,
    pub purpose: AccountJobPurpose,
    pub receiver: Receiver<RemoteAccountOutcome>,
}
