//! Formatting and parsing helpers with upstream's (JVM, en-US) semantics, so
//! labels and parsed input match the Android app exactly.

use habits_domain::{DayOfWeek, LocalDate, WeekdayList};

use crate::strings;

/// English weekday names, indexed by `DayOfWeek::days_since_sunday`.
const LONG_WEEKDAYS: [&str; 7] = [
    "Sunday",
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
];
const SHORT_WEEKDAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];

/// `JavaLocalDateFormatter.longWeekdayNames(first)` (en-US).
pub fn long_weekday_names(first: DayOfWeek) -> Vec<String> {
    habits_domain::time::weekday_sequence(first)
        .iter()
        .map(|d| LONG_WEEKDAYS[d.days_since_sunday() as usize].to_owned())
        .collect()
}

/// `JavaLocalDateFormatter.shortWeekdayNames(first)` (en-US).
pub fn short_weekday_names(first: DayOfWeek) -> Vec<String> {
    habits_domain::time::weekday_sequence(first)
        .iter()
        .map(|d| SHORT_WEEKDAYS[d.days_since_sunday() as usize].to_owned())
        .collect()
}

/// The list header's weekday label: `shortWeekdayName(date).uppercase()`.
pub fn header_weekday(date: LocalDate) -> String {
    SHORT_WEEKDAYS[date.day_of_week().days_since_sunday() as usize].to_uppercase()
}

/// `EditHabitActivity.formatFrequency`.
pub fn format_frequency(num: i32, den: i32) -> String {
    if num == 1 && (den == 30 || den == 31) {
        strings::EVERY_MONTH.to_owned()
    } else if den == 30 || den == 31 {
        strings::format_d(strings::X_TIMES_PER_MONTH, &[num])
    } else if num == 1 && den == 1 {
        strings::EVERY_DAY.to_owned()
    } else if num == 1 && den == 7 {
        strings::EVERY_WEEK.to_owned()
    } else if num == 1 && den > 1 {
        strings::format_d(strings::EVERY_X_DAYS, &[den])
    } else if den == 7 {
        strings::format_d(strings::X_TIMES_PER_WEEK, &[num])
    } else {
        strings::format_d(strings::X_TIMES_PER_Y_DAYS, &[num, den])
    }
}

/// `EditHabitActivity.populateFrequency`'s label for measurable habits.
pub fn numerical_frequency_label(num: i32, den: i32) -> String {
    match den {
        1 => strings::EVERY_DAY.to_owned(),
        7 => strings::EVERY_WEEK.to_owned(),
        30 => strings::EVERY_MONTH.to_owned(),
        _ => format!("{num}/{den}"),
    }
}

/// `WeekdayList.toFormattedString` (en-US).
pub fn weekday_list_label(days: WeekdayList) -> String {
    let short = short_weekday_names(DayOfWeek::Saturday);
    let long = long_weekday_names(DayOfWeek::Saturday);
    let array = days.to_array();
    let mut buffer = String::new();
    let mut count = 0;
    let mut first = 0;
    for (i, &on) in array.iter().enumerate() {
        if on {
            if count == 0 {
                first = i;
            } else {
                buffer.push_str(", ");
            }
            buffer.push_str(&short[i]);
            count += 1;
        }
    }
    if count == 1 {
        return long[first].clone();
    }
    if count == 2 && array[0] && array[1] {
        return strings::WEEKENDS.to_owned();
    }
    if count == 5 && !array[0] && !array[1] {
        return strings::ANY_WEEKDAY.to_owned();
    }
    if count == 7 {
        strings::ANY_DAY.to_owned()
    } else {
        buffer
    }
}

/// `formatTime(context, hours, minutes)`: the device's short time format
/// (en-US `h:mm a`, or `HH:mm` with the 24-hour setting).
pub fn format_time(hour: i32, minute: i32, is_24h: bool) -> String {
    if is_24h {
        format!("{hour:02}:{minute:02}")
    } else {
        let h12 = match hour % 12 {
            0 => 12,
            h => h,
        };
        let ampm = if hour < 12 { "AM" } else { "PM" };
        format!("{h12}:{minute:02} {ampm}")
    }
}

/// `java.text.DecimalFormat("#.##")` (or `#.###`, …) with its default
/// HALF_EVEN rounding on the exact binary value: at most `max_fraction`
/// decimals, trailing zeros and a trailing point removed, no grouping.
pub fn decimal_format(value: f64, max_fraction: usize) -> String {
    // Rust's fixed-precision formatting rounds the exact binary value with
    // ties to even, which is what DecimalFormat does since JDK 8.
    let mut s = format!("{value:.max_fraction$}");
    if s.contains('.') {
        while s.ends_with('0') {
            s.pop();
        }
        if s.ends_with('.') {
            s.pop();
        }
    }
    if s == "-0" { "0".to_owned() } else { s }
}

/// Kotlin `Double.roundToInt()` (`Math.round`): half up, NaN → 0, saturating.
pub fn round_to_int(value: f64) -> i32 {
    if value.is_nan() {
        return 0;
    }
    let r = (value + 0.5).floor();
    if r >= f64::from(i32::MAX) {
        i32::MAX
    } else if r <= f64::from(i32::MIN) {
        i32::MIN
    } else {
        r as i32
    }
}

/// Kotlin `String.toDouble()` (`java.lang.Double.parseDouble`): surrounding
/// whitespace and control characters ignored, an optional `f`/`F`/`d`/`D`
/// suffix, `NaN`/`Infinity`. `None` where Java throws `NumberFormatException`.
pub fn parse_java_double(text: &str) -> Option<f64> {
    let t = text.trim_matches(|c: char| c <= ' ');
    if t.is_empty() {
        return None;
    }
    let body = match t.strip_suffix(['f', 'F', 'd', 'D']) {
        Some(b) if !b.is_empty() => b,
        _ => t,
    };
    let (sign, rest) = match body.as_bytes()[0] {
        b'-' => (-1.0, &body[1..]),
        b'+' => (1.0, &body[1..]),
        _ => (1.0, body),
    };
    match rest {
        "NaN" => return Some(f64::NAN),
        "Infinity" => return Some(sign * f64::INFINITY),
        _ => {}
    }
    // Java accepts only digits, one point and an exponent here; Rust would
    // also take "inf"/"nan", which Java rejects.
    let valid = !rest.is_empty()
        && rest
            .chars()
            .all(|c| c.is_ascii_digit() || matches!(c, '.' | 'e' | 'E' | '+' | '-'))
        && rest.chars().any(|c| c.is_ascii_digit());
    if !valid {
        return None;
    }
    rest.parse::<f64>().ok().map(|v| sign * v)
}

/// `NumberFormat.getInstance(Locale.US).parse(text)`: parses the longest
/// numeric prefix (grouping commas allowed in the integer part); `None` where
/// upstream gets a `ParseException` (no leading number at all).
pub fn parse_number_format(text: &str) -> Option<f64> {
    let mut chars = text.chars().peekable();
    let mut out = String::new();
    if chars.peek() == Some(&'-') {
        out.push('-');
        chars.next();
    }
    let mut digits = 0;
    while let Some(&c) = chars.peek() {
        if c.is_ascii_digit() {
            out.push(c);
            digits += 1;
            chars.next();
        } else if c == ',' && digits > 0 {
            chars.next();
        } else {
            break;
        }
    }
    if chars.peek() == Some(&'.') {
        chars.next();
        let mut fraction = String::new();
        while let Some(&c) = chars.peek() {
            if c.is_ascii_digit() {
                fraction.push(c);
                chars.next();
            } else {
                break;
            }
        }
        if !fraction.is_empty() {
            out.push('.');
            out.push_str(&fraction);
            digits += fraction.len();
        }
    }
    if digits == 0 {
        return None;
    }
    out.parse::<f64>().ok()
}

/// `Integer.parseInt`: optional sign then decimal digits only; `None` where
/// Java throws (empty, junk, overflow).
pub fn parse_java_int(text: &str) -> Option<i32> {
    let digits = text
        .strip_prefix(['-', '+'])
        .unwrap_or(text)
        .chars()
        .all(|c| c.is_ascii_digit());
    if !digits || text.trim_start_matches(['-', '+']).is_empty() {
        return None;
    }
    text.parse::<i32>().ok()
}

/// Kotlin `Double.toString()` (`java.lang.Double.toString`): shortest digits,
/// plain notation with at least one fraction digit for 1e-3 ≤ |v| < 1e7,
/// computerized scientific notation (`1.0E7`) otherwise.
pub fn java_double_to_string(value: f64) -> String {
    if value.is_nan() {
        return "NaN".to_owned();
    }
    if value.is_infinite() {
        return if value > 0.0 { "Infinity" } else { "-Infinity" }.to_owned();
    }
    if value == 0.0 {
        return if value.is_sign_negative() {
            "-0.0"
        } else {
            "0.0"
        }
        .to_owned();
    }
    let abs = value.abs();
    if (1e-3..1e7).contains(&abs) {
        let s = format!("{value}");
        if s.contains('.') { s } else { format!("{s}.0") }
    } else {
        let s = format!("{value:e}");
        let (mantissa, exponent) = s.split_once('e').expect("{:e} has an exponent");
        let mantissa = if mantissa.contains('.') {
            mantissa.to_owned()
        } else {
            format!("{mantissa}.0")
        };
        format!("{mantissa}E{exponent}")
    }
}

/// Days since 2000-01-01 → `YYYY-MM-DD`.
pub fn iso_date(date: LocalDate) -> String {
    date.to_csv_string()
}

/// Local wall-clock parts of an instant.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WallTime {
    pub date: LocalDate,
    pub hour: i32,
    pub minute: i32,
    pub second: i32,
}

/// The local date and time at `epoch_ms` for a UTC offset.
pub fn local_date_time(epoch_ms: i64, utc_offset_ms: i32) -> WallTime {
    let local = epoch_ms + i64::from(utc_offset_ms);
    let date = LocalDate::from_unix_time_ms(local);
    let ms_of_day = local - date.unix_time_ms();
    let secs = (ms_of_day / 1000) as i32;
    WallTime {
        date,
        hour: secs / 3600,
        minute: (secs / 60) % 60,
        second: secs % 60,
    }
}

/// `getBackupDateFormat()`: `yyyy-MM-dd HHmmss` in local time.
pub fn backup_timestamp(epoch_ms: i64, utc_offset_ms: i32) -> String {
    let t = local_date_time(epoch_ms, utc_offset_ms);
    format!(
        "{} {:02}{:02}{:02}",
        t.date.to_csv_string(),
        t.hour,
        t.minute,
        t.second
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frequency_labels() {
        assert_eq!(format_frequency(1, 1), "Every day");
        assert_eq!(format_frequency(1, 7), "Every week");
        assert_eq!(format_frequency(1, 30), "Every month");
        assert_eq!(format_frequency(1, 31), "Every month");
        assert_eq!(format_frequency(4, 30), "4 times per month");
        assert_eq!(format_frequency(1, 3), "Every 3 days");
        assert_eq!(format_frequency(3, 7), "3 times per week");
        assert_eq!(format_frequency(3, 10), "3 times in 10 days");
        assert_eq!(numerical_frequency_label(1, 7), "Every week");
        assert_eq!(numerical_frequency_label(2, 5), "2/5");
    }

    #[test]
    fn weekday_labels() {
        assert_eq!(
            weekday_list_label(WeekdayList::EVERY_DAY),
            "Any day of the week"
        );
        // Saturday + Sunday.
        assert_eq!(
            weekday_list_label(WeekdayList::from_packed(0b11)),
            "Weekends"
        );
        // Monday to Friday.
        assert_eq!(
            weekday_list_label(WeekdayList::from_packed(0b111_1100)),
            "Monday to Friday"
        );
        assert_eq!(
            weekday_list_label(WeekdayList::from_packed(0b100)),
            "Monday"
        );
        assert_eq!(
            weekday_list_label(WeekdayList::from_packed(0b1_0101)),
            "Sat, Mon, Wed"
        );
    }

    #[test]
    fn times() {
        assert_eq!(format_time(8, 30, false), "8:30 AM");
        assert_eq!(format_time(0, 5, false), "12:05 AM");
        assert_eq!(format_time(12, 0, false), "12:00 PM");
        assert_eq!(format_time(23, 59, false), "11:59 PM");
        assert_eq!(format_time(8, 30, true), "08:30");
    }

    #[test]
    fn decimal_format_is_half_even_on_the_binary_value() {
        assert_eq!(decimal_format(0.1, 2), "0.1");
        assert_eq!(decimal_format(10.0, 2), "10");
        assert_eq!(decimal_format(0.125, 2), "0.12");
        assert_eq!(decimal_format(0.375, 2), "0.38");
        assert_eq!(decimal_format(1.005, 2), "1");
        assert_eq!(decimal_format(0.003, 3), "0.003");
        assert_eq!(decimal_format(-0.001, 3), "-0.001");
        assert_eq!(decimal_format(-0.0001, 3), "0");
    }

    #[test]
    fn round_to_int_is_math_round() {
        assert_eq!(round_to_int(2.5), 3);
        assert_eq!(round_to_int(-2.5), -2);
        assert_eq!(round_to_int(99.9996), 100);
        assert_eq!(round_to_int(f64::NAN), 0);
        assert_eq!(round_to_int(1e300), i32::MAX);
        assert_eq!(round_to_int(-1e300), i32::MIN);
    }

    #[test]
    fn java_double_parsing() {
        assert_eq!(parse_java_double("10"), Some(10.0));
        assert_eq!(parse_java_double(" 2.5 "), Some(2.5));
        assert_eq!(parse_java_double("1e3"), Some(1000.0));
        assert_eq!(parse_java_double(".5"), Some(0.5));
        assert_eq!(parse_java_double("5."), Some(5.0));
        assert_eq!(parse_java_double("3d"), Some(3.0));
        assert_eq!(parse_java_double("-1"), Some(-1.0));
        assert_eq!(parse_java_double(""), None);
        assert_eq!(parse_java_double("."), None);
        assert_eq!(parse_java_double("1.2.3"), None);
        assert_eq!(parse_java_double("inf"), None);
        assert!(parse_java_double("NaN").unwrap().is_nan());
    }

    #[test]
    fn number_format_parsing() {
        assert_eq!(parse_number_format("12.5"), Some(12.5));
        assert_eq!(parse_number_format("1,234.5"), Some(1234.5));
        assert_eq!(parse_number_format("12abc"), Some(12.0));
        assert_eq!(parse_number_format("-0.001"), Some(-0.001));
        assert_eq!(parse_number_format("abc"), None);
        assert_eq!(parse_number_format(""), None);
        assert_eq!(parse_number_format("."), None);
    }

    #[test]
    fn java_int_parsing() {
        assert_eq!(parse_java_int("12"), Some(12));
        assert_eq!(parse_java_int("-3"), Some(-3));
        assert_eq!(parse_java_int(""), None);
        assert_eq!(parse_java_int("-"), None);
        assert_eq!(parse_java_int("1x"), None);
        assert_eq!(parse_java_int("99999999999"), None);
    }

    #[test]
    fn java_double_to_string_matches_the_jvm() {
        assert_eq!(java_double_to_string(10.0), "10.0");
        assert_eq!(java_double_to_string(0.0), "0.0");
        assert_eq!(java_double_to_string(0.5), "0.5");
        assert_eq!(java_double_to_string(1e7), "1.0E7");
        assert_eq!(java_double_to_string(1.5e-5), "1.5E-5");
        assert_eq!(java_double_to_string(123_456.75), "123456.75");
    }

    #[test]
    fn local_times() {
        // 2026-11-30 00:30 UTC, at UTC+2.
        let utc = LocalDate::from_ymd(2026, 11, 30).unix_time_ms() + 30 * 60_000;
        let t = local_date_time(utc, 2 * 3_600_000);
        assert_eq!(t.date, LocalDate::from_ymd(2026, 11, 30));
        assert_eq!((t.hour, t.minute), (2, 30));
        let t = local_date_time(utc, -3_600_000);
        assert_eq!(t.date, LocalDate::from_ymd(2026, 11, 29));
        assert_eq!((t.hour, t.minute), (23, 30));
        assert_eq!(
            backup_timestamp(utc + 5_000, 0),
            "2026-11-30 003005".to_owned()
        );
        assert_eq!(header_weekday(LocalDate::from_ymd(2026, 11, 30)), "MON");
    }
}
