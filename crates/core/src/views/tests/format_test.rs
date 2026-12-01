//! Ports of `commonTest/.../platform/time/LocalDateFormatterTest.kt` and
//! `jvmTest/.../platform/time/JavaLocalDateFormatterTest.kt` (`Locale.US`),
//! plus the formatting the Android card views do.

use habits_domain::{DayOfWeek, Frequency, LocalDate};

use crate::views::format::{
    frequency_label, interval_label, long_date, long_month_name, long_weekday_name,
    long_weekday_names, percent, short_month_name, short_weekday_name, short_weekday_names,
    signed_percent, time_of_day,
};

fn ymd(y: i32, m: i32, d: i32) -> LocalDate {
    LocalDate::from_ymd(y, m, d)
}

// ── LocalDateFormatterTest ──

#[test]
fn test_short_weekday_name() {
    assert_eq!(short_weekday_name(DayOfWeek::Saturday), "Sat");
    assert_eq!(short_weekday_name(DayOfWeek::Sunday), "Sun");
    assert_eq!(short_weekday_name(DayOfWeek::Monday), "Mon");
    assert_eq!(short_weekday_name(DayOfWeek::Tuesday), "Tue");
    assert_eq!(short_weekday_name(DayOfWeek::Wednesday), "Wed");
    assert_eq!(short_weekday_name(DayOfWeek::Thursday), "Thu");
    assert_eq!(short_weekday_name(DayOfWeek::Friday), "Fri");
}

#[test]
fn test_long_weekday_name() {
    assert_eq!(long_weekday_name(DayOfWeek::Saturday), "Saturday");
    assert_eq!(long_weekday_name(DayOfWeek::Sunday), "Sunday");
    assert_eq!(long_weekday_name(DayOfWeek::Monday), "Monday");
    assert_eq!(long_weekday_name(DayOfWeek::Tuesday), "Tuesday");
    assert_eq!(long_weekday_name(DayOfWeek::Wednesday), "Wednesday");
    assert_eq!(long_weekday_name(DayOfWeek::Thursday), "Thursday");
    assert_eq!(long_weekday_name(DayOfWeek::Friday), "Friday");
}

#[test]
fn test_short_weekday_name_from_date() {
    // 2015-01-25 is a Sunday, 2015-01-26 a Monday.
    assert_eq!(short_weekday_name(ymd(2015, 1, 25).day_of_week()), "Sun");
    assert_eq!(short_weekday_name(ymd(2015, 1, 26).day_of_week()), "Mon");
}

#[test]
fn test_short_month_name() {
    assert_eq!(short_month_name(ymd(2015, 1, 1)), "Jan");
    assert_eq!(short_month_name(ymd(2015, 2, 1)), "Feb");
    assert_eq!(short_month_name(ymd(2015, 12, 1)), "Dec");
}

#[test]
fn test_long_month_name() {
    assert_eq!(long_month_name(ymd(2015, 1, 1)), "January");
    assert_eq!(long_month_name(ymd(2015, 2, 1)), "February");
    assert_eq!(long_month_name(ymd(2015, 12, 1)), "December");
}

// ── JavaLocalDateFormatterTest ──

#[test]
fn test_long_format() {
    assert_eq!(long_date(ymd(2020, 12, 1)), "Dec 1, 2020");
    assert_eq!(long_date(ymd(2015, 1, 15)), "Jan 15, 2015");
    assert_eq!(long_date(ymd(2000, 2, 28)), "Feb 28, 2000");
}

#[test]
fn test_short_weekday_names() {
    let names = short_weekday_names(DayOfWeek::Sunday);
    assert_eq!(names, ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"]);
}

#[test]
fn test_short_weekday_names_starting_monday() {
    let names = short_weekday_names(DayOfWeek::Monday);
    assert_eq!(names[0], "Mon");
    assert_eq!(names[6], "Sun");
}

#[test]
fn test_long_weekday_names() {
    let names = long_weekday_names(DayOfWeek::Sunday);
    assert_eq!(
        names,
        [
            "Sunday",
            "Monday",
            "Tuesday",
            "Wednesday",
            "Thursday",
            "Friday",
            "Saturday"
        ]
    );
}

#[test]
fn test_long_weekday_names_starting_saturday() {
    let names = long_weekday_names(DayOfWeek::Saturday);
    assert_eq!(names[0], "Saturday");
    assert_eq!(names[6], "Friday");
}

// ── Card view formatting ──

/// `formatFrequency` (EditHabitActivity.kt:62-70).
#[test]
fn frequency_labels() {
    let f = |n, d| frequency_label(Frequency::new(n, d));
    assert_eq!(f(1, 1), "Every day");
    assert_eq!(f(7, 7), "Every day");
    assert_eq!(f(1, 7), "Every week");
    assert_eq!(f(1, 30), "Every month");
    assert_eq!(f(1, 31), "Every month");
    assert_eq!(f(4, 30), "4 times per month");
    assert_eq!(f(1, 3), "Every 3 days");
    assert_eq!(f(3, 7), "3 times per week");
    assert_eq!(f(2, 3), "2 times in 3 days");
}

/// `formatTime` (`DateFormat.getTimeFormat`, en-US: "h:mm a" / "HH:mm").
#[test]
fn times_of_day() {
    assert_eq!(time_of_day(8, 30, false), "8:30 AM");
    assert_eq!(time_of_day(0, 5, false), "12:05 AM");
    assert_eq!(time_of_day(12, 0, false), "12:00 PM");
    assert_eq!(time_of_day(18, 45, false), "6:45 PM");
    assert_eq!(time_of_day(8, 30, true), "08:30");
    assert_eq!(time_of_day(0, 5, true), "00:05");
}

/// `OverviewCardView` (`"%.0f%%"` of a `Float`, `formatPercentageDiff`):
/// Java rounds half up on the shortest digits.
#[test]
fn percentages() {
    assert_eq!(percent(0.0), "0%");
    assert_eq!(percent(0.47), "47%");
    assert_eq!(percent(0.125), "13%"); // 12.5 rounds up
    assert_eq!(percent(1.0), "100%");
    assert_eq!(signed_percent(0.12), "+12%");
    assert_eq!(signed_percent(0.0), "+0%");
    assert_eq!(signed_percent(-0.034), "\u{2212}3%");
    assert_eq!(signed_percent(-0.001), "\u{2212}0%");
}

/// `TargetCardView.intervalToLabel`.
#[test]
fn interval_labels() {
    assert_eq!(interval_label(1), "Today");
    assert_eq!(interval_label(7), "Week");
    assert_eq!(interval_label(30), "Month");
    assert_eq!(interval_label(91), "Quarter");
    assert_eq!(interval_label(365), "Year");
}
