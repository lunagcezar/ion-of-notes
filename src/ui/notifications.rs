//! Desktop presentation and attention requests for incoming comments.

use super::commands::Command;
use super::constants::{SPACE_8, SPACE_16, SPACE_32};
use super::device_preferences::DevicePreferences;
use super::palette::Palette;
use super::widgets::popover_frame;
use crate::model::Workspace;

enum Notice {
    Test,
    Comment(String),
    System(String),
}

#[derive(Default)]
pub(super) struct Notifications {
    pending: Option<Notice>,
    current: Option<(Notice, f64)>,
}

impl Notifications {
    pub(super) fn preview(&mut self) {
        self.pending = Some(Notice::Test);
    }

    pub(super) fn comment(&mut self, page: String) {
        self.pending = Some(Notice::Comment(page));
    }

    pub(super) fn dismiss(&mut self) {
        self.current = None;
    }

    fn system(&mut self, message: String) {
        if self.pending.is_none() {
            self.pending = Some(Notice::System(message));
        }
    }

    pub(super) fn render(
        &mut self,
        ctx: &egui::Context,
        workspace: &Workspace,
        preferences: &DevicePreferences,
        palette: &Palette,
        commands: &mut Vec<Command>,
    ) {
        let now = ctx.input(|input| input.time);
        if let Some(notice) = self.pending.take() {
            let is_comment = matches!(notice, Notice::Comment(_));
            if is_comment && preferences.comment_attention && !ctx.input(|input| input.focused) {
                ctx.send_viewport_cmd(egui::ViewportCommand::RequestUserAttention(
                    egui::UserAttentionType::Informational,
                ));
            }
            if !is_comment || preferences.comment_banners {
                let duration = if matches!(notice, Notice::System(_)) {
                    4.0
                } else {
                    6.0
                };
                self.current = Some((notice, now + duration));
            }
        }
        let Some((notice, expires)) = &self.current else {
            return;
        };
        if *expires <= now {
            self.dismiss();
            return;
        }
        ctx.request_repaint_after(std::time::Duration::from_secs_f64(*expires - now));
        egui::Area::new(egui::Id::unique("desktop_notification"))
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::RIGHT_BOTTOM, -egui::Vec2::splat(SPACE_16))
            .show(ctx, |ui| {
                popover_frame(palette).show(ui, |ui| {
                    let (title, description) = match notice {
                        Notice::Test => (
                            "Test notification",
                            Some("Your in-app notifications are working."),
                        ),
                        Notice::Comment(page_id) => (
                            "New comment",
                            workspace.page(page_id).map(|page| page.title.as_str()),
                        ),
                        Notice::System(message) => (message.as_str(), None),
                    };
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.set_max_width(SPACE_32 * 8.0);
                            ui.strong(title);
                            if let Some(description) = description {
                                ui.colored_label(palette.muted, description);
                            }
                        });
                        ui.add_space(SPACE_8);
                        if ui.small_button("Dismiss").clicked() {
                            commands.push(Command::DismissNotification);
                        }
                    });
                });
            });
    }
}

impl super::app::IonOfNotesApp {
    pub(super) fn collect_editor_notifications(&mut self, ctx: &egui::Context) {
        if let Some(message) =
            ctx.data_mut(|data| data.remove_temp::<String>(egui::Id::unique("logout_notice")))
        {
            self.notifications.system(message);
        }
        let saved = self.saves.local.take_saved()
            && self.saves.request_error.is_none()
            && self.session.catalog().save_error().is_none();
        if self.workspace_dialog.is_none()
            && !self.workspace_menu_open
            && !self.page_actions_open
            && self.child_page_draft.is_none()
            && let Some(message) = self.page_status.take()
        {
            self.notifications.system(message);
        } else if saved {
            self.notifications
                .system(crate::i18n::ui_text("Local changes saved."));
        }
    }

    pub(super) fn render_save_feedback(&mut self, ctx: &egui::Context, palette: &Palette) {
        let catalog_error = self.session.catalog().save_error().map(str::to_owned);
        if !self.saves.local.has_feedback()
            && self.saves.request_error.is_none()
            && catalog_error.is_none()
        {
            return;
        }
        let mut retry_catalog = false;
        egui::Area::new(egui::Id::unique("save_feedback"))
            .anchor(
                egui::Align2::RIGHT_BOTTOM,
                egui::vec2(-SPACE_16, -SPACE_32 * 3.0),
            )
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                popover_frame(palette).show(ui, |ui| {
                    self.saves.local.render(ui, palette);
                    if self.saves.request_error.is_some() {
                        ui.label(crate::i18n::ui_text("Could not save all edits. Retrying."));
                    }
                    if let Some(error) = catalog_error {
                        ui.label(crate::i18n::ui_text(
                            "Could not save the local workspace catalog.",
                        ));
                        retry_catalog = ui
                            .button(crate::i18n::ui_text("Retry catalog save"))
                            .on_hover_text(error)
                            .clicked();
                    }
                });
            });
        if retry_catalog {
            self.session.catalog_mut().submit_retry();
            ctx.request_repaint();
        }
    }
}
