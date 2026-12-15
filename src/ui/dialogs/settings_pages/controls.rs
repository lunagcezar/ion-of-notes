use egui::{Align, Color32, Layout, RichText, Sense, Stroke, Vec2};

use super::super::super::constants::{
    FONT_CAPTION, SETTINGS_CONTROL_WIDTH, SPACE_4, SPACE_8, SPACE_14, SPACE_18, SPACE_28, SPACE_32,
};
use super::super::super::palette::{Palette, strong_font};
use super::super::super::settings_search::SettingsRow;

/// Center the action against the combined title and description, including
/// wrapped lines. Both columns use the height measured for the text.
pub(super) fn setting_row<R>(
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
                    ui.spacing_mut().button_padding = Vec2::new(10.0, 5.0);
                    control(ui)
                },
            )
            .inner
        })
        .inner;
    ui.add_space(SPACE_14);
    response
}

pub(super) fn choice<T: Copy + PartialEq>(
    ui: &mut egui::Ui,
    row: &SettingsRow,
    value: T,
    options: &[(T, &str)],
    palette: &Palette,
) -> Option<T> {
    let selected = options
        .iter()
        .find(|(option, _)| *option == value)
        .map(|(_, label)| *label)
        .unwrap_or_default();
    ui.push_id(row.id, |ui| {
        let width = ui.available_width();
        crate::ui::widgets::select_popup(
            ui,
            &crate::i18n::ui_text(selected),
            Some(width),
            palette,
            |ui| {
                options
                    .iter()
                    .find_map(|&(option, label)| {
                        crate::ui::widgets::select_option(
                            ui,
                            &crate::i18n::ui_text(label),
                            option == value,
                            palette,
                        )
                        .then_some(option)
                    })
                    .filter(|option| *option != value)
            },
        )
        .flatten()
    })
    .inner
}

pub(super) fn setting_switch(
    ui: &mut egui::Ui,
    row: &SettingsRow,
    enabled: bool,
    palette: &Palette,
) -> bool {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(SPACE_32, SPACE_18), Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::Switch, ui.is_enabled(), enabled, row.title)
    });
    let radius = rect.height() / 2.0;
    ui.painter().rect(
        rect,
        radius,
        if enabled {
            palette.accent
        } else {
            palette.selected
        },
        Stroke::new(
            1.0,
            if response.has_focus() || response.hovered() {
                palette.text
            } else {
                palette.border
            },
        ),
        egui::StrokeKind::Inside,
    );
    let center = egui::pos2(
        if enabled {
            rect.right() - radius
        } else {
            rect.left() + radius
        },
        rect.center().y,
    );
    ui.painter()
        .circle_filled(center, SPACE_8 - 2.0, Color32::WHITE);
    response.clicked()
}
