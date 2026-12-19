//! Desktop account form state and commands.

use crate::app::DesktopApi;
use crate::auth::{AccountProfile, EmailTestStatus};
use crate::client::{Client, ClientError};
use crate::model::ProfileAvatar;
use crate::server::RequestTransport;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::{Duration, Instant};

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

type AccountResult = Result<Option<AccountProfile>, ClientError>;

#[derive(Default)]
pub(super) struct AccountController {
    pub view: AccountView,
    pending: Option<Receiver<AccountResult>>,
    email_refresh_at: Option<Instant>,
}

#[derive(PartialEq, Eq)]
pub(super) enum AccountOutcome {
    Unchanged,
    Deleted,
}

impl AccountController {
    pub(super) fn start(
        &mut self,
        client: &mut Client<DesktopApi>,
        action: AccountAction,
    ) -> AccountOutcome {
        if self.view.busy {
            return AccountOutcome::Unchanged;
        }
        self.view.error = None;
        if !client.api().is_remote() {
            let result = action.execute(client);
            return self.finish(result);
        }
        match client
            .api()
            .spawn_remote_job(move |worker| action.execute(worker))
        {
            Ok(Some(pending)) => {
                self.view.busy = true;
                self.pending = Some(pending);
            }
            Ok(None) => {
                self.view.error = Some(crate::i18n::ui_text(
                    "The remote account operation could not start.",
                ));
            }
            Err(error) => self.view.error = Some(error.to_string()),
        }
        AccountOutcome::Unchanged
    }

    pub(super) fn poll(
        &mut self,
        client: &mut Client<DesktopApi>,
        ctx: &egui::Context,
        profile_visible: bool,
        notifications_visible: bool,
    ) -> AccountOutcome {
        let result = match self.pending.as_ref().map(Receiver::try_recv) {
            Some(Ok(result)) => {
                self.pending = None;
                Some(result)
            }
            Some(Err(TryRecvError::Disconnected)) => {
                self.pending = None;
                Some(Err(ClientError::Http(
                    503,
                    crate::i18n::ui_text("The account worker stopped."),
                )))
            }
            _ => None,
        };
        let outcome = if let Some(result) = result {
            self.finish(result)
        } else {
            self.refresh_if_needed(client, ctx, profile_visible, notifications_visible);
            AccountOutcome::Unchanged
        };
        if self.view.avatar.is_none()
            && let Some(avatar) = self
                .view
                .profile
                .as_ref()
                .and_then(|profile| profile.avatar.as_ref())
        {
            self.view.avatar = Some(load_avatar(ctx, avatar));
        }
        outcome
    }

    fn refresh_if_needed(
        &mut self,
        client: &mut Client<DesktopApi>,
        ctx: &egui::Context,
        profile_visible: bool,
        notifications_visible: bool,
    ) {
        if self.view.busy {
            ctx.request_repaint_after(Duration::from_millis(80));
            return;
        }
        if self.view.error.is_some() {
            return;
        }
        if profile_visible && self.view.profile.is_none() {
            self.start(client, AccountAction::Load);
            ctx.request_repaint();
        } else if notifications_visible && let Some(refresh_at) = self.email_refresh_at {
            let delay = refresh_at.saturating_duration_since(Instant::now());
            if delay.is_zero() {
                self.email_refresh_at = None;
                self.start(client, AccountAction::Load);
                ctx.request_repaint();
            } else {
                ctx.request_repaint_after(delay);
            }
        }
    }

    fn finish(&mut self, result: Result<Option<AccountProfile>, ClientError>) -> AccountOutcome {
        self.email_refresh_at = None;
        self.view.busy = false;
        match result {
            Ok(Some(profile)) => {
                if profile.email_test == Some(EmailTestStatus::Queued) {
                    self.email_refresh_at = Some(Instant::now() + Duration::from_secs(2));
                }
                self.view.name = profile.name.clone();
                if self
                    .view
                    .profile
                    .as_ref()
                    .and_then(|current| current.avatar.as_ref())
                    != profile.avatar.as_ref()
                {
                    self.view.avatar = None;
                }
                self.view.profile = Some(Arc::new(profile));
            }
            Ok(None) => return AccountOutcome::Deleted,
            Err(ClientError::Api(error)) => self.view.error = Some(error.message.clone()),
            Err(error) => self.view.error = Some(error.to_string()),
        }
        AccountOutcome::Unchanged
    }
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
    let (pixels, _) = rgba.as_chunks_mut::<4>();
    for (index, pixel) in pixels.iter_mut().enumerate() {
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
