//! Render the account switcher and fixed sidebar controls.

use crate::i18n;
use crate::model::Workspace;
use crate::ui::commands::Command;
use crate::ui::constants::FONT_CAPTION;
use crate::ui::constants::FONT_ROW;
use crate::ui::constants::ICON_SIZE;
use crate::ui::constants::ROW_ICON_INSET;
use crate::ui::constants::ROW_LABEL_INSET;
use crate::ui::constants::ROW_RADIUS;
use crate::ui::constants::SIDEBAR_ACCOUNT_ACTIONS_WIDTH;
use crate::ui::constants::SIDEBAR_ACCOUNT_HEIGHT;
use crate::ui::constants::SIDEBAR_CUSTOMIZE_HEIGHT;
use crate::ui::constants::SIDEBAR_DONE_HEIGHT;
use crate::ui::constants::SIDEBAR_INVITE_GAP;
use crate::ui::constants::SPACE_2;
use crate::ui::constants::SPACE_6;
use crate::ui::constants::SPACE_8;
use crate::ui::constants::SPACE_10;
use crate::ui::constants::SPACE_12;
use crate::ui::constants::SPACE_14;
use crate::ui::constants::SPACE_22;
use crate::ui::constants::SPACE_24;
use crate::ui::constants::SPACE_28;
use crate::ui::constants::SPACE_38;
use crate::ui::constants::SPACE_44;
use crate::ui::constants::STROKE_HAIRLINE;
use crate::ui::icons::draw_chevron;
use crate::ui::icons::draw_glyph_centered;
use crate::ui::icons::draw_help;
use crate::ui::icons::draw_person;
use crate::ui::icons::draw_sliders;
use crate::ui::icons::{draw_grid, draw_page_icon, page_icon_letter};
use crate::ui::palette::Palette;
use crate::ui::view::ViewState;
use egui::Align2;
use egui::Color32;
use egui::CornerRadius;
use egui::FontId;
use egui::Margin;
use egui::Pos2;
use egui::Rect;
use egui::Sense;
use egui::Stroke;
use egui::Vec2;

#[allow(clippy::too_many_arguments)]
pub(super) fn render_sidebar_bottom(
    ui: &mut egui::Ui,
    ws: &Workspace,
    view: &ViewState,
    palette: &Palette,
    commands: &mut Vec<Command>,
    width: f32,
) {
    ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
        // Account row: the workspace switcher button is its own hit target;
        // Help and the four-point control sit outside its hover area.
        let (row, _) =
            ui.allocate_exact_size(Vec2::new(width, SIDEBAR_ACCOUNT_HEIGHT), Sense::hover());
        let account_rect = Rect::from_min_max(
            row.min,
            Pos2::new(row.right() - SIDEBAR_ACCOUNT_ACTIONS_WIDTH, row.bottom()),
        );
        let help_rect = Rect::from_center_size(
            Pos2::new(row.right() - SPACE_38, row.center().y),
            Vec2::splat(SPACE_22),
        );
        let grid_rect = Rect::from_center_size(
            Pos2::new(row.right() - SPACE_14, row.center().y),
            Vec2::splat(SPACE_22),
        );
        let account = ui.interact(
            account_rect,
            ui.scope_id().with("workspace_switcher"),
            Sense::click(),
        );
        let help = ui.interact(
            help_rect,
            ui.scope_id().with("sidebar_help"),
            Sense::click(),
        );
        let grid = ui.interact(
            grid_rect,
            ui.scope_id().with("sidebar_grid"),
            Sense::click(),
        );
        ui.ctx().data_mut(|data| {
            data.insert_temp(egui::Id::unique("sidebar_account_rect"), account_rect);
            data.insert_temp(egui::Id::unique("sidebar_grid_rect"), grid_rect);
        });
        if account.hovered() || view.workspace_menu_open {
            ui.painter()
                .rect_filled(account_rect, CornerRadius::same(ROW_RADIUS), palette.hover);
        }
        if help.hovered() {
            ui.painter()
                .rect_filled(help_rect, CornerRadius::same(4), palette.hover);
        }
        if grid.hovered() {
            ui.painter()
                .rect_filled(grid_rect, CornerRadius::same(4), palette.hover);
        }
        crate::ui::widgets::name_navigation_row(&account, &ws.name);
        draw_page_icon(
            ui.painter(),
            Rect::from_center_size(
                row.min + Vec2::new(SPACE_22, SIDEBAR_ACCOUNT_HEIGHT / 2.0),
                Vec2::splat(SPACE_28),
            ),
            &page_icon_letter(&ws.settings.icon, &ws.name),
            palette,
            false,
        );
        crate::ui::widgets::paint_navigation_label(
            ui,
            Rect::from_min_max(
                row.min + Vec2::new(SPACE_44, 0.0),
                Pos2::new(account_rect.right() - SPACE_28, row.bottom()),
            ),
            &ws.name,
            FONT_ROW,
            palette,
        );
        draw_chevron(
            ui.painter(),
            Rect::from_min_size(
                Pos2::new(account_rect.right() - SPACE_24, row.min.y + SPACE_12),
                Vec2::splat(ICON_SIZE),
            ),
            view.workspace_menu_open,
            palette.muted,
        );
        draw_help(
            ui.painter(),
            Rect::from_center_size(help_rect.center(), Vec2::splat(ICON_SIZE)),
            if help.hovered() {
                palette.text
            } else {
                palette.muted
            },
        );
        draw_grid(
            ui.painter(),
            Rect::from_center_size(grid_rect.center(), Vec2::splat(ICON_SIZE)),
            if grid.hovered() {
                palette.text
            } else {
                palette.muted
            },
        );
        if account.clicked() {
            commands.push(Command::ToggleWorkspaceMenu);
        }
        if help.clicked() {
            commands.push(Command::OpenShortcuts);
        }
        if grid.clicked() {
            commands.push(Command::ToggleGridMenu);
        }

        // Invite-members card. The card is sized by its content (symbol + two
        // lines) instead of a fixed height, and the icon is centered against
        // the whole text block (spec-159).
        if ws.settings.sidebar_invite {
            // The bottom-up layout adds items upward, so this space creates the
            // gap between the account row and the invite card (spec-161).
            ui.add_space(SIDEBAR_INVITE_GAP);
            let card_inner = egui::Frame::NONE
                .fill(palette.callout)
                .corner_radius(CornerRadius::same(8))
                .inner_margin(Margin::symmetric(SPACE_12 as i8, SPACE_10 as i8))
                .show(ui, |ui| {
                    ui.set_width((width - 2.0 * SPACE_12).max(0.0));
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = SPACE_8;
                        let (icon_rect, _) =
                            ui.allocate_exact_size(Vec2::splat(ICON_SIZE), Sense::hover());
                        draw_person(ui.painter(), icon_rect, palette.muted);
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = SPACE_2;
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(i18n::t("invite_members"))
                                        .size(FONT_ROW)
                                        .color(palette.accent),
                                )
                                .selectable(false),
                            );
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(i18n::t("collaborate_team"))
                                        .size(FONT_CAPTION)
                                        .color(palette.muted),
                                )
                                .selectable(false),
                            );
                        });
                    });
                });
            let card = card_inner.response.rect;
            let card_resp = ui.interact(
                card,
                ui.scope_id().with("sidebar_invite_card"),
                Sense::click(),
            );
            if card_resp.hovered() {
                ui.painter().rect_stroke(
                    card,
                    CornerRadius::same(8),
                    Stroke::new(STROKE_HAIRLINE, palette.accent),
                    egui::StrokeKind::Inside,
                );
            }
            if card_resp.clicked() {
                commands.push(Command::OpenShare);
            }
            ui.add_space(SPACE_8);
        }

        // Customize sidebar toggles the in-place edit mode; the Done button
        // sits above the invite card, matching the supplied reference pictures.
        if view.sidebar_customize {
            let (done, done_resp) =
                ui.allocate_exact_size(Vec2::new(width, SIDEBAR_DONE_HEIGHT), Sense::click());
            ui.painter()
                .rect_filled(done, CornerRadius::same(ROW_RADIUS), palette.accent);
            draw_glyph_centered(ui.painter(), done, "Done", FONT_ROW, Color32::WHITE);
            if done_resp.clicked() {
                commands.push(Command::SetSidebarCustomize(false));
            }
            ui.add_space(SPACE_8);
        } else if ws.settings.sidebar_customize {
            let (custom, custom_resp) =
                ui.allocate_exact_size(Vec2::new(width, SIDEBAR_CUSTOMIZE_HEIGHT), Sense::click());
            if custom_resp.hovered() {
                ui.painter()
                    .rect_filled(custom, CornerRadius::same(ROW_RADIUS), palette.hover);
            }
            draw_sliders(
                ui.painter(),
                Rect::from_min_size(
                    custom.min + Vec2::new(ROW_ICON_INSET, SPACE_6),
                    Vec2::splat(ICON_SIZE),
                ),
                palette.muted,
            );
            ui.painter().text(
                custom.min + Vec2::new(ROW_LABEL_INSET, SPACE_14),
                Align2::LEFT_CENTER,
                i18n::t("customize_sidebar"),
                FontId::proportional(FONT_CAPTION),
                palette.muted,
            );
            if custom_resp.clicked() {
                commands.push(Command::SetSidebarCustomize(true));
            }
            ui.add_space(SPACE_10);
        }
    });
}
