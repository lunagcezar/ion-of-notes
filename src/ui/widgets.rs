//! Small shared UI widgets used by the floating windows and menus.
//!
//! These are presentation primitives only: they paint and return a response,
//! never mutate app state. Keeping them here avoids duplicating the same row
//! and popover frames across the dialog modules (DRY, spec-017).

use egui::{Align2, Color32, CornerRadius, FontId, Margin, Pos2, Rect, Sense, Stroke, Vec2};

use super::icons::{draw_close, draw_glyph_centered, icon_button};
use super::palette::{Palette, strong_font};
use crate::ui::constants::{
    DIALOG_RADIUS, DIALOG_WIDE_PADDING, FONT_BODY, FONT_CAPTION, FONT_ROW, FONT_SUBTITLE,
    MENU_ROW_HEIGHT, MENU_ROW_RADIUS, MENU_TEXT_SIZE, POPOVER_PADDING, POPOVER_RADIUS, ROW_RADIUS,
    SECTION_LABEL_HEIGHT, SPACE_6, SPACE_8, SPACE_10, SPACE_12, SPACE_14, SPACE_16, SPACE_18,
    SPACE_20, SPACE_22, SPACE_24, SPACE_28, SPACE_30, SPACE_40, STROKE_HAIRLINE,
};

/// Semantic container surfaces. Components choose the role; the frame owns the
/// fill, stroke, radius and padding so they cannot drift apart (spec-182).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum SurfaceKind {
    /// Floating settings, history and picker windows.
    Dialog,
    /// Context menus, reactions and block comments.
    Popover,
}

/// Build the shared frame for one semantic surface.
pub(super) fn surface_frame(palette: &Palette, kind: SurfaceKind) -> egui::Frame {
    match kind {
        SurfaceKind::Dialog => egui::Frame::NONE
            .fill(palette.content)
            .corner_radius(CornerRadius::same(DIALOG_RADIUS))
            .inner_margin(Margin::same(DIALOG_WIDE_PADDING as i8))
            .stroke(Stroke::new(STROKE_HAIRLINE, palette.border)),
        SurfaceKind::Popover => popover_frame_compact(palette),
    }
}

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

/// Standard field styling for forms, including password and validation fields.
pub(super) fn text_field(value: &mut String) -> egui::TextEdit<'_> {
    egui::TextEdit::singleline(value)
        .font(FontId::proportional(FONT_ROW))
        .margin(Margin::symmetric(SPACE_10 as i8, SPACE_6 as i8))
        .min_size(Vec2::new(0.0, super::constants::PICKER_FILTER_HEIGHT))
        .align(Align2::LEFT_CENTER)
}

/// An inset single-line field with optional room for a clear action.
pub(super) fn input_field(
    ui: &mut egui::Ui,
    query: &mut String,
    hint: &str,
    width: f32,
    clearable: bool,
    limit: usize,
    palette: &Palette,
) -> egui::Response {
    let width = width.min(ui.available_width()).max(0.0);
    let (rect, _) = ui.allocate_exact_size(
        Vec2::new(width, super::constants::PICKER_FILTER_HEIGHT),
        Sense::hover(),
    );
    ui.painter()
        .rect_filled(rect, CornerRadius::same(ROW_RADIUS), palette.hover);
    let text_rect = Rect::from_min_max(
        rect.min + Vec2::new(SPACE_8, 0.0),
        Pos2::new(
            (rect.right()
                - if clearable {
                    super::constants::SPACE_24
                } else {
                    SPACE_8
                })
            .max(rect.left() + SPACE_8),
            rect.bottom(),
        ),
    );
    let mut response = ui.put(
        text_rect,
        egui::TextEdit::singleline(query)
            .frame(egui::Frame::NONE)
            .font(FontId::proportional(FONT_ROW))
            .hint_text(hint)
            .char_limit(limit)
            .margin(egui::Margin::ZERO)
            .min_size(text_rect.size())
            .desired_width(text_rect.width())
            .align(Align2::LEFT_CENTER)
            .text_color(palette.text),
    );
    if !clearable || query.is_empty() {
        return response;
    }
    let clear_rect = Rect::from_center_size(
        Pos2::new(rect.right() - SPACE_12, rect.center().y),
        Vec2::splat(SPACE_12),
    );
    let clear = ui.interact(clear_rect, response.id.with("clear"), Sense::click());
    if clear.hovered() {
        ui.painter()
            .rect_filled(clear_rect, CornerRadius::same(ROW_RADIUS), palette.selected);
    }
    super::icons::draw_material_icon(
        ui.painter(),
        clear_rect,
        egui_material_icons::icons::ICON_CLOSE,
        palette.muted,
    );
    if clear.clicked() && !query.is_empty() {
        query.clear();
        response.mark_changed();
        response.request_focus();
    }
    response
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
    .corner_radius(CornerRadius::same(ROW_RADIUS))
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

/// A compact window frame shared by the popovers.
pub(super) fn popover_frame(palette: &Palette) -> egui::Frame {
    egui::Frame::NONE
        .fill(palette.content)
        .corner_radius(CornerRadius::same(DIALOG_RADIUS))
        .inner_margin(Margin::same(SPACE_14 as i8))
        .stroke(Stroke::new(STROKE_HAIRLINE, palette.border))
}

/// A compact window frame shared by the context popovers.
pub(super) fn popover_frame_compact(palette: &Palette) -> egui::Frame {
    egui::Frame::NONE
        .fill(palette.content)
        .corner_radius(CornerRadius::same(POPOVER_RADIUS))
        .inner_margin(Margin::same(POPOVER_PADDING as i8))
        .stroke(Stroke::new(STROKE_HAIRLINE, palette.border))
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

pub(super) fn menu_popup<'a>(button: &egui::Response, palette: &Palette) -> egui::Popup<'a> {
    egui::Popup::menu(button)
        .frame(popover_frame_compact(palette))
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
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
        .show(|ui| {
            ui.set_width(
                width
                    .min(ui.ctx().viewport_rect().width() - SPACE_24)
                    .max(1.0),
            );
            contents(ui);
        });
}

pub(super) fn dropdown_button(
    ui: &mut egui::Ui,
    label: &str,
    width: Option<f32>,
    palette: &Palette,
) -> egui::Response {
    button_with_detail(ui, label, ButtonStyle::Dropdown(width), None, None, palette)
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
    let response = menu_button(ui, text, if selected { "✓" } else { "" }, palette);
    if response.clicked() {
        ui.close();
    }
    response.clicked()
}

/// A clickable row with a label and an optional shortcut hint.
pub(super) fn menu_button(
    ui: &mut egui::Ui,
    label: &str,
    hint: &str,
    palette: &Palette,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), MENU_ROW_HEIGHT),
        Sense::click(),
    );
    if response.hovered() {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(MENU_ROW_RADIUS), palette.hover);
    }
    let mut job = egui::text::LayoutJob::simple_singleline(
        label.to_owned(),
        FontId::proportional(MENU_TEXT_SIZE),
        palette.text,
    );
    let reserve = if hint.is_empty() { SPACE_10 } else { SPACE_40 };
    job.wrap.max_width = (rect.width() - SPACE_10 - reserve).max(1.0);
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    let galley = ui.painter().layout_job(job);
    ui.painter().galley(
        Pos2::new(
            rect.left() + SPACE_10,
            rect.center().y - galley.size().y / 2.0,
        ),
        galley,
        palette.text,
    );
    if !hint.is_empty() {
        ui.painter().text(
            rect.max + Vec2::new(-SPACE_8, -MENU_ROW_HEIGHT / 2.0),
            Align2::RIGHT_CENTER,
            hint,
            FontId::proportional(FONT_CAPTION),
            palette.muted,
        );
    }
    response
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

/// Button sizes and emphasis for content panels and inline toolbars.
#[derive(Clone, Copy)]
pub(super) enum ButtonStyle {
    Tab(bool),
    AnimatedTab { selected: bool, label_fraction: f32 },
    Small,
    Danger,
    Primary,
    PrimaryPill,
    Dropdown(Option<f32>),
}

pub(super) fn tab_button(
    ui: &mut egui::Ui,
    label: &str,
    selected: bool,
    icon: Option<egui_material_icons::MaterialIcon>,
    palette: &Palette,
) -> egui::Response {
    tab_button_with_detail(ui, label, selected, icon, None, palette)
}

pub(super) fn tab_button_with_detail(
    ui: &mut egui::Ui,
    label: &str,
    selected: bool,
    icon: Option<egui_material_icons::MaterialIcon>,
    detail: Option<&str>,
    palette: &Palette,
) -> egui::Response {
    button_with_detail(ui, label, ButtonStyle::Tab(selected), icon, detail, palette)
}

/// Keep the icon fixed as the space available to the label expands.
pub(super) fn animated_icon_tab(
    ui: &mut egui::Ui,
    label: &str,
    selected: bool,
    icon: egui_material_icons::MaterialIcon,
    label_fraction: f32,
    palette: &Palette,
) -> egui::Response {
    action_button(
        ui,
        label,
        ButtonStyle::AnimatedTab {
            selected,
            label_fraction,
        },
        Some(icon),
        palette,
    )
}

/// Keep one gap between adjacent tabs and between wrapped rows of tabs.
pub(super) fn tab_strip<R>(ui: &mut egui::Ui, tabs: impl FnOnce(&mut egui::Ui) -> R) -> R {
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing = Vec2::splat(super::constants::TAB_BUTTON_GAP);
        ui.spacing_mut().interact_size.y = super::constants::TAB_BUTTON_HEIGHT;
        ui.horizontal_wrapped(tabs).inner
    })
    .inner
}

/// Share native button interaction, padding and a visually centered glyph.
pub(super) fn action_button(
    ui: &mut egui::Ui,
    label: &str,
    style: ButtonStyle,
    icon: Option<egui_material_icons::MaterialIcon>,
    palette: &Palette,
) -> egui::Response {
    button_with_detail(ui, label, style, icon, None, palette)
}

fn button_with_detail(
    ui: &mut egui::Ui,
    label: &str,
    style: ButtonStyle,
    icon: Option<egui_material_icons::MaterialIcon>,
    detail: Option<&str>,
    palette: &Palette,
) -> egui::Response {
    use super::constants::{
        ACTION_BUTTON_RADIUS, BUTTON_CONTENT_GAP, SMALL_BUTTON_HEIGHT, SMALL_BUTTON_ICON,
        SMALL_BUTTON_PAD_X, SMALL_BUTTON_PAD_Y, TAB_BUTTON_HEIGHT, TAB_BUTTON_PAD_X,
        TAB_BUTTON_PAD_Y,
    };
    let compact = matches!(style, ButtonStyle::Small | ButtonStyle::Danger);
    let primary = matches!(style, ButtonStyle::Primary | ButtonStyle::PrimaryPill);
    let selected = matches!(
        style,
        ButtonStyle::Tab(true) | ButtonStyle::AnimatedTab { selected: true, .. }
    );
    let (height, padding, size, font_size) = if compact {
        (
            SMALL_BUTTON_HEIGHT,
            Vec2::new(SMALL_BUTTON_PAD_X, SMALL_BUTTON_PAD_Y),
            SMALL_BUTTON_ICON,
            FONT_CAPTION,
        )
    } else {
        (
            TAB_BUTTON_HEIGHT,
            Vec2::new(TAB_BUTTON_PAD_X, TAB_BUTTON_PAD_Y),
            SPACE_16,
            FONT_ROW,
        )
    };
    let color = if primary {
        Color32::WHITE
    } else if matches!(style, ButtonStyle::Danger) {
        palette.danger
    } else if selected || matches!(style, ButtonStyle::Dropdown(_)) {
        palette.text
    } else {
        palette.muted
    };
    ui.scope(|ui| {
        ui.spacing_mut().button_padding = padding;
        let text = egui::RichText::new(label).size(font_size).color(color);
        let mut atoms = egui::Atoms::new(());
        let glyph = |icon| {
            egui::Atom::from(egui::AtomKind::closure(move |_ui, _args| {
                egui::IntoSizedResult {
                    intrinsic_size: Vec2::splat(size),
                    sized: egui::SizedAtomKind::Paint {
                        size: Vec2::splat(size),
                        paint: std::sync::Arc::new(move |ui, args| {
                            super::icons::draw_material_icon_at_size(
                                ui.painter(),
                                args.rect,
                                icon,
                                color,
                                size,
                            );
                        }),
                    },
                }
            }))
        };
        if let Some(icon) = icon {
            atoms.push_right(glyph(icon));
        }
        if let ButtonStyle::AnimatedTab { label_fraction, .. } = style {
            if label_fraction > 0.0 {
                let galley = ui.painter().layout_no_wrap(
                    label.to_owned(),
                    FontId::proportional(font_size),
                    color,
                );
                let intrinsic_size = Vec2::new(
                    ((galley.size().x + BUTTON_CONTENT_GAP) * label_fraction - BUTTON_CONTENT_GAP)
                        .max(0.0),
                    galley.size().y,
                );
                if intrinsic_size.x > 0.0 {
                    atoms.push_right(egui::Atom::from(egui::AtomKind::closure(
                        move |_ui, _args| {
                            let galley = galley.clone();
                            egui::IntoSizedResult {
                                intrinsic_size,
                                sized: egui::SizedAtomKind::Paint {
                                    size: intrinsic_size,
                                    paint: std::sync::Arc::new(move |ui, args| {
                                        ui.painter().with_clip_rect(args.rect).galley(
                                            args.rect.min,
                                            galley.clone(),
                                            color,
                                        );
                                    }),
                                },
                            }
                        },
                    )));
                }
            }
        } else if !label.is_empty() {
            atoms.push_right(text);
        }
        if let Some(detail) = detail {
            atoms.push_right(
                egui::RichText::new(detail)
                    .size(FONT_CAPTION)
                    .color(palette.muted),
            );
        }
        let mut button = egui::Button::new(atoms).gap(BUTTON_CONTENT_GAP);
        if matches!(style, ButtonStyle::Dropdown(_)) {
            button = button.right_text(glyph(egui_material_icons::icons::ICON_EXPAND_MORE));
        }
        if primary {
            button = button.fill(palette.accent);
        }
        let radius = if matches!(
            style,
            ButtonStyle::Tab(_) | ButtonStyle::AnimatedTab { .. } | ButtonStyle::PrimaryPill
        ) {
            (height / 2.0) as u8
        } else {
            ACTION_BUTTON_RADIUS
        };
        let dropdown = matches!(style, ButtonStyle::Dropdown(_));
        if let ButtonStyle::Dropdown(Some(width)) = style {
            button = button.min_size(Vec2::new((width - 2.0 * padding.x).max(0.0), height));
        } else {
            button = button.min_size(Vec2::new(0.0, height));
        }
        ui.add(
            button
                .truncate()
                .selected(selected)
                .frame_when_inactive(primary || selected || dropdown)
                .corner_radius(CornerRadius::same(radius)),
        )
    })
    .inner
}
