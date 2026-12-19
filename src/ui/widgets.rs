//! Small shared UI widgets used by the floating windows and menus.
//!
//! These are presentation primitives only: they paint and return a response,
//! never mutate app state. Keeping them here avoids duplicating the same row
//! and popover frames across the dialog modules (DRY, spec-017).

use egui::{Align2, Color32, CornerRadius, FontId, Pos2, Rect, Sense, Vec2};

use super::icons::{draw_close, draw_glyph_centered};
use super::palette::{Palette, strong_font};
use crate::ui::constants::{
    FONT_BODY, FONT_CAPTION, FONT_ROW, FONT_SUBTITLE, MENU_ROW_HEIGHT, MENU_ROW_RADIUS,
    MENU_TEXT_SIZE, POPOVER_RADIUS, ROW_RADIUS, SECTION_LABEL_HEIGHT, SPACE_2, SPACE_4, SPACE_6,
    SPACE_8, SPACE_10, SPACE_12, SPACE_14, SPACE_16, SPACE_18, SPACE_20, SPACE_22, SPACE_24,
    SPACE_28, SPACE_30, SPACE_40,
};

mod controls;
pub(super) use controls::{
    ButtonStyle, action_button, animated_icon_tab, button_group_column, button_group_row,
    glyph_button, icon_button, labeled_icon_button, menu_button, navigation_hint,
    paint_control_state, paint_focus_outline, tab_button, tab_button_with_detail, tab_strip,
};

mod forms;
pub use forms::checkbox;
pub(super) use forms::{credential_field, form_field, input_field, setting_row, text_field};

mod navigation;
pub(super) use navigation::{name_navigation_row, paint_navigation_label, paint_page_icon};

mod surfaces;
pub(super) use surfaces::{
    SurfaceKind, callout_card, centered_dialog, clicked_outside, form_dialog, menu_popup,
    popover_frame, popover_frame_compact, surface_frame,
};

/// One picker grid cell: fixed size, shared radius and hover/selected paint.
/// Emoji, icon and reaction grids use it so their interaction is identical.
pub(super) fn picker_cell(
    ui: &mut egui::Ui,
    selected: bool,
    width: f32,
    palette: &Palette,
) -> (Rect, egui::Response) {
    let (rect, response) = ui.allocate_exact_size(
        Vec2::new(width, crate::ui::constants::PICKER_CELL_HEIGHT),
        Sense::click(),
    );
    if selected {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(ROW_RADIUS), palette.selected);
    } else if response.hovered() {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(ROW_RADIUS), palette.hover);
    }
    (rect, response)
}

/// Distribute a full row over the usable scroll area width.
pub(super) fn picker_cell_width(ui: &egui::Ui) -> f32 {
    let columns = super::constants::ICON_PICKER_COLUMNS as f32;
    ((ui.available_width() - (columns - 1.0) * super::constants::PICKER_CELL_GAP) / columns)
        .max(1.0)
}

/// Identity text centered against the avatar, with an optional second line.
pub(super) fn identity_row(
    ui: &mut egui::Ui,
    name: &str,
    detail: Option<&str>,
    width: f32,
    sense: Sense,
    palette: &Palette,
) -> egui::Response {
    identity_row_with_avatar(ui, name, detail, width, sense, palette, |ui, avatar| {
        avatar_in_rect(ui.painter(), avatar, name, "?", FONT_BODY, palette);
    })
}

pub(super) fn identity_row_with_avatar(
    ui: &mut egui::Ui,
    name: &str,
    detail: Option<&str>,
    width: f32,
    sense: Sense,
    palette: &Palette,
    paint_avatar: impl FnOnce(&egui::Ui, Rect),
) -> egui::Response {
    let name_font = strong_font(FONT_ROW);
    let detail_font = FontId::proportional(FONT_CAPTION);
    let name_height = ui.fonts_mut(|fonts| fonts.row_height(&name_font));
    let detail_height = detail.map_or(0.0, |_| {
        ui.fonts_mut(|fonts| fonts.row_height(&detail_font)) + super::constants::SPACE_2
    });
    let height = SPACE_28.max(name_height + detail_height);
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width.max(1.0), height), sense);
    if sense.senses_click() && (response.hovered() || response.has_focus()) {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(ROW_RADIUS), palette.hover);
    }
    let avatar = Rect::from_center_size(
        Pos2::new(rect.left() + SPACE_14, rect.center().y),
        Vec2::splat(SPACE_28),
    );
    paint_avatar(ui, avatar);
    let left = avatar.right() + SPACE_8;
    let top = rect.center().y - (name_height + detail_height) / 2.0;
    let painter = ui.painter().with_clip_rect(rect);
    let line = |text: &str, font: FontId, color, y| {
        let mut job = egui::text::LayoutJob::simple_singleline(text.to_owned(), font, color);
        job.wrap.max_width = (rect.right() - left).max(1.0);
        job.wrap.max_rows = 1;
        job.wrap.break_anywhere = true;
        painter.galley(Pos2::new(left, y), painter.layout_job(job), color);
    };
    line(name, name_font, palette.text, top);
    if let Some(detail) = detail {
        line(
            detail,
            detail_font,
            palette.muted,
            top + name_height + super::constants::SPACE_2,
        );
    }
    response
}

/// Title, optional count and a close button. Shared by the comment popup and
/// the discussion pane so their headers stay pixel-identical (spec-182).
pub(super) fn panel_header(
    ui: &mut egui::Ui,
    title: &str,
    count: Option<usize>,
    palette: &Palette,
) -> bool {
    let mut closed = false;
    ui.horizontal(|ui| {
        let label = count.map_or_else(|| title.to_string(), |count| format!("{title} ({count})"));
        ui.label(
            egui::RichText::new(label)
                .font(strong_font(FONT_SUBTITLE))
                .color(palette.text),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            closed = icon_button(ui, SPACE_18, palette, draw_close).clicked();
        });
    });
    closed
}

/// One avatar: initial fallback, hover disc and a single glyph size. Shared by
/// comments, the composer, sharing and member lists (spec-182).
pub(super) fn avatar(
    ui: &mut egui::Ui,
    name: &str,
    fallback: &str,
    diameter: f32,
    palette: &Palette,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(diameter), Sense::hover());
    avatar_in_rect(ui.painter(), rect, name, fallback, FONT_BODY, palette);
    response
}

/// Paint an avatar into an existing rect, for rows that are laid out by hand.
pub(super) fn avatar_in_rect(
    painter: &egui::Painter,
    rect: Rect,
    name: &str,
    fallback: &str,
    font_size: f32,
    palette: &Palette,
) {
    let radius = if (rect.width() - crate::ui::constants::AVATAR_SIZE).abs() < f32::EPSILON {
        crate::ui::constants::AVATAR_RADIUS
    } else {
        rect.width() / 2.0
    };
    painter.circle_filled(rect.center(), radius, palette.hover);
    let initial = name
        .chars()
        .next()
        .map(|ch| ch.to_uppercase().to_string())
        .unwrap_or_else(|| fallback.to_string());
    draw_glyph_centered(painter, rect, &initial, font_size, palette.text);
}

/// Accent CTA with the white label and shared radius.
pub(super) fn primary_button(
    ui: &mut egui::Ui,
    label: &str,
    size: Vec2,
    palette: &Palette,
) -> egui::Response {
    ui.add_sized(size, primary_button_auto(label, palette))
}

/// Accent CTA at the button's natural size.
pub(super) fn primary_button_auto(label: &str, palette: &Palette) -> egui::Button<'static> {
    egui::Button::new(
        egui::RichText::new(label.to_string())
            .size(FONT_ROW)
            .color(Color32::WHITE),
    )
    .fill(palette.accent)
    .min_size(Vec2::new(0.0, 28.0))
    .corner_radius(CornerRadius::same(
        crate::ui::constants::ACTION_BUTTON_RADIUS,
    ))
}

/// Quiet secondary action: no frame, muted ink.
pub(super) fn secondary_button(
    ui: &mut egui::Ui,
    label: &str,
    palette: &Palette,
) -> egui::Response {
    ui.add(
        egui::Button::new(
            egui::RichText::new(label)
                .size(FONT_ROW)
                .color(palette.muted),
        )
        .frame(false),
    )
}

/// A section heading inside a settings page. Rows sharing a section are
/// grouped under one heading, so filtering never leaves an empty heading.
pub(super) fn section_heading(ui: &mut egui::Ui, title: &str, palette: &Palette) {
    ui.add_space(SPACE_20);
    ui.label(
        egui::RichText::new(crate::i18n::ui_text(title))
            .font(strong_font(FONT_SUBTITLE))
            .color(palette.text),
    );
    ui.add_space(SPACE_10);
    ui.separator();
    ui.add_space(SPACE_10);
}

/// One reaction pill: ink-centered emoji, count and an accent state when the
/// local user reacted. Shared by comment and block reactions (spec-180).
pub(super) fn reaction_chip(
    ui: &mut egui::Ui,
    emoji: &str,
    count: usize,
    mine: bool,
    palette: &Palette,
) -> egui::Response {
    let count_text = count.to_string();
    let color = if mine { Color32::WHITE } else { palette.text };
    let galley = ui.painter().layout_no_wrap(
        count_text.clone(),
        FontId::proportional(FONT_CAPTION),
        color,
    );
    let width = SPACE_8 + SPACE_20 + SPACE_8 + galley.size().x + SPACE_8;
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, SPACE_28), Sense::click());
    let fill = if mine { palette.accent } else { palette.hover };
    ui.painter()
        .rect_filled(rect, CornerRadius::same(SPACE_14 as u8), fill);
    let emoji_rect = Rect::from_center_size(
        Pos2::new(rect.left() + SPACE_8 + SPACE_10, rect.center().y),
        Vec2::splat(SPACE_20),
    );
    draw_glyph_centered(ui.painter(), emoji_rect, emoji, SPACE_20, color);
    ui.painter().text(
        Pos2::new(rect.right() - SPACE_8, rect.center().y),
        Align2::RIGHT_CENTER,
        count_text,
        FontId::proportional(FONT_CAPTION),
        color,
    );
    response
}

/// A small muted section label used by the dialog windows.
pub(super) fn section_label(ui: &mut egui::Ui, text: &str, palette: &Palette) {
    let (rect, _) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), SECTION_LABEL_HEIGHT),
        Sense::hover(),
    );
    ui.painter().text(
        rect.min + Vec2::new(SPACE_12, SPACE_14),
        Align2::LEFT_CENTER,
        text,
        FontId::proportional(FONT_CAPTION),
        palette.muted,
    );
}

/// Menu section text shares the inset of its action rows.
pub(super) fn menu_heading(ui: &mut egui::Ui, label: &str, palette: &Palette) {
    let (rect, _) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), SPACE_22), Sense::hover());
    ui.painter().text(
        rect.left_center() + Vec2::new(SPACE_10, 0.0),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(FONT_CAPTION),
        palette.muted,
    );
}

/// A padded row opening an adjacent submenu anchored to its own rectangle.
pub(super) fn menu_branch(
    ui: &mut egui::Ui,
    label: &str,
    align: egui::RectAlign,
    palette: &Palette,
    contents: impl FnOnce(&mut egui::Ui),
) {
    menu_branch_wide(
        ui,
        label,
        align,
        super::constants::POPOVER_GRID_WIDTH,
        palette,
        contents,
    );
}

pub(super) fn menu_branch_wide(
    ui: &mut egui::Ui,
    label: &str,
    align: egui::RectAlign,
    width: f32,
    palette: &Palette,
    contents: impl FnOnce(&mut egui::Ui),
) {
    let row = menu_button(ui, label, " ", palette);
    let icon = Rect::from_center_size(
        row.rect.right_center() - Vec2::new(SPACE_14, 0.0),
        Vec2::splat(SPACE_12),
    );
    super::icons::draw_material_icon(
        ui.painter(),
        icon,
        egui_material_icons::icons::ICON_CHEVRON_RIGHT,
        palette.muted,
    );
    let contents = |ui: &mut egui::Ui| {
        ui.set_width(
            width
                .min(ui.ctx().viewport_rect().width() - SPACE_24)
                .max(1.0),
        );
        contents(ui);
    };
    if egui::containers::menu::is_in_menu(ui) {
        // A memory popup replaces the existing menu. Register nested items with
        // the parent menu's stack so the pointer can travel between the two.
        egui::containers::menu::SubMenu::new().show(ui, &row, contents);
        return;
    }
    let popup_id = row.id.with("branch");
    let active = ui.scope_id().with("active_menu_branch");
    let enter = row.hovered() || row.clicked();
    let previous = ui.data(|data| data.get_temp::<egui::Id>(active));
    let open =
        enter && (previous != Some(popup_id) || !egui::Popup::is_id_open(ui.ctx(), popup_id));
    if open {
        if let Some(previous) = previous.filter(|id| *id != popup_id) {
            egui::Popup::close_id(ui.ctx(), previous);
        }
        ui.data_mut(|data| data.insert_temp(active, popup_id));
    }
    menu_popup(&row, palette)
        .id(popup_id)
        .open_memory(open.then_some(egui::SetOpenCommand::Bool(true)))
        .align(align)
        .show(contents);
}

pub(super) fn dropdown_button(
    ui: &mut egui::Ui,
    label: &str,
    width: Option<f32>,
    palette: &Palette,
) -> egui::Response {
    action_button(ui, label, ButtonStyle::Dropdown(width), None, palette)
}

/// Dropdown menu section with a muted caption and a separator after it when
/// another section follows.
pub(super) fn select_section<R>(
    ui: &mut egui::Ui,
    title: Option<&str>,
    has_following_section: bool,
    palette: &Palette,
    contents: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    if let Some(title) = title {
        menu_heading(ui, title, palette);
        ui.add_space(SPACE_4);
    }
    let result = contents(ui);
    if has_following_section {
        ui.add_space(SPACE_4);
        ui.separator();
        ui.add_space(SPACE_4);
    }
    result
}

pub(super) fn select_popup<R>(
    ui: &mut egui::Ui,
    label: &str,
    width: Option<f32>,
    palette: &Palette,
    contents: impl FnOnce(&mut egui::Ui) -> R,
) -> Option<R> {
    let response = dropdown_button(ui, label, width, palette);
    let width = response
        .rect
        .width()
        .max(super::constants::POPOVER_GRID_WIDTH);
    menu_popup(&response, palette)
        .align(egui::RectAlign::BOTTOM_END)
        .show(|ui| {
            ui.set_width(
                width
                    .min(ui.ctx().viewport_rect().width() - SPACE_24)
                    .max(1.0),
            );
            contents(ui)
        })
        .map(|popup| popup.inner)
}

pub(super) fn select_option(
    ui: &mut egui::Ui,
    text: &str,
    selected: bool,
    palette: &Palette,
) -> bool {
    select_option_with_detail(ui, text, None, selected, palette)
}

/// Width needed for a compact menu sized by the widest item label.
pub(super) fn menu_text_width(ui: &egui::Ui, labels: &[&str], palette: &Palette) -> f32 {
    let widest = labels
        .iter()
        .map(|label| {
            ui.painter()
                .layout_no_wrap(
                    (*label).to_owned(),
                    FontId::proportional(MENU_TEXT_SIZE),
                    palette.text,
                )
                .size()
                .x
        })
        .fold(0.0_f32, f32::max);
    widest + 2.0 * SPACE_10 + SPACE_4
}

/// Select option with an optional muted description inside the same button.
pub(super) fn select_option_with_detail(
    ui: &mut egui::Ui,
    text: &str,
    detail: Option<&str>,
    selected: bool,
    palette: &Palette,
) -> bool {
    let Some(detail) = detail else {
        let response = menu_button(ui, text, if selected { "✓" } else { "" }, palette);
        let clicked = response.clicked();
        if clicked {
            ui.close();
        }
        return clicked;
    };
    let enabled = ui.is_enabled();
    let title_color = if enabled { palette.text } else { palette.muted };
    let width = ui.available_width();
    let text_width = (width - 2.0 * SPACE_10 - SPACE_18).max(1.0);
    let mut title_job = egui::text::LayoutJob::simple_singleline(
        text.to_owned(),
        FontId::proportional(MENU_TEXT_SIZE),
        title_color,
    );
    title_job.wrap.max_width = text_width;
    title_job.wrap.max_rows = 1;
    title_job.wrap.break_anywhere = true;
    let title = ui.painter().layout_job(title_job);
    let detail_job = egui::text::LayoutJob::simple(
        detail.to_owned(),
        FontId::proportional(FONT_CAPTION),
        palette.muted,
        text_width,
    );
    let detail_galley = ui.painter().layout_job(detail_job);
    let height =
        (title.size().y + SPACE_2 + detail_galley.size().y + 2.0 * SPACE_4).max(MENU_ROW_HEIGHT);
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, height), Sense::click());
    paint_control_state(ui, &response, MENU_ROW_RADIUS, palette);
    let accessible = format!("{text} {detail}");
    response.widget_info(|| {
        egui::WidgetInfo::selected(
            egui::Role::Button,
            response.enabled(),
            selected,
            &accessible,
        )
    });
    let top = rect.center().y - (title.size().y + SPACE_2 + detail_galley.size().y) / 2.0;
    let left = rect.left() + SPACE_10;
    let title_height = title.size().y;
    ui.painter()
        .galley(Pos2::new(left, top), title, title_color);
    ui.painter().galley(
        Pos2::new(left, top + title_height + SPACE_2),
        detail_galley,
        palette.muted,
    );
    if selected {
        let check = Rect::from_center_size(
            Pos2::new(rect.right() - SPACE_12, rect.center().y),
            Vec2::splat(SPACE_14),
        );
        crate::ui::icons::draw_check(ui.painter(), check, palette.text);
    }
    let clicked = response.clicked();
    if clicked {
        ui.close();
    }
    clicked
}

/// A row with a small on/off pill on the right.
pub(super) fn toggle_button(
    ui: &mut egui::Ui,
    label: &str,
    on: bool,
    palette: &Palette,
) -> egui::Response {
    let response = menu_button(ui, label, "", palette);
    let rect = response.rect;
    let pill = Rect::from_min_size(
        rect.max + Vec2::new(-SPACE_40, -SPACE_22),
        Vec2::new(SPACE_30, SPACE_16),
    );
    ui.painter().rect_filled(
        pill,
        CornerRadius::same(POPOVER_RADIUS),
        if on { palette.accent } else { palette.hover },
    );
    let knob_x = if on {
        pill.max.x - SPACE_10
    } else {
        pill.min.x + SPACE_10
    };
    ui.painter()
        .circle_filled(Pos2::new(knob_x, pill.center().y), SPACE_6, Color32::WHITE);
    response
}
