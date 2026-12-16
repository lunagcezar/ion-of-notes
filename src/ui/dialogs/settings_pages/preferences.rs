//! Desktop preferences, using anchored menus for multi-option controls.

use crate::model::{NumberFormat, TimeFormat};

use super::super::super::commands::Command;
use super::super::super::device_preferences::{StartPage, ThemeChoice};
use super::super::super::format::{DateStyle, DisplayTimeZone};
use super::super::super::palette::Palette;
use super::super::super::settings_search::SettingsRow;
use super::super::super::view::{ServerView, SettingsView};
use super::controls::{choice, setting_row, setting_switch};
use super::dictionaries::render_dictionary_picker;
use super::section_heading;

pub(in crate::ui::dialogs) fn render_preferences(
    ui: &mut egui::Ui,
    settings: &SettingsView,
    server: &ServerView,
    palette: &Palette,
    commands: &mut Vec<Command>,
    rows: &[&SettingsRow],
) {
    if let Some(status) = &settings.status {
        ui.colored_label(palette.danger, status);
    }
    let mut section = "";
    let mut device = settings.device.clone();
    for row in rows {
        if row.section != section {
            section = row.section;
            section_heading(ui, section, palette);
        }
        setting_row(ui, row.title, row.description, palette, |ui| match row.id {
            "theme" => pick(
                ui,
                row,
                &mut device.theme,
                &[
                    (ThemeChoice::System, "Use system setting"),
                    (ThemeChoice::Light, "Light"),
                    (ThemeChoice::Dark, "Dark"),
                ],
                palette,
            ),
            "high_contrast" => pick(
                ui,
                row,
                &mut device.high_contrast,
                &[(false, "Standard"), (true, "High contrast")],
                palette,
            ),
            "enter_new_line" => toggle(ui, row, &mut device.enter_new_line, palette),
            "language" => {
                if let Some(locale) = choice(
                    ui,
                    row,
                    settings.device.language.as_str(),
                    crate::i18n::SUPPORTED,
                    palette,
                ) {
                    device.language = locale.to_string();
                }
            }
            "number_format" => {
                device.number_format = choice(
                    ui,
                    row,
                    settings.number_format,
                    &[
                        (NumberFormat::Automatic, "Default"),
                        (NumberFormat::CommaThousands, "1,000,000.00"),
                        (NumberFormat::DotThousands, "1.000.000,00"),
                    ],
                    palette,
                )
                .or(device.number_format);
            }
            "time_format" => {
                device.time_format = choice(
                    ui,
                    row,
                    settings.time_format,
                    &[
                        (TimeFormat::Hour24, "24-hour"),
                        (TimeFormat::Hour12, "12-hour"),
                    ],
                    palette,
                )
                .or(device.time_format);
            }
            "spellchecker" => render_dictionary_picker(
                ui,
                row,
                &mut device.dictionaries,
                settings.spelling_error.as_deref(),
                palette,
                commands,
            ),
            "week_start" => toggle(ui, row, &mut device.monday_first, palette),
            "date_style" => pick(
                ui,
                row,
                &mut device.date_style,
                &[
                    (DateStyle::Full, "Full date"),
                    (DateStyle::Short, "Short date"),
                    (DateStyle::MonthDayYear, "Month/Day/Year"),
                    (DateStyle::DayMonthYear, "Day/Month/Year"),
                    (DateStyle::YearMonthDay, "Year/Month/Day"),
                    (DateStyle::Relative, "Relative"),
                    (DateStyle::Readable, "Abbreviated date and year"),
                    (DateStyle::Iso, "ISO date"),
                ],
                palette,
            ),
            "automatic_time_zone" => {
                let mut automatic = device.time_zone == DisplayTimeZone::Device;
                let before = automatic;
                toggle(ui, row, &mut automatic, palette);
                if automatic != before {
                    device.time_zone = if automatic {
                        DisplayTimeZone::Device
                    } else {
                        device
                            .manual_time_zone
                            .map(DisplayTimeZone::Named)
                            .unwrap_or(DisplayTimeZone::Utc)
                    };
                }
            }
            "time_zone" => {
                ui.add_enabled_ui(device.time_zone != DisplayTimeZone::Device, |ui| {
                    let width = ui.available_width();
                    crate::ui::widgets::select_popup(
                        ui,
                        device.time_zone.label(),
                        Some(width),
                        palette,
                        |ui| {
                            crate::ui::autoscroll::ScrollArea::vertical()
                                .max_height(320.0)
                                .show(ui, |ui| {
                                    for zone in chrono_tz::TZ_VARIANTS {
                                        if crate::ui::widgets::select_option(
                                            ui,
                                            zone.name(),
                                            device.time_zone.label() == zone.name(),
                                            palette,
                                        ) {
                                            device.manual_time_zone = Some(zone);
                                            device.time_zone = DisplayTimeZone::Named(zone);
                                        }
                                    }
                                });
                        },
                    );
                });
            }
            "new_tab_search" => toggle(ui, row, &mut device.new_tab_search, palette),
            "auto_hide_tabs" => toggle(ui, row, &mut device.auto_hide_tabs, palette),
            "default_page" => pick(
                ui,
                row,
                &mut device.tab_page,
                &[
                    (StartPage::WorkspaceHome, "Workspace home"),
                    (StartPage::LastVisited, "Current page"),
                ],
                palette,
            ),
            "on_startup" => pick(
                ui,
                row,
                &mut device.start_page,
                &[
                    (StartPage::WorkspaceHome, "Workspace home"),
                    (StartPage::LastVisited, "Last visited page"),
                ],
                palette,
            ),
            "remember_last_page" => {
                toggle(ui, row, &mut device.remember_last_page, palette);
                if !device.remember_last_page {
                    device.last_page = None;
                }
            }
            "mobile" | "text_direction" => {
                let browser = url::Url::parse(&server.url)
                    .ok()
                    .filter(|url| matches!(url.scheme(), "https" | "http"))
                    .and_then(|url| url.join("/app").ok());
                if server.connected
                    && let Some(browser) = browser
                {
                    ui.hyperlink_to(
                        crate::i18n::ui_text("Open browser settings"),
                        browser.as_str(),
                    );
                }
            }
            _ => {}
        });
    }
    if device != settings.device {
        commands.push(Command::SetDevicePreferences(device));
    }
}

fn pick<T: Copy + PartialEq>(
    ui: &mut egui::Ui,
    row: &SettingsRow,
    value: &mut T,
    options: &[(T, &str)],
    palette: &Palette,
) {
    if let Some(selected) = choice(ui, row, *value, options, palette) {
        *value = selected;
    }
}

fn toggle(ui: &mut egui::Ui, row: &SettingsRow, value: &mut bool, palette: &Palette) {
    if setting_switch(ui, row, *value, palette) {
        *value = !*value;
    }
}
