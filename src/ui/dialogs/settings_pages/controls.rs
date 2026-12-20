use egui::{Color32, Sense, Stroke, Vec2};

use super::super::super::constants::{SPACE_8, SPACE_18, SPACE_32};
use super::super::super::palette::Palette;
use super::super::super::settings_search::SettingsRow;
pub(super) use crate::ui::widgets::setting_row;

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
    let label = crate::i18n::ui_text(row.title);
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::Switch, ui.is_enabled(), enabled, label.as_str())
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
