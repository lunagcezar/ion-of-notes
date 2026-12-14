use egui::{Align, Color32, ComboBox, Layout, RichText, Sense, Stroke, Vec2};

use super::super::super::constants::{
    FONT_CAPTION, SETTINGS_CONTROL_WIDTH, SPACE_4, SPACE_8, SPACE_14, SPACE_18, SPACE_28, SPACE_32,
};
use super::super::super::palette::{Palette, strong_font};
use super::super::super::settings_search::SettingsRow;

/// Settings rows use the same text column for a menu, switch or action.
pub(super) fn setting_row<R>(
    ui: &mut egui::Ui,
    row: &SettingsRow,
    palette: &Palette,
    control: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    let width = ui.available_width();
    let control_width = SETTINGS_CONTROL_WIDTH.min(width * 0.44);
    let text_width = width - control_width - SPACE_14;
    let response = ui
        .horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = SPACE_14;
            ui.allocate_ui_with_layout(
                Vec2::new(text_width, 0.0),
                Layout::top_down(Align::Min),
                |ui| {
                    ui.set_width(text_width);
                    ui.add(
                        egui::Label::new(
                            RichText::new(row.title)
                                .font(strong_font(FONT_CAPTION))
                                .color(palette.text),
                        )
                        .wrap(),
                    );
                    ui.add_space(SPACE_4);
                    ui.add(
                        egui::Label::new(
                            RichText::new(row.description)
                                .size(FONT_CAPTION)
                                .color(palette.muted),
                        )
                        .wrap(),
                    );
                },
            );
            ui.allocate_ui_with_layout(
                Vec2::new(control_width, SPACE_32),
                Layout::right_to_left(Align::Center),
                |ui| {
                    ui.spacing_mut().interact_size.y = SPACE_28;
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
) -> Option<T> {
    let selected = options
        .iter()
        .find(|(option, _)| *option == value)
        .map(|(_, label)| *label)
        .unwrap_or_default();
    ComboBox::from_id_salt(row.id)
        .selected_text(selected)
        .width(ui.available_width())
        .show_ui(ui, |ui| {
            let mut changed = None;
            for &(option, label) in options {
                let current = option == value;
                let text = if current {
                    format!("✓  {label}")
                } else {
                    format!("     {label}")
                };
                if ui.selectable_label(current, text).clicked() && !current {
                    changed = Some(option);
                }
            }
            changed
        })
        .inner
        .flatten()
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
