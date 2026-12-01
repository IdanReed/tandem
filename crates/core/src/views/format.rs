//! English (en-US) formatting of dates, times, frequencies and numbers, as
//! upstream produces them with `Locale.US`: `JavaLocalDateFormatter`
//! (`jvmMain/.../platform/time/JavaDates.kt`), `formatFrequency`
//! (`EditHabitActivity.kt`), `formatTime` (`utils/DateExtensions.kt`) and the
//! card views' `String.format` calls.
//!
//! The app is English-only for now (PLAN.md §0); every user-visible string a
//! builder emits comes from here or from the `strings` table below, which
//! keeps upstream's resource names so the GPL translations can be ported.

use habits_domain::jvm;
use habits_domain::{DayOfWeek, Frequency, LocalDate};

pub use habits_domain::cards::to_short_string;

/// The upstream string resources (`res/values/strings.xml`) the views use,
/// under their upstream names.
pub mod strings {
    pub const OVERVIEW: &str = "Overview";
    pub const TARGET: &str = "Target";
    pub const SCORE: &str = "Score";
    /// The bar card's title.
    pub const HISTORY: &str = "History";
    /// The history card's title.
    pub const CALENDAR: &str = "Calendar";
    pub const BEST_STREAKS: &str = "Best streaks";
    pub const FREQUENCY: &str = "Frequency";
    pub const EDIT: &str = "Edit";
    pub const EXPORT: &str = "Export";
    pub const ARCHIVE: &str = "Archive";
    pub const UNARCHIVE: &str = "Unarchive";
    pub const DELETE: &str = "Delete";
    pub const DAY: &str = "Day";
    pub const WEEK: &str = "Week";
    pub const MONTH: &str = "Month";
    pub const QUARTER: &str = "Quarter";
    pub const YEAR: &str = "Year";
    pub const TOTAL: &str = "Total";
    pub const TODAY: &str = "Today";
    pub const REMINDER_OFF: &str = "Off";
    pub const EVERY_DAY: &str = "Every day";
    pub const EVERY_WEEK: &str = "Every week";
    pub const EVERY_MONTH: &str = "Every month";
    pub const YES: &str = "Yes";
    pub const NO: &str = "No";
    pub const ENTER: &str = "Enter";
    /// `R.string.snooze`.
    pub const SNOOZE: &str = "Later";
    pub const SELECT_SNOOZE_DELAY: &str = "Select snooze delay";
    pub const DEFAULT_REMINDER_QUESTION: &str = "Have you completed this habit today?";
    pub const INTERVAL_15_MINUTES: &str = "15 minutes";
    pub const INTERVAL_30_MINUTES: &str = "30 minutes";
    pub const INTERVAL_1_HOUR: &str = "1 hour";
    pub const INTERVAL_2_HOUR: &str = "2 hours";
    pub const INTERVAL_4_HOUR: &str = "4 hours";
    pub const INTERVAL_8_HOUR: &str = "8 hours";
    pub const INTERVAL_24_HOUR: &str = "24 hours";
    pub const INTERVAL_CUSTOM: &str = "Custom...";
    pub const HABIT_NOT_FOUND: &str = "Habit deleted / not found";
    pub const NO_HABITS: &str = "No habits found";
    pub const NO_NUMERICAL_HABITS: &str = "No measurable habits found";
    pub const NO_BOOLEAN_HABITS: &str = "No yes-or-no habits found";
    pub const CHECKMARK_STACK_WIDGET: &str = "Checkmark Stack Widget";
    pub const FREQUENCY_STACK_WIDGET: &str = "Frequency Stack Widget";
    pub const SCORE_STACK_WIDGET: &str = "Score Stack Widget";
    pub const HISTORY_STACK_WIDGET: &str = "History Stack Widget";
    pub const STREAKS_STACK_WIDGET: &str = "Streaks Stack Widget";
}

const SHORT_MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];
const LONG_MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];
/// Indexed by `days_since_sunday`.
const SHORT_WEEKDAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
const LONG_WEEKDAYS: [&str; 7] = [
    "Sunday",
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
];
const NARROW_WEEKDAYS: [&str; 7] = ["S", "M", "T", "W", "T", "F", "S"];

/// `JavaLocalDateFormatter.shortMonthName`: "Jan" … "Dec" (the long name
/// when it has at most 3 letters, which in English is only "May").
pub fn short_month_name(date: LocalDate) -> &'static str {
    SHORT_MONTHS[(date.month() - 1) as usize]
}

/// The twelve short month names, January first.
pub fn short_month_names() -> Vec<String> {
    SHORT_MONTHS.iter().map(|m| (*m).to_owned()).collect()
}

/// `JavaLocalDateFormatter.longMonthName`: "January" … "December".
pub fn long_month_name(date: LocalDate) -> &'static str {
    LONG_MONTHS[(date.month() - 1) as usize]
}

/// `shortWeekdayName`: "Sun" … "Sat".
pub fn short_weekday_name(weekday: DayOfWeek) -> &'static str {
    SHORT_WEEKDAYS[weekday.days_since_sunday() as usize]
}

/// `longWeekdayName`: "Sunday" … "Saturday".
pub fn long_weekday_name(weekday: DayOfWeek) -> &'static str {
    LONG_WEEKDAYS[weekday.days_since_sunday() as usize]
}

/// `narrowWeekdayName(date)` (`NARROW_FORMAT`): "S", "M", "T", …
pub fn narrow_weekday_name(weekday: DayOfWeek) -> &'static str {
    NARROW_WEEKDAYS[weekday.days_since_sunday() as usize]
}

/// `JavaLocalDateFormatter.shortWeekdayNames(firstWeekday)`.
pub fn short_weekday_names(first_weekday: DayOfWeek) -> Vec<String> {
    habits_domain::time::weekday_sequence(first_weekday)
        .iter()
        .map(|&d| short_weekday_name(d).to_owned())
        .collect()
}

/// `JavaLocalDateFormatter.longWeekdayNames(firstWeekday)`.
pub fn long_weekday_names(first_weekday: DayOfWeek) -> Vec<String> {
    habits_domain::time::weekday_sequence(first_weekday)
        .iter()
        .map(|&d| long_weekday_name(d).to_owned())
        .collect()
}

/// `JavaLocalDateFormatter.longFormat` (`DateFormat.MEDIUM`, en-US):
/// "Jan 15, 2015".
pub fn long_date(date: LocalDate) -> String {
    let (y, _, d) = date.ymd();
    format!("{} {d}, {y}", short_month_name(date))
}

/// `YYYY-MM-DD`, for machine-readable fields.
pub fn iso_date(date: LocalDate) -> String {
    date.to_csv_string()
}

/// `formatTime` (`DateFormat.getTimeFormat`): "8:30 AM" or, in 24-hour
/// mode, "08:30". Upstream's ICU puts a narrow no-break space before
/// AM/PM on recent Android; this uses a plain space.
pub fn time_of_day(hour: i32, minute: i32, use_24_hour_time: bool) -> String {
    if use_24_hour_time {
        format!("{hour:02}:{minute:02}")
    } else {
        let h12 = match hour % 12 {
            0 => 12,
            h => h,
        };
        let suffix = if hour < 12 { "AM" } else { "PM" };
        format!("{h12}:{minute:02} {suffix}")
    }
}

/// `formatFrequency(freqNum, freqDen)` (`EditHabitActivity.kt:62`).
pub fn frequency_label(frequency: Frequency) -> String {
    let (num, den) = (frequency.numerator, frequency.denominator);
    let monthly = den == 30 || den == 31;
    if num == 1 && monthly {
        strings::EVERY_MONTH.to_owned()
    } else if monthly {
        format!("{num} times per month")
    } else if num == 1 && den == 1 {
        strings::EVERY_DAY.to_owned()
    } else if num == 1 && den == 7 {
        strings::EVERY_WEEK.to_owned()
    } else if num == 1 && den > 1 {
        format!("Every {den} days")
    } else if den == 7 {
        format!("{num} times per week")
    } else {
        format!("{num} times in {den} days")
    }
}

/// `String.format("%.0f%%", fraction * 100)` with a `Float` fraction, as the
/// overview card and the ring label do.
pub fn percent(fraction: f32) -> String {
    format!("{}%", jvm::format_fixed(f64::from(fraction * 100.0), 0))
}

/// `OverviewCardView.formatPercentageDiff`: `"+12%"` or `"−3%"` (with
/// U+2212 MINUS SIGN).
pub fn signed_percent(diff: f32) -> String {
    let sign = if diff >= 0.0 { "+" } else { "\u{2212}" };
    format!(
        "{sign}{}%",
        jvm::format_fixed(f64::from(diff.abs() * 100.0), 0)
    )
}

/// `TargetCardView.intervalToLabel`.
pub fn interval_label(interval: i32) -> &'static str {
    match interval {
        1 => strings::TODAY,
        7 => strings::WEEK,
        30 => strings::MONTH,
        91 => strings::QUARTER,
        _ => strings::YEAR,
    }
}
