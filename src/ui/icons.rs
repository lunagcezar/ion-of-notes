//! Chrome icon painting.
//!
//! Every icon in this module comes from the `egui_material_icons` package
//! (Material Symbols, outline style). The helpers below only choose the glyph,
//! size and color; no original path artwork is kept here (spec-164).

use egui::{Color32, CornerRadius, FontFamily, FontId, Pos2, Rect, Sense, Stroke, Vec2};
use egui_material_icons::{MaterialIcon, icons};

use super::constants::STROKE_HAIRLINE;
use super::palette::Palette;

/// Paint a small icon button with the requested interaction sense. Shared by
/// the clickable and the draggable variants (DRY).
fn icon_button_with_sense(
    ui: &mut egui::Ui,
    size: f32,
    palette: &Palette,
    sense: Sense,
    draw: impl FnOnce(&egui::Painter, Rect, Color32),
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(size), sense);
    if response.hovered() {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(4), palette.hover);
    }
    let color = if response.hovered() {
        palette.text
    } else {
        palette.muted
    };
    draw(ui.painter(), rect, color);
    response
}

/// A small clickable icon.
pub(super) fn icon_button(
    ui: &mut egui::Ui,
    size: f32,
    palette: &Palette,
    draw: impl FnOnce(&egui::Painter, Rect, Color32),
) -> egui::Response {
    icon_button_with_sense(ui, size, palette, Sense::click(), draw)
}

#[allow(dead_code)]
/// A small icon that is both clickable and draggable (the block reorder grip).
pub(super) fn drag_icon_button(
    ui: &mut egui::Ui,
    size: f32,
    palette: &Palette,
    draw: impl FnOnce(&egui::Painter, Rect, Color32),
) -> egui::Response {
    icon_button_with_sense(ui, size, palette, Sense::click_and_drag(), draw)
}

/// A glyph-only clickable area, used by the tab strip and breadcrumb bar.
pub(super) fn glyph_button(
    ui: &mut egui::Ui,
    size: Vec2,
    palette: &Palette,
    draw: impl FnOnce(&egui::Painter, Rect, Color32),
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    if response.hovered() {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(4), palette.hover);
    }
    let color = if response.hovered() {
        palette.text
    } else {
        palette.muted
    };
    draw(ui.painter(), rect, color);
    response
}

/// The optical icon size used by compact controls. The clamp keeps a 16 px
/// sidebar row and a 28 px toolbar button visually consistent instead of
/// scaling the glyph with the whole click target.
fn chrome_icon_size(rect: Rect) -> f32 {
    (rect.height() * 0.88).clamp(14.0, 20.0)
}

/// Paint one package icon centered by its ink bounds.
pub(super) fn draw_material_icon(
    painter: &egui::Painter,
    rect: Rect,
    icon: MaterialIcon,
    color: Color32,
) {
    draw_material_icon_at_size(painter, rect, icon, color, chrome_icon_size(rect));
}

/// Paint one package icon at an explicit optical size.
pub(super) fn draw_material_icon_at_size(
    painter: &egui::Painter,
    rect: Rect,
    icon: MaterialIcon,
    color: Color32,
    size: f32,
) {
    draw_material_icon_styled(painter, rect, icon.outlined(), color, size);
}

/// Explicit filled variant, used for the sidebar "has content" document.
pub(super) fn draw_material_icon_filled(
    painter: &egui::Painter,
    rect: Rect,
    icon: MaterialIcon,
    color: Color32,
    size: f32,
) {
    draw_material_icon_styled(painter, rect, icon.filled(), color, size);
}

fn draw_material_icon_styled(
    painter: &egui::Painter,
    rect: Rect,
    icon: MaterialIcon,
    color: Color32,
    size: f32,
) {
    draw_glyph_in_family(
        painter,
        rect,
        icon.codepoint,
        size,
        color,
        icon.font_family(),
    );
}

pub(super) fn draw_plus(painter: &egui::Painter, rect: Rect, color: Color32) {
    draw_material_icon(painter, rect, icons::ICON_ADD, color);
}

pub(super) fn draw_dots(painter: &egui::Painter, rect: Rect, color: Color32) {
    draw_material_icon(painter, rect, icons::ICON_MORE_VERT, color);
}

pub(super) fn draw_ellipsis(painter: &egui::Painter, rect: Rect, color: Color32) {
    draw_material_icon(painter, rect, icons::ICON_MORE_HORIZ, color);
}

pub(super) fn draw_chevron(painter: &egui::Painter, rect: Rect, open: bool, color: Color32) {
    let icon = if open {
        icons::ICON_EXPAND_MORE
    } else {
        icons::ICON_CHEVRON_RIGHT
    };
    draw_material_icon(painter, rect, icon, color);
}

pub(super) fn draw_search(painter: &egui::Painter, rect: Rect, color: Color32) {
    draw_material_icon(painter, rect, icons::ICON_SEARCH, color);
}

pub(super) fn draw_inbox(painter: &egui::Painter, rect: Rect, color: Color32) {
    draw_material_icon(painter, rect, icons::ICON_INBOX, color);
}

pub(super) fn draw_notifications(painter: &egui::Painter, rect: Rect, color: Color32) {
    draw_material_icon(painter, rect, icons::ICON_NOTIFICATIONS, color);
}

pub(super) fn draw_tune(painter: &egui::Painter, rect: Rect, color: Color32) {
    draw_material_icon(painter, rect, icons::ICON_TUNE, color);
}

pub(super) fn draw_error(painter: &egui::Painter, rect: Rect, color: Color32) {
    draw_material_icon(painter, rect, icons::ICON_ERROR, color);
}

pub(super) fn draw_page(painter: &egui::Painter, rect: Rect, color: Color32) {
    draw_material_icon(painter, rect, icons::ICON_DESCRIPTION, color);
}

/// Sidebar document glyph: filled description for a page with content, draft
/// for a blank page (spec-170).
pub(super) fn draw_page_state(
    painter: &egui::Painter,
    rect: Rect,
    color: Color32,
    has_content: bool,
) {
    if has_content {
        draw_material_icon_filled(
            painter,
            rect,
            icons::ICON_DESCRIPTION,
            color,
            chrome_icon_size(rect),
        );
    } else {
        draw_material_icon(painter, rect, icons::ICON_DESCRIPTION, color);
    }
}

pub(super) fn draw_star(painter: &egui::Painter, rect: Rect, color: Color32) {
    draw_material_icon(painter, rect, icons::ICON_STAR, color);
}

pub(super) fn draw_favorite_star(painter: &egui::Painter, rect: Rect, _color: Color32) {
    draw_material_icon_filled(
        painter,
        rect,
        egui_material_icons::icons::ICON_STAR,
        Color32::from_rgb(220, 169, 79),
        chrome_icon_size(rect),
    );
}

pub(super) fn favorite_glyph(favorite: bool) -> fn(&egui::Painter, Rect, Color32) {
    if favorite {
        draw_favorite_star
    } else {
        draw_star
    }
}

pub(super) fn draw_settings(painter: &egui::Painter, rect: Rect, color: Color32) {
    draw_material_icon(painter, rect, icons::ICON_SETTINGS, color);
}

pub(super) fn draw_panel(painter: &egui::Painter, rect: Rect, color: Color32) {
    draw_material_icon(painter, rect, icons::ICON_VIEW_SIDEBAR, color);
}

pub(super) fn draw_note(painter: &egui::Painter, rect: Rect, color: Color32) {
    draw_material_icon(painter, rect, icons::ICON_STICKY_NOTE_2, color);
}

pub(super) fn draw_comment(painter: &egui::Painter, rect: Rect, color: Color32) {
    draw_material_icon(painter, rect, icons::ICON_CHAT_BUBBLE, color);
}

pub(super) fn draw_person(painter: &egui::Painter, rect: Rect, color: Color32) {
    draw_material_icon(painter, rect, icons::ICON_PERSON, color);
}

pub(super) fn draw_lock(painter: &egui::Painter, rect: Rect, color: Color32) {
    draw_material_icon(painter, rect, icons::ICON_LOCK, color);
}

pub(super) fn draw_arrow_left(painter: &egui::Painter, rect: Rect, color: Color32) {
    draw_material_icon(painter, rect, icons::ICON_CHEVRON_LEFT, color);
}

pub(super) fn draw_arrow_right(painter: &egui::Painter, rect: Rect, color: Color32) {
    draw_material_icon(painter, rect, icons::ICON_CHEVRON_RIGHT, color);
}

pub(super) fn draw_arrow_up(painter: &egui::Painter, rect: Rect, color: Color32) {
    draw_material_icon(painter, rect, icons::ICON_ARROW_UPWARD, color);
}

/// Notion-style send control: a filled circle with one upward arrow. It is
/// disabled (muted) while the composer is empty (spec-176).
pub(super) fn send_button(
    ui: &mut egui::Ui,
    size: f32,
    palette: &Palette,
    enabled: bool,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
    let fill = if enabled {
        palette.accent
    } else {
        palette.hover
    };
    ui.painter().circle_filled(rect.center(), size / 2.0, fill);
    let icon_rect = Rect::from_center_size(rect.center(), Vec2::splat(size * 0.6));
    draw_arrow_up(
        ui.painter(),
        icon_rect,
        if enabled {
            Color32::WHITE
        } else {
            palette.muted
        },
    );
    if response.hovered() && enabled {
        ui.painter().circle_stroke(
            rect.center(),
            size / 2.0,
            Stroke::new(STROKE_HAIRLINE, palette.border),
        );
    }
    response
}

pub(super) fn draw_minus(painter: &egui::Painter, rect: Rect, color: Color32) {
    draw_material_icon(painter, rect, icons::ICON_REMOVE, color);
}

pub(super) fn draw_square(painter: &egui::Painter, rect: Rect, color: Color32) {
    draw_material_icon(painter, rect, icons::ICON_CROP_SQUARE, color);
}

pub(super) fn draw_close(painter: &egui::Painter, rect: Rect, color: Color32) {
    draw_material_icon(painter, rect, icons::ICON_CLOSE, color);
}

pub(super) fn draw_library(painter: &egui::Painter, rect: Rect, color: Color32) {
    draw_material_icon(painter, rect, icons::ICON_LIBRARY_BOOKS, color);
}

pub(super) fn draw_sliders(painter: &egui::Painter, rect: Rect, color: Color32) {
    draw_material_icon(painter, rect, icons::ICON_TUNE, color);
}

pub(super) fn draw_grid(painter: &egui::Painter, rect: Rect, color: Color32) {
    draw_material_icon(painter, rect, icons::ICON_GRID_VIEW, color);
}

pub(super) fn draw_help(painter: &egui::Painter, rect: Rect, color: Color32) {
    draw_material_icon(painter, rect, icons::ICON_HELP, color);
}

pub(super) fn draw_link(painter: &egui::Painter, rect: Rect, color: Color32) {
    draw_material_icon(painter, rect, icons::ICON_LINK, color);
}

pub(super) fn draw_attachment(painter: &egui::Painter, rect: Rect, color: Color32) {
    draw_material_icon(painter, rect, icons::ICON_ATTACHMENT, color);
}

pub(super) fn draw_mention(painter: &egui::Painter, rect: Rect, color: Color32) {
    draw_material_icon(painter, rect, icons::ICON_ALTERNATE_EMAIL, color);
}

pub(super) fn draw_share(painter: &egui::Painter, rect: Rect, color: Color32) {
    draw_material_icon(painter, rect, icons::ICON_IOS_SHARE, color);
}

pub(super) fn draw_menu(painter: &egui::Painter, rect: Rect, color: Color32) {
    draw_material_icon(painter, rect, icons::ICON_MENU, color);
}

pub(super) fn draw_pen(painter: &egui::Painter, rect: Rect, color: Color32) {
    draw_material_icon(painter, rect, icons::ICON_EDIT, color);
}

pub(super) fn draw_chat(painter: &egui::Painter, rect: Rect, color: Color32) {
    draw_material_icon(painter, rect, icons::ICON_CHAT_BUBBLE, color);
}

pub(super) fn draw_check(painter: &egui::Painter, rect: Rect, color: Color32) {
    draw_material_icon(painter, rect, icons::ICON_CHECK, color);
}

pub(super) fn draw_emoji(painter: &egui::Painter, rect: Rect, color: Color32) {
    draw_material_icon(painter, rect, icons::ICON_EMOJI_EMOTIONS, color);
}

/// The animated list bullet is still a package glyph, only much smaller than a
/// chrome icon.
pub(super) fn draw_bullet_dot(painter: &egui::Painter, rect: Rect, color: Color32) {
    let size = (rect.height() * 0.36).clamp(4.0, 8.0);
    draw_material_icon_at_size(painter, rect, icons::ICON_CIRCLE, color, size);
}

/// A checked/unchecked to-do box from the same package.
pub(super) fn draw_check_box(painter: &egui::Painter, rect: Rect, checked: bool, color: Color32) {
    let icon = if checked {
        icons::ICON_CHECK_BOX
    } else {
        icons::ICON_CHECK_BOX_OUTLINE_BLANK
    };
    draw_material_icon(painter, rect, icon, color);
}

fn draw_glyph_in_family(
    painter: &egui::Painter,
    rect: Rect,
    label: &str,
    size: f32,
    color: Color32,
    family: FontFamily,
) {
    let galley = painter.layout_no_wrap(label.to_string(), FontId::new(size, family), color);
    let bounds = galley_ink_bounds(&galley);
    let pos = rect.center() - bounds.center().to_vec2();
    painter.galley(pos, galley, color);
}

pub(super) fn galley_ink_bounds(galley: &egui::Galley) -> Rect {
    if galley.mesh_bounds.is_positive() {
        galley.mesh_bounds
    } else {
        Rect::from_min_size(Pos2::ZERO, galley.size())
    }
}

/// Draw a text glyph centered by its tight ink bounds.
///
/// Font boxes include ascent/descent space that differs per face and per
/// emoji, so centering the box leaves letters and color glyphs visibly high or
/// low. `Galley::mesh_bounds` is the actual drawn ink; using its center makes
/// the same helper correct for letters, symbols and emoji (spec-159).
pub fn draw_glyph_centered(
    painter: &egui::Painter,
    rect: Rect,
    label: &str,
    size: f32,
    color: Color32,
) {
    draw_glyph_in_family(painter, rect, label, size, color, FontFamily::Proportional);
}

/// The icon to draw for a page: the explicit icon when present, otherwise the
/// uppercase first letter of the title (spec-065).
pub fn page_icon_letter(icon: &str, title: &str) -> String {
    if !icon.trim().is_empty() {
        return icon.to_string();
    }
    title
        .trim()
        .chars()
        .next()
        .map(|ch| ch.to_uppercase().collect::<String>())
        .unwrap_or_else(|| "?".to_string())
}

/// Draw the icon that identifies a page (spec-013).
///
/// Empty (or the legacy literal `"book"`) means the default package book icon.
/// Page icons use `icon:<name>` and resolve through the Material catalog. A
/// legacy shape-prefixed value is migrated to `icon:<name>` when a workspace
/// loads, so the renderer never sees a legacy value (spec-164).
pub(super) fn draw_page_icon(
    painter: &egui::Painter,
    rect: Rect,
    icon: &str,
    palette: &Palette,
    large: bool,
) {
    if large {
        painter.rect_filled(rect, CornerRadius::same(12), palette.icon_bg);
    }
    let size = rect.height() * if large { 0.58 } else { 0.74 };
    if icon.is_empty() || icon == "book" {
        draw_material_icon_at_size(painter, rect, icons::ICON_MENU_BOOK, palette.text, size);
        return;
    }
    if let Some(id) = icon.strip_prefix("asset:") {
        let assets = painter.ctx().data(|data| {
            data.get_temp::<Vec<crate::model::ImageAsset>>(egui::Id::unique("workspace_assets"))
        });
        if let Some(asset) = assets
            .as_deref()
            .and_then(|assets| assets.iter().find(|asset| asset.id == id))
            && super::image_asset::paint(painter, rect, asset)
        {
            return;
        }
    }
    if let Some(name) = icon.strip_prefix("icon:") {
        super::icon_catalog::draw_shape_at_size(painter, rect, name, palette.text, size);
        return;
    }
    let label = if let Some(reference) = icon.strip_prefix("path:") {
        // An uploaded image is represented by a small picture placeholder;
        // the reference itself is kept on the page for persistence.
        let _ = reference;
        "▧"
    } else {
        icon
    };
    draw_glyph_centered(painter, rect, label, size, palette.text);
}
