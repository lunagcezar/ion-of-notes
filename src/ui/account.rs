//! Desktop account form state and commands.

use crate::auth::AccountProfile;
use crate::client::{Client, ClientError};
use crate::server::RequestTransport;
use std::sync::{Arc, Mutex};

#[derive(Debug, Clone)]
pub(super) enum AccountAction {
    Load,
    Rename(String),
    Revoke(Option<String>),
    EmailNotifications(bool),
    Delete(String),
}

impl AccountAction {
    pub(super) fn execute(
        self,
        client: &mut Client<impl RequestTransport>,
    ) -> Result<Option<AccountProfile>, ClientError> {
        match self {
            Self::Load => {}
            Self::Rename(name) => client.set_preferred_name(&name)?,
            Self::Revoke(id) => client.revoke_other_sessions(id.as_deref())?,
            Self::EmailNotifications(enabled) => client.set_email_notifications(enabled)?,
            Self::Delete(email) => {
                client.delete_own_account(&email)?;
                return Ok(None);
            }
        }
        client.account_profile().map(Some)
    }
}

type ResultSlot = Arc<Mutex<Option<Result<Option<AccountProfile>, ClientError>>>>;

#[derive(Default)]
pub(super) struct AccountState {
    pub view: AccountView,
    pub slot: ResultSlot,
}

#[derive(Clone, Default)]
pub(super) struct AccountView {
    pub profile: Option<AccountProfile>,
    pub name: String,
    pub confirm_open: bool,
    pub confirmation: String,
    pub busy: bool,
    pub error: Option<String>,
}
