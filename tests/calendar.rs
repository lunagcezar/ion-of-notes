#![cfg(feature = "desktop")]

use chrono::NaiveDate;
use ion_of_notes::ui::calendar_days;

#[test]
fn month_cells_follow_the_first_weekday_and_cover_month_boundaries() {
    let date = |value| NaiveDate::parse_from_str(value, "%Y-%m-%d").unwrap();
    let month = date("2026-02-01");
    let sunday = calendar_days(month, false);
    let monday = calendar_days(month, true);
    assert_eq!(sunday[0], month);
    assert_eq!(monday[0], date("2026-01-26"));
    assert_eq!(monday[6], month);
    assert!(calendar_days(date("2028-02-01"), true).contains(&date("2028-02-29")));
    assert_eq!(
        calendar_days(date("2026-01-01"), false)[0],
        date("2025-12-28")
    );
}
