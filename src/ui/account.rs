//! Desktop account form state and commands.

use crate::auth::AccountProfile;
use crate::client::{Client, ClientError};
use crate::model::ProfileAvatar;
use crate::server::RequestTransport;
use std::sync::{Arc, Mutex};

#[derive(Debug, Clone)]
pub(super) enum AccountAction {
    Load,
    Rename(String),
    Avatar(Option<ProfileAvatar>),
    Revoke(Option<String>),
    EmailNotifications(bool),
    WeeklyDigest(bool),
    PageUpdateDigest(bool),
    FollowPage(String, bool),
    TestEmail,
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
            Self::Avatar(avatar) => client.set_profile_avatar(avatar)?,
            Self::Revoke(id) => client.revoke_other_sessions(id.as_deref())?,
            Self::EmailNotifications(enabled) => client.set_email_notifications(enabled)?,
            Self::WeeklyDigest(enabled) => client.set_weekly_digest(enabled)?,
            Self::PageUpdateDigest(enabled) => client.set_page_update_digest(enabled)?,
            Self::FollowPage(page, enabled) => client.set_page_follow(&page, enabled)?,
            Self::TestEmail => {
                client.send_test_email()?;
            }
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
    pub email_refresh_at: Option<std::time::Instant>,
}

#[derive(Clone, Default)]
pub(super) struct AccountView {
    pub profile: Option<Arc<AccountProfile>>,
    pub avatar: Option<egui::TextureHandle>,
    pub name: String,
    pub confirm_open: bool,
    pub confirmation: String,
    pub busy: bool,
    pub error: Option<String>,
}

pub(super) fn load_avatar(ctx: &egui::Context, avatar: &ProfileAvatar) -> egui::TextureHandle {
    let side = ProfileAvatar::SIDE;
    let mut rgba = avatar.rgba();
    let radius = side as f32 / 2.0;
    for (index, pixel) in rgba.chunks_exact_mut(4).enumerate() {
        let x = index % side;
        let y = index / side;
        let distance = (x as f32 + 0.5 - radius).hypot(y as f32 + 0.5 - radius);
        let coverage = (radius + 0.5 - distance).clamp(0.0, 1.0);
        pixel[3] = (f32::from(pixel[3]) * coverage).round() as u8;
    }
    let image = egui::ColorImage::from_rgba_unmultiplied([side, side], &rgba);
    ctx.load_texture("account_avatar", image, egui::TextureOptions::LINEAR)
}

pub(super) fn paint_avatar(
    account: &AccountView,
    painter: &egui::Painter,
    rect: egui::Rect,
    name: &str,
    palette: &super::palette::Palette,
) {
    if let Some(avatar) = &account.avatar {
        painter.image(
            avatar.id(),
            rect,
            egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0)),
            egui::Color32::WHITE,
        );
    } else {
        super::widgets::avatar_in_rect(
            painter,
            rect,
            name,
            "A",
            super::constants::FONT_CAPTION,
            palette,
        );
    }
}
