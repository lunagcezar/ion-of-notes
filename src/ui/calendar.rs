//! Date grid and month navigation for the desktop database calendar.

use crate::model::Page;
use chrono::{DateTime, Datelike, Days, Months, NaiveDate};

use super::constants::{FONT_CAPTION, SPACE_4, SPACE_8, SPACE_48};
use super::palette::Palette;
use super::widgets::{ButtonStyle, action_button};
use egui_material_icons::icons::{ICON_CHEVRON_LEFT, ICON_CHEVRON_RIGHT};

/// Visible days in a six-week calendar grid, including adjacent months.
pub fn calendar_days(date: NaiveDate, monday_first: bool) -> [NaiveDate; 42] {
    let first = date.with_day(1).unwrap_or(date);
    let offset = if monday_first {
        first.weekday().num_days_from_monday()
    } else {
        first.weekday().num_days_from_sunday()
    };
    std::array::from_fn(|index| {
        let delta = index as i64 - i64::from(offset);
        if delta < 0 {
            first
                .checked_sub_days(Days::new(delta.unsigned_abs()))
                .unwrap_or(NaiveDate::MIN)
        } else {
            first
                .checked_add_days(Days::new(delta as u64))
                .unwrap_or(NaiveDate::MAX)
        }
    })
}

pub(super) fn render(
    ui: &mut egui::Ui,
    page: &Page,
    today: NaiveDate,
    monday_first: bool,
    palette: &Palette,
) {
    let id = ui.scope_id().with(("calendar_month", &page.id));
    let mut month = ui
        .data(|data| data.get_temp(id))
        .unwrap_or_else(|| today.with_day(1).unwrap_or(today));
    ui.horizontal(|ui| {
        if action_button(ui, "", ButtonStyle::Small, Some(ICON_CHEVRON_LEFT), palette)
            .on_hover_text("Previous month")
            .clicked()
        {
            month = month.checked_sub_months(Months::new(1)).unwrap_or(month);
        }
        if action_button(
            ui,
            "",
            ButtonStyle::Small,
            Some(ICON_CHEVRON_RIGHT),
            palette,
        )
        .on_hover_text("Next month")
        .clicked()
        {
            month = month.checked_add_months(Months::new(1)).unwrap_or(month);
        }
        ui.strong(month.format("%B %Y").to_string());
        if action_button(ui, "Today", ButtonStyle::Small, None, palette).clicked() {
            month = today.with_day(1).unwrap_or(today);
        }
    });
    ui.data_mut(|data| data.insert_temp(id, month));
    let dates = calendar_days(month, monday_first);
    let mut rows = std::collections::BTreeMap::<_, Vec<_>>::new();
    for row in &page.rows {
        let due = row.due.trim();
        let day = NaiveDate::parse_from_str(due, "%Y-%m-%d")
            .ok()
            .or_else(|| {
                DateTime::parse_from_rfc3339(due)
                    .ok()
                    .map(|instant| instant.date_naive())
            })
            .or_else(|| {
                NaiveDate::parse_from_str(&format!("{due} {}", today.year()), "%b %d %Y").ok()
            });
        if let Some(day) = day {
            rows.entry(day).or_default().push(row.name.as_str());
        }
    }
    let mut weekdays = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
    if monday_first {
        weekdays.rotate_left(1);
    }
    ui.columns(7, |columns| {
        for (column, label) in columns.iter_mut().zip(weekdays) {
            column.label(egui::RichText::new(label).size(FONT_CAPTION).strong());
        }
    });
    let (weeks, _) = dates.as_chunks::<7>();
    for week in weeks {
        ui.columns(7, |columns| {
            for (column, day) in columns.iter_mut().zip(week) {
                egui::Frame::NONE
                    .fill(if *day == today {
                        palette.hover
                    } else {
                        palette.callout
                    })
                    .inner_margin(egui::Margin::same(SPACE_4 as i8))
                    .show(column, |ui| {
                        ui.set_min_size(egui::vec2(ui.available_width(), SPACE_48));
                        let color = if day.month() == month.month() {
                            palette.text
                        } else {
                            palette.muted
                        };
                        ui.label(
                            egui::RichText::new(day.day().to_string())
                                .size(FONT_CAPTION)
                                .color(color),
                        );
                        if let Some(names) = rows.get(day) {
                            for name in names {
                                ui.add(egui::Label::new(*name).truncate())
                                    .on_hover_text(*name);
                            }
                        }
                    });
            }
        });
        ui.add_space(SPACE_8);
    }
}
