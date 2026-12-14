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
            let is_preview = matches!(notice, Notice::Test);
            if !is_preview && preferences.comment_attention && !ctx.input(|input| input.focused) {
                ctx.send_viewport_cmd(egui::ViewportCommand::RequestUserAttention(
                    egui::UserAttentionType::Informational,
                ));
            }
            if is_preview || preferences.comment_banners {
                self.current = Some((notice, now + 6.0));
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
