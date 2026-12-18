//! Pure number and timestamp formatting for the settings choices (spec-061).
//!
//! These helpers live in the presentation layer because they only turn stored
//! values into display strings; the domain keeps the raw workspace data.

use jiff::{Timestamp, civil::DateTime, tz::TimeZone};

use crate::model::{NumberFormat, TimeFormat};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum DateStyle {
    #[default]
    Readable,
    Iso,
    Full,
    Short,
    MonthDayYear,
    DayMonthYear,
    YearMonthDay,
    Relative,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum DisplayTimeZone {
    #[default]
    Device,
    Utc,
    Named(String),
}

impl DisplayTimeZone {
    pub(super) fn convert(&self, timestamp: Timestamp) -> DateTime {
        let zone = match self {
            Self::Device => TimeZone::system(),
            Self::Utc => TimeZone::UTC,
            Self::Named(name) => TimeZone::get(name).unwrap_or(TimeZone::UTC),
        };
        timestamp.to_zoned_datetime(zone).datetime()
    }

    pub(super) fn label(&self) -> &str {
        match self {
            Self::Device => "Device time zone",
            Self::Utc => "UTC",
            Self::Named(zone) => zone,
        }
    }
}
/// The separators used by a number format. `Automatic` follows the active
/// locale in one place instead of scattering locale checks through the UI.
fn separators(format: NumberFormat) -> (char, char) {
    match format {
        NumberFormat::Automatic => {
            let locale = crate::i18n::current_locale();
            if locale.to_lowercase().starts_with("pt") {
                ('.', ',')
            } else {
                (',', '.')
            }
        }
        NumberFormat::DotThousands => ('.', ','),
        NumberFormat::CommaThousands => (',', '.'),
    }
}

/// Format a number with grouped thousands and the chosen decimal separator.
/// Trailing fractional zeros are removed, so whole values stay whole.
pub fn format_number(value: f64, format: NumberFormat) -> String {
    if !value.is_finite() {
        return value.to_string();
    }
    let (thousands, decimal) = separators(format);
    let negative = value.is_sign_negative() && value != 0.0;
    let mut raw = format!("{:.2}", value.abs());
    if let Some(dot) = raw.find('.') {
        while raw.ends_with('0') {
            raw.pop();
        }
        if raw.len() == dot + 1 {
            raw.pop();
        }
    }
    let (integer, fraction) = match raw.split_once('.') {
        Some((integer, fraction)) => (integer, Some(fraction)),
        None => (raw.as_str(), None),
    };
    let mut grouped = String::new();
    for (index, ch) in integer.chars().rev().enumerate() {
        if index > 0 && index % 3 == 0 {
            grouped.push(thousands);
        }
        grouped.push(ch);
    }
    let grouped: String = grouped.chars().rev().collect();
    let mut result = match fraction {
        Some(fraction) => format!("{grouped}{decimal}{fraction}"),
        None => grouped,
    };
    if negative {
        result.insert(0, '-');
    }
    result
}

/// Format a stored timestamp with the chosen clock. Both the legacy
/// `Nov 09, 2026 03:00` shape and ISO-8601 are accepted; anything else is
/// returned unchanged.
pub fn format_timestamp(value: &str, format: TimeFormat) -> String {
    format_timestamp_with(
        value,
        format,
        DateStyle::default(),
        DisplayTimeZone::default(),
    )
}

/// Apply the date, clock and time zone preferences to an existing timestamp.
pub fn format_timestamp_with(
    value: &str,
    format: TimeFormat,
    date: DateStyle,
    zone: DisplayTimeZone,
) -> String {
    format_timestamp_at(value, format, date, zone, Timestamp::now())
}

/// Format a timestamp relative to an explicit clock instant.
pub fn format_timestamp_at(
    value: &str,
    format: TimeFormat,
    date: DateStyle,
    zone: DisplayTimeZone,
    now: Timestamp,
) -> String {
    let trimmed = value.trim();
    // ISO-8601 from the v2 API carries an offset and sub-second precision.
    // Convert it to the machine's local timezone before formatting.
    let parsed = trimmed
        .parse::<Timestamp>()
        .map(|instant| zone.convert(instant))
        .or_else(|_| DateTime::strptime("%b %d, %Y %H:%M", trimmed))
        .or_else(|_| DateTime::strptime("%Y-%m-%dT%H:%M:%S", trimmed))
        .or_else(|_| DateTime::strptime("%Y-%m-%d %H:%M:%S", trimmed));
    let Ok(timestamp) = parsed else {
        return value.to_string();
    };
    let date_pattern = match date {
        DateStyle::Readable => "%b %d, %Y",
        DateStyle::Iso => "%Y-%m-%d",
        DateStyle::Full => "%B %-d, %Y",
        DateStyle::Short => "%b %-d",
        DateStyle::MonthDayYear => "%m/%d/%Y",
        DateStyle::DayMonthYear => "%d/%m/%Y",
        DateStyle::YearMonthDay => "%Y/%m/%d",
        DateStyle::Relative => {
            let today = zone.convert(now).date();
            let day = timestamp.date();
            if Some(day) == today.yesterday().ok() {
                "Yesterday"
            } else if day == today {
                "Today"
            } else if Some(day) == today.tomorrow().ok() {
                "Tomorrow"
            } else {
                "%b %d, %Y"
            }
        }
    };
    let clock = match format {
        TimeFormat::Hour24 => "%H:%M",
        TimeFormat::Hour12 => "%-I:%M %p",
    };
    format!(
        "{} {}",
        timestamp.strftime(date_pattern),
        timestamp.strftime(clock)
    )
}
