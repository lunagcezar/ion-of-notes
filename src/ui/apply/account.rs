use crate::app::DesktopApi;
use crate::auth::AccountProfile;
use crate::client::{Client, ClientError};
use std::sync::Arc;

use super::super::account::AccountAction;
use super::super::app::NotionApp;
use super::super::commands::Command;

impl NotionApp {
    pub(super) fn start_account_action(&mut self, action: AccountAction) {
        let account = &mut self.settings.account;
        if account.view.busy {
            return;
        }
        account.view.error = None;
        if let DesktopApi::Remote(remote) = self.client.api() {
            let rest = remote.rest();
            let token = rest.token().to_string();
            let slot = Arc::clone(&account.slot);
            account.view.busy = true;
            std::thread::spawn(move || {
                let result = action.execute(&mut Client::with_token(rest, token));
                if let Ok(mut pending) = slot.lock() {
                    *pending = Some(result);
                }
            });
        } else {
            let result = action.execute(&mut self.client);
            self.finish_account_action(result);
        }
    }

    pub(in crate::ui) fn poll_account(&mut self, ctx: &egui::Context) {
        let result = self
            .settings
            .account
            .slot
            .lock()
            .ok()
            .and_then(|mut slot| slot.take());
        if let Some(result) = result {
            self.finish_account_action(result);
        } else if self.settings.account.view.busy {
            ctx.request_repaint_after(std::time::Duration::from_millis(80));
        } else if self.settings.open
            && self.settings.account.view.profile.is_none()
            && self.settings.account.view.error.is_none()
        {
            self.start_account_action(AccountAction::Load);
            ctx.request_repaint();
        }
    }

    fn finish_account_action(&mut self, result: Result<Option<AccountProfile>, ClientError>) {
        let account = &mut self.settings.account.view;
        account.busy = false;
        match result {
            Ok(Some(profile)) => {
                account.name = profile.name.clone();
                account.profile = Some(profile);
            }
            Ok(None) => {
                self.apply_server(Command::DisconnectServer);
                self.settings.page = "Server".into();
                self.server.status = Some("Your account was deleted.".into());
            }
            Err(ClientError::Api(error)) => account.error = Some(error.message.clone()),
            Err(error) => account.error = Some(error.to_string()),
        }
    }
}
