//! Text formatting as upstream's English UI shows it (`res/values/strings.xml`,
//! `EditHabitActivity.formatFrequency`, `OverviewCardView`, Java's en-US date
//! formats).

use habits_domain::jvm;
use habits_domain::{DayOfWeek, Frequency, LocalDate, Reminder};

const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];
const WEEKDAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];

/// Upstream `formatFrequency`.
pub fn frequency(f: Frequency) -> String {
    let (num, den) = (f.numerator, f.denominator);
    match () {
        _ if num == 1 && (den == 30 || den == 31) => "Every month".to_owned(),
        _ if den == 30 || den == 31 => format!("{num} times per month"),
        _ if num == 1 && den == 1 => "Every day".to_owned(),
        _ if num == 1 && den == 7 => "Every week".to_owned(),
        _ if num == 1 && den > 1 => format!("Every {den} days"),
        _ if den == 7 => format!("{num} times per week"),
        _ => format!("{num} times in {den} days"),
    }
}

/// Upstream `formatTime` in an en-US 12-hour locale, or "Off".
pub fn reminder(r: Option<Reminder>) -> String {
    match r {
        None => "Off".to_owned(),
        Some(r) => {
            let suffix = if r.hour < 12 { "AM" } else { "PM" };
            let hour = match r.hour % 12 {
                0 => 12,
                h => h,
            };
            format!("{hour}:{:02} {suffix}", r.minute)
        }
    }
}

/// `String.format("%.0f%%", score * 100)` on upstream's `Float` score.
pub fn percent(score: f32) -> String {
    format!("{}%", jvm::format_fixed(f64::from(score * 100.0), 0))
}

/// Upstream `OverviewCardView.formatPercentageDiff`.
pub fn percent_diff(diff: f32) -> String {
    let sign = if diff >= 0.0 { "+" } else { "\u{2212}" };
    format!(
        "{sign}{}%",
        jvm::format_fixed(f64::from(diff.abs() * 100.0), 0)
    )
}

pub fn short_month(d: LocalDate) -> &'static str {
    MONTHS[(d.month() - 1) as usize]
}

pub fn short_weekday(d: DayOfWeek) -> &'static str {
    WEEKDAYS[d.days_since_sunday() as usize]
}

/// Java's en-US `DateFormat.MEDIUM`: "Jan 9, 2020".
pub fn long_date(d: LocalDate) -> String {
    let (y, _, day) = d.ymd();
    format!("{} {day}, {y}", short_month(d))
}

/// "Mon, Nov 30, 2026" (tooltips).
pub fn full_date(d: LocalDate) -> String {
    format!("{}, {}", short_weekday(d.day_of_week()), long_date(d))
}

/// Percent-encodes a URL path segment (everything but RFC 3986 unreserved).
pub fn path_segment(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// Escapes text for SVG/HTML content and attribute values.
pub fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use habits_domain::WeekdayList;

    #[test]
    fn frequencies() {
        let f = |n, d| frequency(Frequency::new(n, d));
        assert_eq!(f(1, 1), "Every day");
        assert_eq!(f(1, 7), "Every week");
        assert_eq!(f(3, 7), "3 times per week");
        assert_eq!(f(1, 30), "Every month");
        assert_eq!(f(5, 30), "5 times per month");
        assert_eq!(f(1, 3), "Every 3 days");
        assert_eq!(f(2, 3), "2 times in 3 days");
    }

    #[test]
    fn reminders() {
        let r = |hour, minute| {
            reminder(Some(Reminder {
                hour,
                minute,
                days: WeekdayList::EVERY_DAY,
            }))
        };
        assert_eq!(r(7, 30), "7:30 AM");
        assert_eq!(r(0, 5), "12:05 AM");
        assert_eq!(r(12, 0), "12:00 PM");
        assert_eq!(r(21, 45), "9:45 PM");
        assert_eq!(reminder(None), "Off");
    }

    #[test]
    fn percentages() {
        assert_eq!(percent(0.734), "73%");
        assert_eq!(percent(0.0), "0%");
        assert_eq!(percent(1.0), "100%");
        assert_eq!(percent_diff(0.1), "+10%");
        assert_eq!(percent_diff(-0.25), "\u{2212}25%");
        assert_eq!(percent_diff(0.0), "+0%");
    }

    #[test]
    fn dates() {
        let d = LocalDate::from_ymd(2020, 1, 9);
        assert_eq!(long_date(d), "Jan 9, 2020");
        assert_eq!(full_date(d), "Thu, Jan 9, 2020");
    }

    #[test]
    fn escaping() {
        assert_eq!(path_segment("a b/é"), "a%20b%2F%C3%A9");
        assert_eq!(
            escape("<a href=\"x\">&'"),
            "&lt;a href=&quot;x&quot;&gt;&amp;&#39;"
        );
    }
}
