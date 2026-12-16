//! Shared page identity and bounded navigation labels.

use crate::model::Page;
use crate::ui::icons::{draw_page_icon, draw_page_state, page_icon_letter};
use crate::ui::palette::Palette;
use egui::{FontSelection, Pos2, Rect, Response, RichText, TextWrapMode, Ui, WidgetText};

pub(in crate::ui) fn paint_page_icon(
    painter: &egui::Painter,
    bounds: Rect,
    page: &Page,
    palette: &Palette,
) {
    if page.icon.trim().is_empty() {
        draw_page_state(painter, bounds, palette.muted, page.has_content());
    } else {
        draw_page_icon(
            painter,
            bounds,
            &page_icon_letter(&page.icon, &page.title),
            palette,
            false,
        );
    }
}

pub(in crate::ui) fn paint_navigation_label(
    ui: &Ui,
    bounds: Rect,
    title: &str,
    font_size: f32,
    palette: &Palette,
) {
    if bounds.width() <= 0.0 {
        return;
    }
    let label = WidgetText::from(RichText::new(title).size(font_size)).into_galley(
        ui,
        Some(TextWrapMode::Truncate),
        bounds.width(),
        FontSelection::Default,
    );
    ui.painter()
        .with_clip_rect(bounds.intersect(ui.clip_rect()))
        .galley(
            Pos2::new(bounds.left(), bounds.center().y - label.size().y / 2.0),
            label,
            palette.text,
        );
}

pub(in crate::ui) fn name_navigation_row(response: &Response, title: &str) {
    response
        .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, response.enabled(), title));
}
