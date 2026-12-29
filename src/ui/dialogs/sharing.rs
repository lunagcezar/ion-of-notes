// ---- Share, inbox and slash menu -------------------------------------------

//! Share popover and Inbox panel.

use crate::collab::{Access, Role};
use crate::i18n;
use crate::ui::constants as metrics;
use egui::{Align2, Color32, CornerRadius, FontId, Pos2, Rect, Sense, Stroke, Vec2};

use super::super::commands::Command;
use super::super::icons::{draw_inbox, draw_lock, draw_settings};
use super::super::palette::{Palette, strong_font};
use super::super::render::{SIDEBAR_WIDTH, TITLE_BAR_HEIGHT};
use super::super::view::ViewState;
use super::super::widgets::{avatar_in_rect, popover_frame, primary_button_auto, section_label};

fn role_label(role: Role) -> String {
    match role {
        Role::Owner => i18n::t("workspace_owner"),
        Role::Admin => role.label().to_owned(),
        Role::Member => i18n::t("member"),
        Role::Guest => i18n::t("guest"),
    }
}

fn access_label(access: Access) -> String {
    match access {
        Access::Full => i18n::t("access_full"),
        Access::Edit => i18n::t("access_edit"),
        Access::View => i18n::t("access_view"),
        Access::None => i18n::t("access_none"),
    }
}

pub(crate) fn render_share(
    ctx: &egui::Context,
    view: &ViewState,
    palette: &Palette,
    commands: &mut Vec<Command>,
) {
    let screen = ctx.viewport_rect();
    let resp = egui::Window::new("share")
        .title_bar(false)
        .collapsible(false)
        .resizable(false)
        .fixed_size(Vec2::new(
            metrics::SHARE_DIALOG_WIDTH,
            metrics::SHARE_DIALOG_HEIGHT
                + if view.sharing.e2ee_mode {
                    metrics::SHARE_E2EE_EXTRA_HEIGHT
                } else {
                    0.0
                },
        ))
        .fixed_pos(Pos2::new(
            screen.right() - metrics::SHARE_RIGHT_INSET,
            screen.top() + metrics::SHARE_TOP,
        ))
        .frame(popover_frame(palette))
        .show(ctx, |ui| {
            // Header: the two tabs on the left, the help hint and the close
            // control on the right (supplied reference pictures).
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(i18n::t("share"))
                        .font(strong_font(metrics::FONT_BODY))
                        .color(palette.text),
                );
                ui.add_space(metrics::SPACE_14);
                ui.label(
                    egui::RichText::new(i18n::t("publish"))
                        .size(metrics::FONT_ROW)
                        .color(palette.muted),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add(
                            egui::Button::new(
                                egui::RichText::new("×")
                                    .size(metrics::FONT_CLOSE)
                                    .color(palette.muted),
                            )
                            .frame(false),
                        )
                        .clicked()
                    {
                        commands.push(Command::CloseShare);
                    }
                    ui.add_space(metrics::SPACE_10);
                    ui.label(
                        egui::RichText::new(i18n::t("learn_about_sharing"))
                            .size(metrics::FONT_MICRO)
                            .color(palette.muted),
                    );
                });
            });
            ui.add_space(metrics::SPACE_10);
            ui.separator();
            if view.sharing.e2ee_mode {
                ui.add_space(metrics::SPACE_10);
                section_label(ui, &i18n::ui_text("End-to-end encryption"), palette);
                ui.horizontal(|ui| {
                    let (glyph, _) =
                        ui.allocate_exact_size(Vec2::splat(metrics::ICON_SIZE), Sense::hover());
                    draw_lock(ui.painter(), glyph, palette.accent);
                    ui.label(
                        egui::RichText::new(if view.sharing.e2ee_unlocked {
                            i18n::ui_text("Unlocked on this device")
                        } else {
                            i18n::ui_text("Locked on this device")
                        })
                        .size(metrics::FONT_ROW)
                        .color(palette.text),
                    );
                    if ui
                        .add(
                            egui::Button::new(
                                egui::RichText::new(i18n::ui_text("Manage encryption"))
                                    .size(metrics::FONT_CAPTION)
                                    .color(palette.accent),
                            )
                            .frame(false),
                        )
                        .clicked()
                    {
                        commands.push(Command::OpenE2eeSettings);
                    }
                });
                ui.label(
                    egui::RichText::new(i18n::ui_text(
                        "Page access changes rotate page keys for trusted devices.",
                    ))
                    .size(metrics::FONT_MICRO)
                    .color(palette.muted),
                );
                ui.label(
                    egui::RichText::new(format!(
                        "{}: {}",
                        i18n::ui_text("Trusted devices"),
                        view.sharing.e2ee_device_count
                    ))
                    .size(metrics::FONT_MICRO)
                    .color(palette.muted),
                );
                ui.add_space(metrics::SPACE_10);
                ui.separator();
            }
            ui.add_space(metrics::SPACE_14);

            // Invite row: the field grows, the accent button keeps its width.
            let mut invite = view.sharing.invite_input.clone();
            ui.horizontal(|ui| {
                let width = (ui.available_width() - metrics::SHARE_INVITE_RESERVE)
                    .max(metrics::SHARE_INVITE_MIN_WIDTH);
                let edit = ui.add(
                    crate::ui::widgets::text_field(&mut invite)
                        .desired_width(width)
                        .hint_text(i18n::t("email_commas"))
                        .text_color(palette.text),
                );
                if edit.changed() {
                    commands.push(Command::SetInviteInput(invite));
                }
                if ui
                    .add(primary_button_auto(&i18n::t("send_invite"), palette))
                    .clicked()
                {
                    commands.push(Command::SendInvites);
                }
            });
            if let Some(error) = &view.sharing.invite_error {
                ui.label(
                    egui::RichText::new(error)
                        .size(metrics::FONT_MICRO)
                        .color(palette.danger),
                );
            }
            if let Some(status) = &view.sharing.invite_status {
                ui.label(
                    egui::RichText::new(status)
                        .size(metrics::FONT_MICRO)
                        .color(palette.accent),
                );
            }
            ui.add_space(metrics::SPACE_10);

            view.sharing.directory_status.render(
                ui,
                view.sharing.members.is_empty(),
                palette,
                commands,
            );

            // People with access: avatar, name, address and role.
            for member in view.sharing.members.iter() {
                let (row, _) = ui.allocate_exact_size(
                    Vec2::new(ui.available_width(), metrics::SHARE_MEMBER_ROW_HEIGHT),
                    Sense::hover(),
                );
                let avatar = Rect::from_center_size(
                    Pos2::new(
                        row.left() + metrics::SHARE_MEMBER_AVATAR_INSET,
                        row.center().y,
                    ),
                    Vec2::splat(metrics::AVATAR_SIZE),
                );
                avatar_in_rect(
                    ui.painter(),
                    avatar,
                    &member.name,
                    "?",
                    metrics::FONT_CAPTION,
                    palette,
                );
                ui.painter().text(
                    Pos2::new(
                        row.left() + metrics::SHARE_TEXT_INSET,
                        row.center().y - metrics::SPACE_8,
                    ),
                    Align2::LEFT_CENTER,
                    &member.name,
                    FontId::proportional(metrics::FONT_ROW),
                    palette.text,
                );
                ui.painter().text(
                    Pos2::new(
                        row.left() + metrics::SHARE_TEXT_INSET,
                        row.center().y + metrics::SPACE_10,
                    ),
                    Align2::LEFT_CENTER,
                    &member.email,
                    FontId::proportional(metrics::FONT_MICRO),
                    palette.muted,
                );
                ui.painter().text(
                    Pos2::new(row.right() - 4.0, row.center().y),
                    Align2::RIGHT_CENTER,
                    format!("{} ⌄", role_label(member.role)),
                    FontId::proportional(metrics::FONT_CAPTION),
                    palette.muted,
                );
            }

            ui.add_space(metrics::SPACE_10);
            section_label(ui, &i18n::t("general_access"), palette);
            ui.add_space(metrics::SPACE_4);
            let (general, response) = ui.allocate_exact_size(
                Vec2::new(ui.available_width(), metrics::SPACE_40),
                Sense::click(),
            );
            ui.painter().rect(
                general,
                CornerRadius::same(metrics::ROW_RADIUS),
                if response.hovered() {
                    palette.hover
                } else {
                    Color32::TRANSPARENT
                },
                Stroke::new(metrics::STROKE_HAIRLINE, palette.border),
                egui::StrokeKind::Inside,
            );
            draw_lock(
                ui.painter(),
                Rect::from_center_size(
                    Pos2::new(
                        general.left() + metrics::SHARE_SECTION_INSET,
                        general.center().y,
                    ),
                    Vec2::splat(metrics::ICON_SIZE),
                ),
                palette.muted,
            );
            ui.painter().text(
                Pos2::new(general.left() + metrics::SPACE_40, general.center().y),
                Align2::LEFT_CENTER,
                i18n::t("everyone_workspace"),
                FontId::proportional(metrics::FONT_ROW),
                palette.text,
            );
            ui.painter().text(
                Pos2::new(general.right() - metrics::SPACE_14, general.center().y),
                Align2::RIGHT_CENTER,
                format!("{} ⌄", access_label(view.sharing.general_access)),
                FontId::proportional(metrics::FONT_CAPTION),
                palette.muted,
            );
            if response.clicked() {
                let next = match view.sharing.general_access {
                    Access::Full => Access::Edit,
                    Access::Edit => Access::View,
                    Access::View => Access::None,
                    Access::None => Access::Full,
                };
                commands.push(Command::SetGeneralAccess(next));
            }

            ui.add_space(metrics::SPACE_14);
            ui.separator();
            ui.add_space(metrics::SPACE_10);
            ui.horizontal(|ui| {
                let (glyph, _) =
                    ui.allocate_exact_size(Vec2::splat(metrics::ICON_SIZE), Sense::hover());
                draw_settings(ui.painter(), glyph, palette.muted);
                ui.add_space(metrics::SPACE_6);
                ui.label(
                    egui::RichText::new(i18n::t("advanced"))
                        .size(metrics::FONT_ROW)
                        .color(palette.text),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add(
                            egui::Button::new(
                                egui::RichText::new(i18n::t("copy_link"))
                                    .size(metrics::FONT_CAPTION)
                                    .color(palette.text),
                            )
                            .fill(Color32::TRANSPARENT)
                            .stroke(Stroke::new(metrics::STROKE_HAIRLINE, palette.border))
                            .corner_radius(CornerRadius::same(metrics::ROW_RADIUS)),
                        )
                        .clicked()
                    {
                        commands.push(Command::CopyLink);
                        commands.push(Command::CloseShare);
                    }
                });
            });
        });
    if let Some(inner) = resp
        && crate::ui::widgets::clicked_outside(ctx, inner.response.rect)
    {
        commands.push(Command::CloseShare);
    }
}
pub(crate) fn render_inbox(
    ctx: &egui::Context,
    view: &ViewState,
    palette: &Palette,
    commands: &mut Vec<Command>,
) {
    let screen = ctx.viewport_rect();
    let sidebar = if view.sidebar_open {
        SIDEBAR_WIDTH
    } else {
        0.0
    };
    let resp = egui::Window::new("inbox")
        .title_bar(false)
        .collapsible(false)
        .resizable(false)
        .fixed_size(Vec2::new(
            metrics::INBOX_WIDTH,
            screen.height() - TITLE_BAR_HEIGHT,
        ))
        .fixed_pos(Pos2::new(
            screen.left() + sidebar,
            screen.top() + TITLE_BAR_HEIGHT,
        ))
        .frame(popover_frame(palette))
        .show(ctx, |ui| {
            ui.set_min_height(screen.height() - TITLE_BAR_HEIGHT - metrics::SPACE_32);
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new("Inbox")
                        .font(strong_font(metrics::FONT_SUBTITLE))
                        .color(palette.text),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add(
                            egui::Button::new(
                                egui::RichText::new("«")
                                    .size(metrics::FONT_CLOSE)
                                    .color(palette.muted),
                            )
                            .frame(false),
                        )
                        .clicked()
                    {
                        commands.push(Command::CloseInbox);
                    }
                });
            });
            ui.add_space(metrics::SPACE_10);
            ui.separator();
            ui.add_space(metrics::SPACE_16);
            ui.label(
                egui::RichText::new("Last week")
                    .size(metrics::FONT_CAPTION)
                    .color(palette.muted),
            );
            ui.add_space(metrics::SPACE_12);

            for (title, day) in [
                ("Your workspace export is ready", "Oct 30"),
                ("Your workspace export is ready", "Oct 30"),
            ] {
                let (row, _) =
                    ui.allocate_exact_size(Vec2::new(ui.available_width(), 96.0), Sense::hover());
                draw_inbox(
                    ui.painter(),
                    Rect::from_min_size(
                        row.min + Vec2::new(metrics::SPACE_2, metrics::SPACE_6),
                        Vec2::splat(metrics::SPACE_18),
                    ),
                    palette.accent,
                );
                ui.painter().text(
                    row.min
                        + Vec2::new(
                            metrics::SHARE_DOWNLOAD_INSET_X,
                            metrics::SHARE_SECTION_LABEL_Y,
                        ),
                    Align2::LEFT_CENTER,
                    title,
                    FontId::proportional(metrics::FONT_ROW),
                    palette.text,
                );
                ui.painter().text(
                    row.min
                        + Vec2::new(
                            metrics::SHARE_DOWNLOAD_INSET_X,
                            metrics::SHARE_SECTION_VALUE_Y,
                        ),
                    Align2::LEFT_CENTER,
                    "The download link will expire in 7 days.",
                    FontId::proportional(metrics::FONT_CAPTION),
                    palette.muted,
                );
                ui.painter().text(
                    row.max + Vec2::new(-6.0, -82.0),
                    Align2::RIGHT_CENTER,
                    day,
                    FontId::proportional(metrics::FONT_MICRO),
                    palette.muted,
                );
                ui.painter()
                    .circle_filled(row.max + Vec2::new(-6.0, -66.0), 3.5, palette.accent);
                let button_rect = Rect::from_min_size(
                    row.min
                        + Vec2::new(
                            metrics::SHARE_DOWNLOAD_INSET_X,
                            metrics::SHARE_DOWNLOAD_INSET_Y,
                        ),
                    Vec2::new(
                        metrics::SHARE_DOWNLOAD_WIDTH,
                        metrics::SHARE_DOWNLOAD_HEIGHT,
                    ),
                );
                ui.painter().rect_stroke(
                    button_rect,
                    CornerRadius::same(5),
                    Stroke::new(metrics::STROKE_HAIRLINE, palette.border),
                    egui::StrokeKind::Inside,
                );
                ui.painter().text(
                    button_rect.center(),
                    Align2::CENTER_CENTER,
                    "Download",
                    FontId::proportional(metrics::FONT_CAPTION),
                    palette.text,
                );
                ui.painter().hline(
                    row.x_range(),
                    row.max.y,
                    Stroke::new(metrics::STROKE_HAIRLINE, palette.border),
                );
            }
            let _ = view;
        });
    if let Some(inner) = resp
        && crate::ui::widgets::clicked_outside(ctx, inner.response.rect)
    {
        commands.push(Command::CloseInbox);
    }
}
