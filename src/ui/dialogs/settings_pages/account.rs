use egui::{Button, Color32, RichText, TextEdit};

use super::super::super::account::{AccountAction, AccountView};
use super::super::super::commands::Command;
use super::super::super::constants::{
    FONT_CAPTION, SPACE_8, SPACE_12, SPACE_16, SPACE_24, SPACE_46,
};
use super::super::super::palette::Palette;
use super::super::super::settings_search::SettingsRow;
use super::super::super::widgets::avatar;
use super::section_heading;

pub(in crate::ui::dialogs) fn render_account(
    ui: &mut egui::Ui,
    account: &AccountView,
    palette: &Palette,
    commands: &mut Vec<Command>,
    rows: &[&SettingsRow],
) {
    if let Some(error) = account.error.as_deref().filter(|_| !account.confirm_open) {
        ui.colored_label(palette.danger, error);
        if ui.button("Reload account").clicked() {
            commands.push(Command::Account(AccountAction::Load));
        }
    }
    let Some(profile) = &account.profile else {
        if account.busy {
            ui.spinner();
        }
        return;
    };
    ui.add_enabled_ui(!account.busy, |ui| {
        let mut section = "";
        for row in rows {
            if row.section != section {
                section = row.section;
                section_heading(ui, section, palette);
            }
            match row.id {
                "profile" => {
                    ui.horizontal(|ui| {
                        avatar(ui, &profile.name, "A", SPACE_46, palette);
                        ui.vertical(|ui| {
                            ui.label(
                                RichText::new(row.title)
                                    .size(FONT_CAPTION)
                                    .color(palette.muted),
                            );
                            let mut name = account.name.clone();
                            if ui
                                .add(TextEdit::singleline(&mut name).desired_width(180.0))
                                .changed()
                            {
                                commands.push(Command::SetAccountName(name.clone()));
                            }
                            if name.trim() != profile.name
                                && ui
                                    .add_enabled(!name.trim().is_empty(), Button::new("Save name"))
                                    .clicked()
                            {
                                commands.push(Command::Account(AccountAction::Rename(name)));
                            }
                        });
                    });
                }
                "email" => {
                    ui.label(RichText::new(row.title).strong());
                    ui.label(
                        RichText::new(if profile.email.is_empty() {
                            "Local profile"
                        } else {
                            &profile.email
                        })
                        .color(palette.muted),
                    );
                }
                "delete_account" => {
                    let description = if profile.can_delete {
                        row.description
                    } else if profile.email.is_empty() {
                        "Sign in to manage a server account."
                    } else {
                        "This owner account administers the workspace."
                    };
                    ui.label(RichText::new(row.title).strong());
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::Label::new(RichText::new(description).color(palette.muted))
                                .wrap(),
                        );
                    });
                    if ui
                        .add_enabled(
                            profile.can_delete,
                            Button::new(RichText::new("Delete account…").color(palette.danger)),
                        )
                        .clicked()
                    {
                        commands.push(Command::ConfirmAccountDeletion(true));
                    }
                }
                "devices" => {
                    if profile.sessions.is_empty() {
                        ui.label("You are using the local workspace.");
                    }
                    if profile.sessions.iter().any(|session| !session.current)
                        && ui.button("Sign out other sessions").clicked()
                    {
                        commands.push(Command::Account(AccountAction::Revoke(None)));
                    }
                    for session in &profile.sessions {
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                ui.label(
                                    RichText::new(if session.current {
                                        "This device"
                                    } else {
                                        "Other session"
                                    })
                                    .strong(),
                                );
                                ui.label(
                                    RichText::new(crate::ui::format::format_timestamp(
                                        &session.signed_in_at,
                                        crate::model::TimeFormat::Hour24,
                                    ))
                                    .color(palette.muted),
                                );
                            });
                            if !session.current {
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if ui.button("Sign out").clicked() {
                                            commands.push(Command::Account(AccountAction::Revoke(
                                                Some(session.id.clone()),
                                            )));
                                        }
                                    },
                                );
                            }
                        });
                        ui.separator();
                    }
                }
                "user_id" => {
                    ui.horizontal_wrapped(|ui| {
                        ui.monospace(&profile.user_id);
                        if ui.button("Copy").clicked() {
                            ui.ctx().copy_text(profile.user_id.clone());
                        }
                    });
                }
                _ => {}
            }
            ui.add_space(SPACE_8);
        }
    });
}

pub(in crate::ui::dialogs) fn render_account_confirmation(
    ctx: &egui::Context,
    account: &AccountView,
    palette: &Palette,
    commands: &mut Vec<Command>,
) {
    let Some(profile) = account
        .profile
        .as_ref()
        .filter(|profile| profile.can_delete)
    else {
        return;
    };
    let modal = egui::Modal::new(egui::Id::unique("confirm_account_deletion")).show(ctx, |ui| {
        ui.set_width(360.0_f32.min(ctx.viewport_rect().width() - SPACE_24 * 2.0));
        ui.vertical_centered(|ui| {
            ui.label(RichText::new("ⓘ").size(SPACE_24).color(palette.danger));
            ui.heading("Permanently delete your account?");
        });
        ui.add_space(SPACE_12);
        ui.label("You will lose access to the workspace and be signed out on every device. This action is permanent.");
        ui.add_space(SPACE_16);
        ui.add_enabled_ui(!account.busy, |ui| {
            ui.label("Enter your email address to confirm");
            let mut email = account.confirmation.clone();
            if ui.add(TextEdit::singleline(&mut email).hint_text(&profile.email).desired_width(f32::INFINITY)).changed() {
                commands.push(Command::SetAccountConfirmation(email.clone()));
            }
            if let Some(error) = &account.error {
                ui.colored_label(palette.danger, error);
            }
            ui.add_space(SPACE_16);
            ui.horizontal(|ui| {
                if ui.button("Cancel").clicked() {
                    commands.push(Command::ConfirmAccountDeletion(false));
                }
                let confirmed = email.trim().eq_ignore_ascii_case(&profile.email);
                if ui.add_enabled(confirmed, Button::new(RichText::new("Delete my account").color(Color32::WHITE)).fill(palette.danger)).clicked() {
                    commands.push(Command::Account(AccountAction::Delete(email)));
                }
            });
        });
        if account.busy {
            ui.spinner();
        }
    });
    if !account.busy && modal.should_close() {
        commands.push(Command::ConfirmAccountDeletion(false));
    }
}
