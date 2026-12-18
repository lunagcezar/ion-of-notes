//! Bridge account outcomes to desktop session and file selection actions.

use super::super::account::{AccountAction, AccountOutcome};
use super::super::app::IonOfNotesApp;

impl IonOfNotesApp {
    pub(super) fn start_account_action(&mut self, action: AccountAction) {
        let outcome = self.account.start(self.session.client_mut(), action);
        self.apply_account_outcome(outcome);
    }

    pub(in crate::ui) fn poll_account(&mut self, ctx: &egui::Context) {
        let outcome = self.account.poll(
            self.session.client_mut(),
            ctx,
            self.settings.open || self.remote.is_remote(),
            self.settings.open && self.settings.page == "Notifications",
        );
        self.apply_account_outcome(outcome);
    }

    fn apply_account_outcome(&mut self, outcome: AccountOutcome) {
        if outcome == AccountOutcome::Deleted {
            // Account deletion already invalidated the current credentials.
            self.install_disconnected_session();
            self.settings.page = "Server".into();
            self.server.status = Some(crate::ui::server_status::ServerStatus::AccountDeleted);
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
            Err(error) => self.account.view.error = Some(error),
        }
    }
}
