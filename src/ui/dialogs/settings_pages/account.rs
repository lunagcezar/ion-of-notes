use egui::{Button, Color32, RichText};

use super::super::super::account::{AccountAction, AccountView, paint_avatar};
use super::super::super::commands::Command;
use super::super::super::constants::{
    FONT_CAPTION, SETTINGS_CONTROL_WIDTH, SPACE_8, SPACE_12, SPACE_16, SPACE_24, SPACE_32, SPACE_46,
};
use super::super::super::icons::{draw_error, draw_pen};
use super::super::super::palette::Palette;
use super::super::super::settings_search::SettingsRow;
use super::controls::setting_row;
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
        if crate::ui::widgets::action_button(
            ui,
            &crate::i18n::ui_text("Reload account"),
            crate::ui::widgets::ButtonStyle::Small,
            None,
            palette,
        )
        .clicked()
        {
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
        for &row in rows {
            if row.section != section {
                section = row.section;
                section_heading(ui, section, palette);
            }
            match row.id {
                "profile" => {
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        let (slot, _) = ui.allocate_exact_size(
                            egui::vec2(SPACE_46 + SPACE_16, SPACE_46),
                            egui::Sense::hover(),
                        );
                        let form = ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing = egui::Vec2::splat(SPACE_8);
                            let label = ui.label(
                                RichText::new(crate::i18n::ui_text(row.title))
                                    .size(FONT_CAPTION)
                                    .color(palette.muted),
                            );
                            let mut name = account.name.clone();
                            let field =
                                ui.add(crate::ui::widgets::text_field(&mut name).desired_width(
                                    SETTINGS_CONTROL_WIDTH.min(ui.available_width()),
                                ));
                            if field.changed() {
                                commands.push(Command::SetAccountName(name.clone()));
                            }
                            if name.trim() != profile.name
                                && ui
                                    .add_enabled_ui(!name.trim().is_empty(), |ui| {
                                        crate::ui::widgets::action_button(
                                            ui,
                                            &crate::i18n::ui_text("Save name"),
                                            crate::ui::widgets::ButtonStyle::Small,
                                            None,
                                            palette,
                                        )
                                    })
                                    .inner
                                    .clicked()
                            {
                                commands.push(Command::Account(AccountAction::Rename(name)));
                            }
                            let line_height = ui.fonts_mut(|fonts| {
                                fonts.row_height(&egui::FontId::proportional(
                                    crate::ui::constants::FONT_ROW,
                                ))
                            });
                            (label.rect.top() + field.rect.center().y + line_height / 2.0) / 2.0
                        });
                        let center = egui::pos2(slot.left() + SPACE_46 / 2.0, form.inner);
                        let avatar =
                            egui::Rect::from_center_size(center, egui::Vec2::splat(SPACE_46));
                        paint_avatar(account, ui.painter(), avatar, &profile.name, palette);
                        let change_photo = crate::i18n::ui_text("Change profile photo");
                        let action = ui
                            .interact(
                                avatar,
                                ui.scope_id().with("change_profile_photo"),
                                egui::Sense::click(),
                            )
                            .on_hover_text(&change_photo)
                            .on_hover_cursor(egui::CursorIcon::PointingHand);
                        action.widget_info(|| {
                            egui::WidgetInfo::labeled(
                                egui::Role::Button,
                                ui.is_enabled(),
                                change_photo.clone(),
                            )
                        });
                        if action.hovered() || action.has_focus() {
                            let badge = egui::Rect::from_center_size(
                                avatar.right_bottom() - egui::Vec2::splat(SPACE_8),
                                egui::Vec2::splat(SPACE_16),
                            );
                            ui.painter()
                                .circle_filled(badge.center(), SPACE_8, palette.hover);
                            draw_pen(ui.painter(), badge.shrink(2.0), palette.text);
                        }
                        if action.clicked() {
                            commands.push(Command::PickAccountAvatar);
                        }
                        if profile.avatar.is_some() {
                            action.context_menu(|ui| {
                                if crate::ui::widgets::action_button(
                                    ui,
                                    &crate::i18n::ui_text("Remove photo"),
                                    crate::ui::widgets::ButtonStyle::Small,
                                    None,
                                    palette,
                                )
                                .clicked()
                                {
                                    commands.push(Command::Account(AccountAction::Avatar(None)));
                                    ui.close();
                                }
                            });
                        }
                    });
                    ui.add_space(SPACE_16);
                }
                "email" => {
                    let email = if profile.email.is_empty() {
                        crate::i18n::ui_text("Local profile")
                    } else {
                        profile.email.clone()
                    };
                    setting_row(ui, row.title, &email, palette, |_| ());
                }
                "delete_account" => {
                    let description = if profile.can_delete {
                        crate::i18n::ui_text(row.description)
                    } else if profile.email.is_empty() {
                        crate::i18n::ui_text("Sign in to manage a server account.")
                    } else {
                        crate::i18n::ui_text("This owner account administers the workspace.")
                    };
                    setting_row(ui, row.title, &description, palette, |ui| {
                        if ui
                            .add_enabled(
                                profile.can_delete,
                                Button::new(
                                    RichText::new(crate::i18n::ui_text("Delete account…"))
                                        .color(palette.danger),
                                ),
                            )
                            .clicked()
                        {
                            commands.push(Command::ConfirmAccountDeletion(true));
                        }
                    });
                }
                "devices" => {
                    let description = if profile.sessions.is_empty() {
                        crate::i18n::ui_text("You are using the local workspace.")
                    } else {
                        crate::i18n::ui_text(row.description)
                    };
                    setting_row(ui, row.title, &description, palette, |ui| {
                        if profile.sessions.iter().any(|session| !session.current)
                            && crate::ui::widgets::action_button(
                                ui,
                                &crate::i18n::ui_text("Sign out other sessions"),
                                crate::ui::widgets::ButtonStyle::Small,
                                None,
                                palette,
                            )
                            .clicked()
                        {
                            commands.push(Command::Account(AccountAction::Revoke(None)));
                        }
                    });
                    for session in &profile.sessions {
                        let title = if session.current {
                            crate::i18n::ui_text("This device")
                        } else {
                            crate::i18n::ui_text("Other session")
                        };
                        let signed_in_at = crate::ui::format::format_timestamp(
                            &session.signed_in_at,
                            crate::model::TimeFormat::Hour24,
                        );
                        setting_row(ui, &title, &signed_in_at, palette, |ui| {
                            if !session.current
                                && crate::ui::widgets::action_button(
                                    ui,
                                    &crate::i18n::ui_text("Sign out"),
                                    crate::ui::widgets::ButtonStyle::Small,
                                    None,
                                    palette,
                                )
                                .clicked()
                            {
                                commands.push(Command::Account(AccountAction::Revoke(Some(
                                    session.id.clone(),
                                ))));
                            }
                        });
                        ui.separator();
                    }
                }
                "user_id" => {
                    setting_row(ui, row.title, &profile.user_id, palette, |ui| {
                        if crate::ui::widgets::action_button(
                            ui,
                            &crate::i18n::ui_text("Copy"),
                            crate::ui::widgets::ButtonStyle::Small,
                            None,
                            palette,
                        )
                        .clicked()
                        {
                            ui.ctx().copy_text(profile.user_id.clone());
                        }
                    });
                }
                _ => {}
            }
        }
    });
}

pub(in crate::ui::dialogs) fn render_account_confirmation(
    ctx: &egui::Context,
    account: &AccountView,
    workspace: &str,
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
    let modal = crate::ui::widgets::form_dialog(
        ctx,
        egui::Id::unique("confirm_account_deletion"),
        crate::ui::constants::ACCOUNT_CONFIRMATION_WIDTH,
        palette,
        |ui| {
            ui.vertical_centered(|ui| {
            let (rect, _) = ui.allocate_exact_size(egui::Vec2::splat(SPACE_24), egui::Sense::hover());
            draw_error(ui.painter(), rect, palette.danger);
            ui.heading(crate::i18n::ui_text("Permanently delete your account?"));
            ui.add_space(SPACE_8);
            ui.label(crate::i18n::ui_text("You will lose access to your workspace and be signed out on every device. This action is permanent."));
        });
            ui.add_space(SPACE_12);
            egui::Frame::NONE
                .fill(palette.hover)
                .inner_margin(egui::Margin::same(SPACE_8 as i8))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(RichText::new(workspace).strong());
                    ui.colored_label(
                        palette.muted,
                        crate::i18n::ui_text("Workspace access ends when your account is deleted"),
                    );
                });
            ui.add_space(SPACE_16);
            ui.add_enabled_ui(!account.busy, |ui| {
                ui.label(crate::i18n::ui_text("Enter your email address to confirm"));
                let mut email = account.confirmation.clone();
                if ui
                    .add(
                        crate::ui::widgets::text_field(&mut email)
                            .hint_text(&profile.email)
                            .desired_width(f32::INFINITY),
                    )
                    .changed()
                {
                    commands.push(Command::SetAccountConfirmation(email.clone()));
                }
                if let Some(error) = &account.error {
                    ui.colored_label(palette.danger, error);
                }
                ui.add_space(SPACE_16);
                let confirmed = email.trim().eq_ignore_ascii_case(&profile.email);
                let delete = Button::new(
                    RichText::new(crate::i18n::ui_text("Delete my account")).color(Color32::WHITE),
                )
                .fill(palette.danger)
                .min_size(egui::vec2(ui.available_width(), SPACE_32));
                if ui.add_enabled(confirmed, delete).clicked() {
                    commands.push(Command::Account(AccountAction::Delete(email)));
                }
                ui.vertical_centered(|ui| {
                    if ui
                        .add(Button::new(crate::i18n::ui_text("Cancel")).frame(false))
                        .clicked()
                    {
                        commands.push(Command::ConfirmAccountDeletion(false));
                    }
                });
            });
            if account.busy {
                ui.spinner();
            }
        },
    );
    if !account.busy && modal.should_close() {
        commands.push(Command::ConfirmAccountDeletion(false));
    }
}
