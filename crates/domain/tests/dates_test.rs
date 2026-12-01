//! Port of `uhabits-core/src/commonTest/.../platform/gui/DatesTest.kt`.

use habits_domain::time::{count_weekday_occurrences_in_month, weekday_sequence};
use habits_domain::{DayOfWeek, LocalDate};

fn ymd(y: i32, m: i32, d: i32) -> LocalDate {
    LocalDate::from_ymd(y, m, d)
}

#[test]
fn test_dates_before2000() {
    let date = LocalDate::new(-1);
    assert_eq!(31, date.day());
    assert_eq!(12, date.month());
    assert_eq!(1999, date.year());
}

#[test]
fn test_day_of_week_before2000() {
    // 1999-12-31 (daysSince2000 = -1) was a Friday
    assert_eq!(DayOfWeek::Friday, ymd(1999, 12, 31).day_of_week());
    // 1999-12-30 (daysSince2000 = -2) was a Thursday
    assert_eq!(DayOfWeek::Thursday, ymd(1999, 12, 30).day_of_week());
    // 1999-12-25 (Saturday)
    assert_eq!(DayOfWeek::Saturday, ymd(1999, 12, 25).day_of_week());
    // 1999-12-26 (Sunday)
    assert_eq!(DayOfWeek::Sunday, ymd(1999, 12, 26).day_of_week());
}

#[test]
fn test_from_unix_time_before2000() {
    let epoch2000 = 946_684_800_000_i64;
    let ms_per_day = 86_400_000_i64;
    // One millisecond before 2000-01-01 should be 1999-12-31
    let just_before2000 = LocalDate::from_unix_time_ms(epoch2000 - 1);
    assert_eq!(ymd(1999, 12, 31), just_before2000);
    // One full day before 2000-01-01 should be 1999-12-31
    let one_day_before = LocalDate::from_unix_time_ms(epoch2000 - ms_per_day);
    assert_eq!(ymd(1999, 12, 31), one_day_before);
    // One full day + 1ms before should be 1999-12-30
    let one_day_and_one_ms_before = LocalDate::from_unix_time_ms(epoch2000 - ms_per_day - 1);
    assert_eq!(ymd(1999, 12, 30), one_day_and_one_ms_before);
}

#[test]
fn test_get_weekday_sequence() {
    use DayOfWeek::*;
    let seq = weekday_sequence(Tuesday);
    assert_eq!(
        [
            Tuesday, Wednesday, Thursday, Friday, Saturday, Sunday, Monday
        ],
        seq
    );
    let seq_sun = weekday_sequence(Sunday);
    assert_eq!(
        [
            Sunday, Monday, Tuesday, Wednesday, Thursday, Friday, Saturday
        ],
        seq_sun
    );
}

#[test]
fn test_count_weekday_occurrences_in_month() {
    // February 2018 (28 days, starts on Thursday)
    assert_eq!(
        [4, 4, 4, 4, 4, 4, 4],
        count_weekday_occurrences_in_month(ymd(2018, 2, 1))
    );
    // February 2020 (leap, 29 days, starts on Saturday)
    assert_eq!(
        [5, 4, 4, 4, 4, 4, 4],
        count_weekday_occurrences_in_month(ymd(2020, 2, 1))
    );
    // April 2020 (30 days, starts on Wednesday)
    assert_eq!(
        [4, 4, 4, 4, 5, 5, 4],
        count_weekday_occurrences_in_month(ymd(2020, 4, 1))
    );
    // August 2020 (31 days, starts on Saturday)
    assert_eq!(
        [5, 5, 5, 4, 4, 4, 4],
        count_weekday_occurrences_in_month(ymd(2020, 8, 1))
    );
}

#[test]
fn test_start_of_week() {
    // Wednesday 2015-01-28
    let wed = ymd(2015, 1, 28);

    // firstWeekday = SUNDAY -> start is Sunday 2015-01-25
    assert_eq!(ymd(2015, 1, 25), wed.start_of_week(DayOfWeek::Sunday));

    // firstWeekday = MONDAY -> start is Monday 2015-01-26
    assert_eq!(ymd(2015, 1, 26), wed.start_of_week(DayOfWeek::Monday));

    // firstWeekday = WEDNESDAY -> start is Wednesday 2015-01-28 (same day)
    assert_eq!(ymd(2015, 1, 28), wed.start_of_week(DayOfWeek::Wednesday));

    // firstWeekday = SATURDAY -> start is Saturday 2015-01-24
    assert_eq!(ymd(2015, 1, 24), wed.start_of_week(DayOfWeek::Saturday));
}

#[test]
fn test_start_of_month() {
    assert_eq!(ymd(2015, 1, 1), ymd(2015, 1, 25).start_of_month());
    assert_eq!(ymd(2015, 2, 1), ymd(2015, 2, 28).start_of_month());
    assert_eq!(ymd(2024, 2, 1), ymd(2024, 2, 29).start_of_month());
}

#[test]
fn test_start_of_quarter() {
    assert_eq!(ymd(2015, 1, 1), ymd(2015, 1, 15).start_of_quarter());
    assert_eq!(ymd(2015, 1, 1), ymd(2015, 3, 31).start_of_quarter());
    assert_eq!(ymd(2015, 4, 1), ymd(2015, 4, 1).start_of_quarter());
    assert_eq!(ymd(2015, 4, 1), ymd(2015, 6, 15).start_of_quarter());
    assert_eq!(ymd(2015, 7, 1), ymd(2015, 9, 30).start_of_quarter());
    assert_eq!(ymd(2015, 10, 1), ymd(2015, 12, 31).start_of_quarter());
}

#[test]
fn test_start_of_year() {
    assert_eq!(ymd(2015, 1, 1), ymd(2015, 6, 15).start_of_year());
    assert_eq!(ymd(2024, 1, 1), ymd(2024, 12, 31).start_of_year());
}

#[test]
fn test_to_csv_string() {
    assert_eq!("2015-01-25", ymd(2015, 1, 25).to_csv_string());
    assert_eq!("2024-02-29", ymd(2024, 2, 29).to_csv_string());
    assert_eq!("1999-12-31", ymd(1999, 12, 31).to_csv_string());
}

#[test]
fn test_comparisons() {
    let jan1 = ymd(2015, 1, 1);
    let jan2 = ymd(2015, 1, 2);
    let jan1b = ymd(2015, 1, 1);

    assert!(jan1 < jan2);
    assert!(jan2 > jan1);
    assert!(jan1 <= jan1b);
    assert!(jan1 >= jan1b);
    assert_eq!(jan1, jan1b);
}
