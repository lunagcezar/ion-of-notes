//! Date grid and month navigation for the desktop database calendar.

use crate::model::ViewGroup;
use jiff::{
    Timestamp, ToSpan,
    civil::{Date, Weekday},
};

use super::constants::{FONT_CAPTION, SPACE_4, SPACE_8, SPACE_48};
use super::palette::Palette;
use super::widgets::{ButtonStyle, action_button};
use egui_material_icons::icons::{ICON_CHEVRON_LEFT, ICON_CHEVRON_RIGHT};

/// Visible days in a six-week calendar grid, including adjacent months.
pub fn calendar_days(date: Date, monday_first: bool) -> [Date; 42] {
    let first = date.first_of_month();
    let offset = if monday_first {
        first.weekday().since(Weekday::Monday)
    } else {
        first.weekday().since(Weekday::Sunday)
    };
    std::array::from_fn(|index| {
        let delta = index as i64 - i64::from(offset);
        first
            .checked_add(delta.days())
            .unwrap_or(if delta < 0 { Date::MIN } else { Date::MAX })
    })
}

pub(super) fn render_groups(
    ui: &mut egui::Ui,
    page_id: &str,
    groups: &[ViewGroup],
    today: Date,
    monday_first: bool,
    palette: &Palette,
) {
    let id = ui.scope_id().with(("calendar_month", page_id));
    let mut month = ui
        .data(|data| data.get_temp(id))
        .unwrap_or_else(|| today.first_of_month());
    ui.horizontal(|ui| {
        if action_button(ui, "", ButtonStyle::Small, Some(ICON_CHEVRON_LEFT), palette)
            .on_hover_text("Previous month")
            .clicked()
        {
            month = month.checked_sub(1.month()).unwrap_or(month);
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
            month = month.checked_add(1.month()).unwrap_or(month);
        }
        ui.strong(month.strftime("%B %Y").to_string());
        if action_button(ui, "Today", ButtonStyle::Small, None, palette).clicked() {
            month = today.first_of_month();
        }
    });
    ui.data_mut(|data| data.insert_temp(id, month));
    let dates = calendar_days(month, monday_first);
    let mut rows = std::collections::BTreeMap::<_, Vec<String>>::new();
    for group in groups {
        let due = group.name.trim();
        let day = due
            .parse::<Date>()
            .ok()
            .or_else(|| {
                due.parse::<Timestamp>().ok()?;
                due.get(..10)?.parse::<Date>().ok()
            })
            .or_else(|| Date::strptime("%b %d %Y", format!("{due} {}", today.year())).ok());
        if let Some(day) = day {
            rows.entry(day).or_default().extend(
                group
                    .pages
                    .iter()
                    .map(|page| page.title.clone()),
            );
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
                                ui.add(egui::Label::new(name).truncate())
                                    .on_hover_text(name);
                            }
                        }
                    });
            }
        });
        ui.add_space(SPACE_8);
    }
}
