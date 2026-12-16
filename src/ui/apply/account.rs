use crate::app::DesktopApi;
use crate::auth::{AccountProfile, EmailTestStatus};
use crate::client::{Client, ClientError};
use crate::ui::commands::ServerCommand;
use std::sync::Arc;
use std::time::{Duration, Instant};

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
        } else if (self.settings.open || self.remote.is_remote())
            && self.settings.account.view.profile.is_none()
            && self.settings.account.view.error.is_none()
        {
            self.start_account_action(AccountAction::Load);
            ctx.request_repaint();
        } else if self.settings.open
            && self.settings.page == "Notifications"
            && self.settings.account.view.error.is_none()
            && let Some(refresh_at) = self.settings.account.email_refresh_at
        {
            if refresh_at <= Instant::now() {
                self.settings.account.email_refresh_at = None;
                self.start_account_action(AccountAction::Load);
                ctx.request_repaint();
            } else {
                ctx.request_repaint_after(refresh_at.saturating_duration_since(Instant::now()));
            }
        }
        let account = &mut self.settings.account.view;
        if account.avatar.is_none()
            && let Some(avatar) = account
                .profile
                .as_ref()
                .and_then(|profile| profile.avatar.as_ref())
        {
            account.avatar = Some(super::super::account::load_avatar(ctx, avatar));
        }
    }

    fn finish_account_action(&mut self, result: Result<Option<AccountProfile>, ClientError>) {
        self.settings.account.email_refresh_at = None;
        let account = &mut self.settings.account.view;
        account.busy = false;
        match result {
            Ok(Some(profile)) => {
                if profile.email_test == Some(EmailTestStatus::Queued) {
                    self.settings.account.email_refresh_at =
                        Some(Instant::now() + Duration::from_secs(2));
                }
                account.name = profile.name.clone();
                if account
                    .profile
                    .as_ref()
                    .and_then(|current| current.avatar.as_ref())
                    != profile.avatar.as_ref()
                {
                    account.avatar = None;
                }
                account.profile = Some(Arc::new(profile));
            }
            Ok(None) => {
                self.apply_server(ServerCommand::DisconnectServer);
                self.settings.page = "Server".into();
                self.server.status = Some("Your account was deleted.".into());
            }
            Err(ClientError::Api(error)) => account.error = Some(error.message.clone()),
            Err(error) => account.error = Some(error.to_string()),
        }
    }

    pub(super) fn pick_account_avatar(&mut self) {
        let Some(path) = super::super::image_asset::pick_file() else {
            return;
        };
        let side = crate::model::ProfileAvatar::SIDE as u32;
        let result = super::super::image_asset::read_file(&path, 128).and_then(|image| {
            let raster = image::load_from_memory_with_format(&image.png, image::ImageFormat::Png)
                .map_err(|error| error.to_string())?
                .resize_to_fill(side, side, image::imageops::FilterType::Lanczos3)
                .into_rgba8();
            crate::model::ProfileAvatar::from_rgba(raster.as_raw()).map_err(str::to_string)
        });
        match result {
            Ok(avatar) => self.start_account_action(AccountAction::Avatar(Some(avatar))),
            Err(error) => self.settings.account.view.error = Some(error),
        }
    }
}
