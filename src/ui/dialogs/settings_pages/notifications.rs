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
    workspace: &crate::model::WorkspaceSettings,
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
    let delivery = if account.is_some_and(|profile| profile.email_delivery_available) {
        (
            "Resend is configured on your server. Send a test email to check delivery.",
            "Configured",
        )
    } else if settings.account.busy {
        ("Checking email delivery on your server.", "Checking…")
    } else if account.is_none_or(|profile| profile.email.is_empty()) {
        (
            "Sign in to a self-hosted server to receive notification email.",
            "Sign-in required",
        )
    } else {
        (
            "Ask your server administrator to configure RESEND_API_KEY and ION_OF_NOTES_EMAIL_FROM.",
            "Setup required",
        )
    };
    for row in rows {
        if row.section != section {
            section = row.section;
            section_heading(ui, section, palette);
        }
        let email_test = account.and_then(|profile| profile.email_test);
        let allowed = match row.id {
            "email_digest" => workspace.allow_workspace_digest,
            "email_page_updates" => workspace.allow_page_update_digest,
            _ => true,
        };
        let description = if !allowed {
            "This digest is paused by your workspace policy."
        } else if row.id == "email_delivery" {
            delivery.0
        } else if row.id == "email_test" {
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
                if crate::ui::widgets::action_button(
                    ui,
                    &crate::i18n::ui_text("Send test notification"),
                    crate::ui::widgets::ButtonStyle::Small,
                    None,
                    palette,
                )
                .clicked()
                {
                    commands.push(Command::PreviewNotification);
                }
            }
            "email_delivery" => {
                ui.colored_label(palette.muted, delivery.1);
            }
            "email_activity" | "email_digest" | "email_page_updates" => {
                let enabled = account.is_some_and(|profile| match row.id {
                    "email_digest" => profile.weekly_digest,
                    "email_page_updates" => profile.page_update_digest,
                    _ => profile.email_notifications,
                });
                let configured = account.is_some_and(|profile| profile.email_delivery_available);
                if (configured && allowed) || enabled {
                    ui.add_enabled_ui(!settings.account.busy, |ui| {
                        if setting_switch(ui, row, enabled, palette) {
                            let action = match row.id {
                                "email_digest" => AccountAction::WeeklyDigest(!enabled),
                                "email_page_updates" => AccountAction::PageUpdateDigest(!enabled),
                                _ => AccountAction::EmailNotifications(!enabled),
                            };
                            commands.push(Command::Account(action));
                        }
                    });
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
                }
            }
            _ => {}
        });
    }
    if device != settings.device {
        commands.push(Command::SetDevicePreferences(device));
    }
}
