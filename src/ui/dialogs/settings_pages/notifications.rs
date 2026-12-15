//! Personal notification controls.

use super::super::super::account::AccountAction;
use super::super::super::commands::Command;
use super::super::super::palette::Palette;
use super::super::super::settings_search::SettingsRow;
use super::super::super::view::SettingsView;
use super::controls::{setting_row, setting_switch};
use super::section_heading;
use crate::auth::EmailTestStatus;

pub(in crate::ui::dialogs) fn render_notifications(
    ui: &mut egui::Ui,
    settings: &SettingsView,
    palette: &Palette,
    commands: &mut Vec<Command>,
    rows: &[&SettingsRow],
) {
    if let Some(status) = settings
        .status
        .as_deref()
        .or(settings.account.error.as_deref())
    {
        ui.colored_label(palette.danger, status);
    }
    let mut section = "";
    let mut device = settings.device.clone();
    let account = settings.account.profile.as_ref();
    for row in rows {
        if row.section != section {
            section = row.section;
            section_heading(ui, section, palette);
        }
        let email_test = account.and_then(|profile| profile.email_test);
        let description = if row.id == "email_test" {
            match email_test {
                Some(EmailTestStatus::Queued) => "Waiting for the email provider.",
                Some(EmailTestStatus::Accepted) => {
                    "The provider accepted the message. Check your inbox."
                }
                Some(EmailTestStatus::Rejected) => {
                    "The provider rejected the message. Check the sender and server credentials."
                }
                Some(EmailTestStatus::Unconfirmed) => "The provider did not confirm the request.",
                None => row.description,
            }
        } else {
            row.description
        };
        setting_row(ui, row.title, description, palette, |ui| match row.id {
            "push_comments" => {
                if setting_switch(ui, row, device.comment_attention, palette) {
                    device.comment_attention = !device.comment_attention;
                }
            }
            "in_app" => {
                if setting_switch(ui, row, device.comment_banners, palette) {
                    device.comment_banners = !device.comment_banners;
                }
            }
            "test_notification" => {
                if ui.button("Send test notification").clicked() {
                    commands.push(Command::PreviewNotification);
                }
            }
            "email_activity" | "email_digest" => {
                let digest = row.id == "email_digest";
                let enabled = account.is_some_and(|profile| {
                    if digest {
                        profile.weekly_digest
                    } else {
                        profile.email_notifications
                    }
                });
                let configured = account.is_some_and(|profile| profile.email_delivery_available);
                if configured || enabled {
                    ui.add_enabled_ui(!settings.account.busy, |ui| {
                        if setting_switch(ui, row, enabled, palette) {
                            let action = if digest {
                                AccountAction::WeeklyDigest(!enabled)
                            } else {
                                AccountAction::EmailNotifications(!enabled)
                            };
                            commands.push(Command::Account(action));
                        }
                    });
                } else {
                    ui.colored_label(
                        palette.muted,
                        if settings.account.busy {
                            "Loading…"
                        } else {
                            "Delivery unavailable"
                        },
                    );
                }
            }
            "email_test" => {
                if account.is_some_and(|profile| profile.email_delivery_available) {
                    let queued = email_test == Some(EmailTestStatus::Queued);
                    let button = if queued {
                        "Check status"
                    } else {
                        "Send test email"
                    };
                    if ui
                        .add_enabled(!settings.account.busy, egui::Button::new(button))
                        .clicked()
                    {
                        let action = if queued {
                            AccountAction::Load
                        } else {
                            AccountAction::TestEmail
                        };
                        commands.push(Command::Account(action));
                    }
                } else {
                    ui.colored_label(palette.muted, "Delivery unavailable");
                }
            }
            _ => {}
        });
    }
    if device != settings.device {
        commands.push(Command::SetDevicePreferences(device));
    }
}
