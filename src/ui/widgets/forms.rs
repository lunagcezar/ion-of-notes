//! Shared form fields and settings row layout.

use crate::ui::constants::{
    FONT_CAPTION, FONT_ROW, ICON_RADIUS, ROW_RADIUS, SETTINGS_CONTROL_WIDTH, SPACE_4, SPACE_6,
    SPACE_8, SPACE_10, SPACE_12, SPACE_14, SPACE_16, SPACE_20, SPACE_28, STROKE_HAIRLINE,
};
use crate::ui::palette::{Palette, strong_font};
use egui::{
    Align, Align2, CornerRadius, FontId, Layout, Margin, Pos2, Rect, RichText, Sense, Stroke, Vec2,
};

/// Labeled checkbox with the box and the label ink centered on one line.
///
/// Clicking either the box or the label toggles the bound value.
pub fn checkbox(
    ui: &mut egui::Ui,
    checked: &mut bool,
    label: &str,
    palette: &Palette,
) -> egui::Response {
    let available = ui.available_width();
    let max_text = (available - SPACE_16 - SPACE_8).max(1.0);
    let galley = egui::WidgetText::from(RichText::new(label).size(FONT_ROW).color(palette.text))
        .into_galley(
            ui,
            Some(egui::TextWrapMode::Truncate),
            max_text,
            egui::FontSelection::Default,
        );
    let height = galley.size().y.max(SPACE_20);
    let width = (SPACE_16 + SPACE_8 + galley.size().x).min(available);
    let (rect, mut response) =
        ui.allocate_exact_size(Vec2::new(width.max(SPACE_16), height), Sense::click());
    if response.enabled() && response.clicked() {
        *checked = !*checked;
        response.mark_changed();
    }
    let enabled = response.enabled();
    let selected = *checked;
    response
        .widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, enabled, selected, label));
    if ui.is_rect_visible(rect) {
        let box_rect = Rect::from_center_size(
            Pos2::new(rect.left() + SPACE_16 / 2.0, rect.center().y),
            Vec2::splat(SPACE_16),
        );
        let fill = if selected {
            palette.accent
        } else if response.hovered() {
            palette.selected
        } else {
            palette.hover
        };
        let border = if selected {
            palette.accent
        } else {
            palette.muted
        };
        ui.painter().rect_filled(
            box_rect,
            CornerRadius::same(ICON_RADIUS),
            if enabled { fill } else { palette.hover },
        );
        ui.painter().rect_stroke(
            box_rect,
            CornerRadius::same(ICON_RADIUS),
            Stroke::new(STROKE_HAIRLINE, border),
            egui::StrokeKind::Inside,
        );
        if selected {
            crate::ui::icons::draw_check(
                ui.painter(),
                box_rect.shrink(SPACE_4),
                egui::Color32::WHITE,
            );
        }
        let ink = crate::ui::icons::galley_ink_bounds(&galley);
        let text_pos = Pos2::new(box_rect.right() + SPACE_8, rect.center().y - ink.center().y);
        let color = if enabled { palette.text } else { palette.muted };
        ui.painter().galley(text_pos, galley, color);
    }
    super::controls::paint_focus_outline(ui, &response, CornerRadius::same(ROW_RADIUS), palette);
    response
}

/// Standard field styling for forms, including password and validation fields.
pub(in crate::ui) fn text_field(value: &mut String) -> egui::TextEdit<'_> {
    egui::TextEdit::singleline(value)
        .font(FontId::proportional(FONT_ROW))
        .margin(Margin::symmetric(SPACE_10 as i8, SPACE_6 as i8))
        .min_size(Vec2::new(0.0, crate::ui::constants::PICKER_FILTER_HEIGHT))
        .align(Align2::LEFT_CENTER)
}

/// An inset single-line field with optional room for a clear action.
pub(in crate::ui) fn input_field(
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
        Vec2::new(width, crate::ui::constants::PICKER_FILTER_HEIGHT),
        Sense::hover(),
    );
    ui.painter()
        .rect_filled(rect, CornerRadius::same(ROW_RADIUS), palette.hover);
    let text_rect = Rect::from_min_max(
        rect.min + Vec2::new(SPACE_8, 0.0),
        Pos2::new(
            (rect.right()
                - if clearable {
                    crate::ui::constants::SPACE_24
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
    clear.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::Role::Button,
            clear.enabled(),
            crate::i18n::ui_text("Clear field"),
        )
    });
    if clear.hovered() || clear.has_focus() {
        ui.painter()
            .rect_filled(clear_rect, CornerRadius::same(ROW_RADIUS), palette.selected);
    }
    crate::ui::icons::draw_material_icon(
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

/// Center the action against the combined title and description, including
/// wrapped lines. Both columns use the height measured for the text.
pub(in crate::ui) fn setting_row<R>(
    ui: &mut egui::Ui,
    title: &str,
    description: &str,
    palette: &Palette,
    control: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    let width = ui.available_width();
    let control_width = SETTINGS_CONTROL_WIDTH.min(width * 0.44);
    let text_width = (width - control_width - SPACE_14).max(0.0);
    let layout_text = |text: RichText| {
        egui::WidgetText::from(text).into_galley(
            ui,
            Some(egui::TextWrapMode::Wrap),
            text_width,
            egui::FontSelection::Default,
        )
    };
    let title = layout_text(
        RichText::new(crate::i18n::ui_text(title))
            .font(strong_font(FONT_CAPTION))
            .color(palette.text),
    );
    let description = layout_text(
        RichText::new(crate::i18n::ui_text(description))
            .size(FONT_CAPTION)
            .color(palette.muted),
    );
    let text_height = title.size().y + SPACE_4 + description.size().y;
    let height = text_height.max(SPACE_28);
    let response = ui
        .horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = SPACE_14;
            ui.allocate_ui_with_layout(
                Vec2::new(text_width, height),
                Layout::top_down(Align::Min),
                |ui| {
                    ui.set_width(text_width);
                    ui.spacing_mut().item_spacing.y = SPACE_4;
                    ui.add_space((height - text_height) / 2.0);
                    ui.label(title);
                    ui.label(description);
                },
            );
            ui.allocate_ui_with_layout(
                Vec2::new(control_width, height),
                Layout::right_to_left(Align::Center),
                |ui| {
                    ui.spacing_mut().interact_size.y = SPACE_28;
                    ui.spacing_mut().button_padding =
                        Vec2::new(SPACE_10, crate::ui::constants::SETTINGS_CONTROL_PAD_Y);
                    control(ui)
                },
            )
            .inner
        })
        .inner;
    ui.add_space(SPACE_14);
    response
}

/// Draw a labeled field whose width is bounded by the current form pane.
pub(in crate::ui) fn form_field(
    ui: &mut egui::Ui,
    label: &str,
    hint: &str,
    value: &mut String,
    max_width: f32,
    palette: &Palette,
) -> egui::Response {
    let label = form_label(ui, label, palette);
    ui.add(
        text_field(value)
            .desired_width(max_width.min(ui.available_width()))
            .hint_text(hint)
            .text_color(palette.text),
    )
    .labelled_by(label.id)
}

/// Mask editable credentials and avoid keeping their text in widget undo history.
pub(in crate::ui) fn credential_field(
    ui: &mut egui::Ui,
    label: Option<&str>,
    hint: &str,
    value: &mut String,
    max_width: f32,
    palette: &Palette,
) -> egui::Response {
    let label = label.map(|label| form_label(ui, label, palette));
    let mut output = text_field(value)
        .desired_width(max_width.min(ui.available_width()))
        .password(true)
        .hint_text(crate::i18n::ui_text(hint))
        .text_color(palette.text)
        .show(ui);
    output.state.clear_undoer();
    output.state.store(ui.ctx(), output.response.id);
    let response = output.response.response;
    match label {
        Some(label) => response.labelled_by(label.id),
        None => response,
    }
}

fn form_label(ui: &mut egui::Ui, label: &str, palette: &Palette) -> egui::Response {
    ui.label(
        RichText::new(crate::i18n::ui_text(label))
            .size(FONT_CAPTION)
            .color(palette.text),
    )
}
