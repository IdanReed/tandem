//! Calendar helpers over upstream's day numbering (`LocalDate.daysSince2000`).
//! Used by the generators and for readable diff reports, not by any comparison.

use crate::schema::Day;

const DAYS_FROM_EPOCH_TO_2000: i64 = 10_957;

/// Proleptic Gregorian date to `daysSince2000` (upstream `LocalDate(y, m, d)`).
pub fn days_since_2000(year: i32, month: u32, day: u32) -> Day {
    // Howard Hinnant's days_from_civil.
    let y = i64::from(year) - i64::from(month <= 2);
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let m = i64::from(month);
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + i64::from(day) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days_from_epoch = era * 146_097 + doe - 719_468;
    (days_from_epoch - DAYS_FROM_EPOCH_TO_2000) as Day
}

/// `daysSince2000` to (year, month, day).
pub fn civil(day: Day) -> (i32, u32, u32) {
    let z = i64::from(day) + DAYS_FROM_EPOCH_TO_2000 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let y = (yoe + era * 400 + i64::from(m <= 2)) as i32;
    (y, m, d)
}

pub fn is_leap_year(year: i32) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

pub fn month_length(year: i32, month: u32) -> u32 {
    match month {
        4 | 6 | 9 | 11 => 30,
        2 if is_leap_year(year) => 29,
        2 => 28,
        _ => 31,
    }
}

/// Upstream `DayOfWeek.daysSinceSunday` of a day (Sunday = 0, ..., Saturday = 6).
pub fn days_since_sunday(day: Day) -> i32 {
    (day.rem_euclid(7) + 6) % 7
}

/// Upstream `LocalDate.startOfWeek`, with `first_weekday` in the preference
/// convention (1 = Sunday, ..., 7 = Saturday).
pub fn start_of_week(day: Day, first_weekday: u8) -> Day {
    let mut delta = days_since_sunday(day) - (i32::from(first_weekday) - 1);
    if delta < 0 {
        delta += 7;
    }
    day - delta
}

/// `YYYY-MM-DD`, like upstream `LocalDate.toCSVString`.
pub fn format(day: Day) -> String {
    let (y, m, d) = civil(day);
    format!("{y:04}-{m:02}-{d:02}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_days_match_upstream() {
        assert_eq!(days_since_2000(2000, 1, 1), 0);
        assert_eq!(days_since_2000(2000, 3, 1), 60);
        // BaseUnitTest's today, LocalDate(2015, 1, 25).
        assert_eq!(days_since_2000(2015, 1, 25), 5503);
        assert_eq!(days_since_2000(1999, 12, 31), -1);
    }

    #[test]
    fn civil_round_trips() {
        for day in -1000..20_000 {
            let (y, m, d) = civil(day);
            assert_eq!(days_since_2000(y, m, d), day);
            assert!(d >= 1 && d <= month_length(y, m));
        }
    }

    #[test]
    fn weekdays_follow_upstream() {
        // 2000-01-01 was a Saturday; upstream maps daysSince2000 % 7 == 0 to SATURDAY.
        assert_eq!(days_since_sunday(0), 6);
        assert_eq!(days_since_sunday(1), 0);
        assert_eq!(days_since_sunday(-1), 5);
        // Monday-first week containing Sunday 2015-01-25 starts on Monday 2015-01-19.
        assert_eq!(start_of_week(5503, 2), days_since_2000(2015, 1, 19));
        assert_eq!(start_of_week(5503, 1), 5503);
        assert_eq!(format(5503), "2015-01-25");
    }
}
