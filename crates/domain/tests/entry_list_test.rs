//! Port of `uhabits-core/src/commonTest/.../core/models/EntryListTest.kt`.

mod common;

use common::KotlinRandom;
use habits_domain::entries::Interval;
use habits_domain::models::Entry as E;
use habits_domain::{
    Clock, DayOfWeek, Entry, EntryList, Frequency, LocalDate, TargetType, TruncateField,
    grouped_sum,
};

const NO: i32 = E::NO;
const SKIP: i32 = E::SKIP;
const UNKNOWN: i32 = E::UNKNOWN;
const YES_AUTO: i32 = E::YES_AUTO;
const YES_MANUAL: i32 = E::YES_MANUAL;

/// `setUp`: today is 2015-01-25 and the first weekday is Sunday.
fn clock() -> Clock {
    Clock::new(LocalDate::from_ymd(2015, 1, 25), DayOfWeek::Sunday)
}

fn day(offset: i32) -> LocalDate {
    LocalDate::from_ymd(2015, 1, 25).minus(offset)
}

fn ymd(y: i32, m: i32, d: i32) -> LocalDate {
    LocalDate::from_ymd(y, m, d)
}

#[test]
fn test_empty_list() {
    let mut entries = EntryList::new();
    let today = ymd(2015, 1, 25);

    assert_eq!(
        Entry::new(today.minus(0), UNKNOWN),
        entries.get(today.minus(0))
    );
    assert_eq!(
        Entry::new(today.minus(2), UNKNOWN),
        entries.get(today.minus(2))
    );
    assert_eq!(
        Entry::new(today.minus(5), UNKNOWN),
        entries.get(today.minus(5))
    );

    entries.add(Entry::new(today.minus(0), 10));
    entries.add(Entry::new(today.minus(0), 15)); // replace previous one
    entries.add(Entry::new(today.minus(5), 20));
    entries.add(Entry::new(today.minus(8), 30));
    assert_eq!(Entry::new(today.minus(0), 15), entries.get(today.minus(0)));
    assert_eq!(Entry::new(today.minus(5), 20), entries.get(today.minus(5)));
    assert_eq!(Entry::new(today.minus(8), 30), entries.get(today.minus(8)));

    let known = entries.get_known();
    assert_eq!(3, known.len());
    assert_eq!(Entry::new(today.minus(0), 15), known[0]);
    assert_eq!(Entry::new(today.minus(5), 20), known[1]);
    assert_eq!(Entry::new(today.minus(8), 30), known[2]);

    let actual = entries.get_by_interval(today.minus(5), today);
    assert_eq!(6, actual.len());
    assert_eq!(Entry::new(today.minus(0), 15), actual[0]);
    assert_eq!(Entry::new(today.minus(1), UNKNOWN), actual[1]);
    assert_eq!(Entry::new(today.minus(2), UNKNOWN), actual[2]);
    assert_eq!(Entry::new(today.minus(3), UNKNOWN), actual[3]);
    assert_eq!(Entry::new(today.minus(4), UNKNOWN), actual[4]);
    assert_eq!(Entry::new(today.minus(5), 20), actual[5]);
}

#[test]
fn test_compute_boolean() {
    let today = ymd(2015, 1, 25);

    let mut original = EntryList::new();
    original.add(Entry::new(today.minus(4), YES_MANUAL));
    original.add(Entry::new(today.minus(9), YES_MANUAL));
    original.add(Entry::new(today.minus(10), YES_MANUAL));

    let mut computed = EntryList::new();
    computed.recompute_from(&original, Frequency::new(1, 3), false, clock());

    let expected = vec![
        Entry::new(today.minus(2), YES_AUTO),
        Entry::new(today.minus(3), YES_AUTO),
        Entry::new(today.minus(4), YES_MANUAL),
        Entry::new(today.minus(7), YES_AUTO),
        Entry::new(today.minus(8), YES_AUTO),
        Entry::new(today.minus(9), YES_MANUAL),
        Entry::new(today.minus(10), YES_MANUAL),
        Entry::new(today.minus(11), YES_AUTO),
        Entry::new(today.minus(12), YES_AUTO),
    ];
    assert_eq!(expected, computed.get_known());

    // Second call should replace all previously added entries
    computed.recompute_from(&EntryList::new(), Frequency::new(1, 3), false, clock());
    assert_eq!(Vec::<Entry>::new(), computed.get_known());
}

#[test]
fn test_compute_numerical_daily() {
    let today = ymd(2015, 1, 25);
    let clock = Clock::new(today, DayOfWeek::Sunday);

    let mut original = EntryList::new();
    original.add(Entry::new(today.minus(4), 100));
    original.add(Entry::new(today.minus(9), 200));
    original.add(Entry::new(today.minus(10), 300));

    let mut computed = EntryList::new();
    computed.recompute_from(&original, Frequency::DAILY, true, clock);

    let expected = vec![
        Entry::new(today, UNKNOWN),
        Entry::new(today.minus(1), UNKNOWN),
        Entry::new(today.minus(2), UNKNOWN),
        Entry::new(today.minus(3), UNKNOWN),
        Entry::new(today.minus(4), 100),
        Entry::new(today.minus(5), UNKNOWN),
        Entry::new(today.minus(6), UNKNOWN),
        Entry::new(today.minus(7), UNKNOWN),
        Entry::new(today.minus(8), UNKNOWN),
        Entry::new(today.minus(9), 200),
        Entry::new(today.minus(10), 300),
    ];
    assert_eq!(expected, computed.get_known());
}

#[test]
fn test_compute_numerical_weekly() {
    let mut original = EntryList::new();
    original.add(Entry::new(ymd(2015, 1, 12), 30000));
    original.add(Entry::new(ymd(2015, 1, 15), 20000));
    original.add(Entry::new(ymd(2015, 1, 19), 45000));
    original.add(Entry::new(ymd(2015, 1, 20), SKIP));
    original.add(Entry::new(ymd(2015, 1, 21), 20000));
    original.add(Entry::new(ymd(2015, 1, 25), 70000));

    let mut computed = EntryList::new();
    computed.recompute_from(&original, Frequency::WEEKLY, true, clock());
    computed.recompute_completion(Frequency::WEEKLY, true, TargetType::AtLeast, 70.0, clock());

    let expected = vec![
        Entry::full(ymd(2015, 1, 25), 70000, "", true),
        Entry::full(ymd(2015, 1, 24), UNKNOWN, "", true),
        Entry::full(ymd(2015, 1, 23), UNKNOWN, "", true),
        Entry::full(ymd(2015, 1, 22), UNKNOWN, "", true),
        Entry::full(ymd(2015, 1, 21), 20000, "", true),
        Entry::full(ymd(2015, 1, 20), SKIP, "", true),
        Entry::full(ymd(2015, 1, 19), 45000, "", true),
        Entry::full(ymd(2015, 1, 18), UNKNOWN, "", true),
        Entry::full(ymd(2015, 1, 17), UNKNOWN, "", false),
        Entry::full(ymd(2015, 1, 16), UNKNOWN, "", false),
        Entry::full(ymd(2015, 1, 15), 20000, "", false),
        Entry::full(ymd(2015, 1, 14), UNKNOWN, "", false),
        Entry::full(ymd(2015, 1, 13), UNKNOWN, "", false),
        Entry::full(ymd(2015, 1, 12), 30000, "", false),
    ];
    assert_eq!(expected, computed.get_known());
}

const GROUP_BY_OFFSETS: [i32; 100] = [
    0, 5, 9, 15, 17, 21, 23, 27, 28, 35, 41, 45, 47, 53, 56, 62, 70, 73, 78, 83, 86, 94, 101, 106,
    113, 114, 120, 126, 130, 133, 141, 143, 148, 151, 157, 164, 166, 171, 173, 176, 179, 183, 191,
    259, 264, 268, 270, 275, 282, 284, 289, 295, 302, 306, 310, 315, 323, 325, 328, 335, 343, 349,
    351, 353, 357, 359, 360, 367, 372, 376, 380, 385, 393, 400, 404, 412, 415, 418, 422, 425, 433,
    437, 444, 449, 455, 460, 462, 465, 470, 471, 479, 481, 485, 489, 494, 495, 500, 501, 503, 507,
];

/// `groupedSum` without a `firstWeekday` argument uses upstream's default.
const DEFAULT_WEEKDAY: DayOfWeek = DayOfWeek::Saturday;

#[test]
fn test_group_by_numerical() {
    let values: [i32; 100] = [
        230, 306, 148, 281, 134, 285, 104, 158, 325, 236, 303, 210, 118, 124, 301, 201, 156, 376,
        347, 367, 396, 134, 160, 381, 155, 354, 231, 134, 164, 354, 236, 398, 199, 221, 208, 397,
        253, 276, 214, 341, 299, 221, 353, 250, 341, 168, 374, 205, 182, 217, 297, 321, 104, 237,
        294, 110, 136, 229, 102, 271, 250, 294, 158, 319, 379, 126, 282, 155, 288, 159, 215, 247,
        207, 226, 244, 158, 371, 219, 272, 228, 350, 153, 356, 279, 394, 202, 213, 214, 112, 248,
        139, 245, 165, 256, 370, 187, 208, 231, 341, 312,
    ];

    let reference = ymd(2014, 6, 1);
    let mut entries = EntryList::new();
    for (offset, value) in GROUP_BY_OFFSETS.into_iter().zip(values) {
        entries.add(Entry::new(reference.minus(offset), value));
    }

    let by_month = grouped_sum(
        &entries.get_known(),
        TruncateField::Month,
        DEFAULT_WEEKDAY,
        true,
    );
    assert_eq!(17, by_month.len());
    assert_eq!(Entry::new(ymd(2014, 6, 1), 230), by_month[0]);
    assert_eq!(Entry::new(ymd(2013, 12, 1), 1988), by_month[6]);
    assert_eq!(Entry::new(ymd(2013, 5, 1), 1271), by_month[12]);

    let by_quarter = grouped_sum(
        &entries.get_known(),
        TruncateField::Quarter,
        DEFAULT_WEEKDAY,
        true,
    );
    assert_eq!(6, by_quarter.len());
    assert_eq!(Entry::new(ymd(2014, 4, 1), 3263), by_quarter[0]);
    assert_eq!(Entry::new(ymd(2013, 7, 1), 3838), by_quarter[3]);
    assert_eq!(Entry::new(ymd(2013, 1, 1), 4975), by_quarter[5]);

    let by_year = grouped_sum(
        &entries.get_known(),
        TruncateField::Year,
        DEFAULT_WEEKDAY,
        true,
    );
    assert_eq!(2, by_year.len());
    assert_eq!(Entry::new(ymd(2014, 1, 1), 8227), by_year[0]);
    assert_eq!(Entry::new(ymd(2013, 1, 1), 16172), by_year[1]);
}

#[test]
fn test_group_by_boolean() {
    let reference = ymd(2014, 6, 1);
    let mut entries = EntryList::new();
    for offset in GROUP_BY_OFFSETS {
        entries.add(Entry::new(reference.minus(offset), YES_MANUAL));
    }

    let by_month = grouped_sum(
        &entries.get_known(),
        TruncateField::Month,
        DEFAULT_WEEKDAY,
        false,
    );
    assert_eq!(17, by_month.len());
    assert_eq!(Entry::new(ymd(2014, 6, 1), 1_000), by_month[0]);
    assert_eq!(Entry::new(ymd(2013, 12, 1), 7_000), by_month[6]);
    assert_eq!(Entry::new(ymd(2013, 5, 1), 6_000), by_month[12]);

    let by_quarter = grouped_sum(
        &entries.get_known(),
        TruncateField::Quarter,
        DEFAULT_WEEKDAY,
        false,
    );
    assert_eq!(6, by_quarter.len());
    assert_eq!(Entry::new(ymd(2014, 4, 1), 15_000), by_quarter[0]);
    assert_eq!(Entry::new(ymd(2013, 7, 1), 17_000), by_quarter[3]);
    assert_eq!(Entry::new(ymd(2013, 1, 1), 20_000), by_quarter[5]);

    let by_year = grouped_sum(
        &entries.get_known(),
        TruncateField::Year,
        DEFAULT_WEEKDAY,
        false,
    );
    assert_eq!(2, by_year.len());
    assert_eq!(Entry::new(ymd(2014, 1, 1), 34_000), by_year[0]);
    assert_eq!(Entry::new(ymd(2013, 1, 1), 66_000), by_year[1]);
}

#[test]
fn test_add_from_interval() {
    let entries = vec![
        Entry::new(day(1), YES_MANUAL),
        Entry::with_notes(day(2), NO, "Test"),
        Entry::new(day(4), NO),
        Entry::new(day(5), YES_MANUAL),
        Entry::new(day(10), YES_MANUAL),
        Entry::new(day(11), NO),
    ];
    let intervals = vec![
        Interval::new(day(2), day(2), day(1)),
        Interval::new(day(6), day(5), day(4)),
        Interval::new(day(10), day(8), day(8)),
    ];
    let expected = vec![
        Entry::new(day(1), YES_MANUAL),
        Entry::with_notes(day(2), YES_AUTO, "Test"),
        Entry::new(day(3), UNKNOWN),
        Entry::new(day(4), YES_AUTO),
        Entry::new(day(5), YES_MANUAL),
        Entry::new(day(6), YES_AUTO),
        Entry::new(day(7), UNKNOWN),
        Entry::new(day(8), YES_AUTO),
        Entry::new(day(9), YES_AUTO),
        Entry::new(day(10), YES_MANUAL),
        Entry::new(day(11), NO),
    ];
    let actual = EntryList::build_entries_from_interval(&entries, &intervals);
    assert_eq!(expected, actual);
}

#[test]
fn test_snap_intervals_together1() {
    let mut original = vec![
        Interval::new(day(8), day(8), day(2)),
        Interval::new(day(12), day(12), day(6)),
        Interval::new(day(20), day(20), day(14)),
        Interval::new(day(27), day(27), day(21)),
    ];
    let expected = vec![
        Interval::new(day(8), day(8), day(2)),
        Interval::new(day(15), day(12), day(9)),
        Interval::new(day(22), day(20), day(16)),
        Interval::new(day(29), day(27), day(23)),
    ];
    EntryList::snap_intervals_together(&mut original);
    assert_eq!(expected, original);
}

#[test]
fn test_snap_intervals_together2() {
    let mut original = vec![
        Interval::new(day(6), day(4), day(0)),
        Interval::new(day(11), day(8), day(5)),
    ];
    let expected = vec![
        Interval::new(day(6), day(4), day(0)),
        Interval::new(day(13), day(8), day(7)),
    ];
    EntryList::snap_intervals_together(&mut original);
    assert_eq!(expected, original);
}

#[test]
fn test_build_intervals1() {
    let entries = vec![
        Entry::new(day(8), YES_MANUAL),
        Entry::new(day(18), YES_MANUAL),
        Entry::new(day(23), YES_MANUAL),
    ];
    let expected = vec![
        Interval::new(day(8), day(8), day(2)),
        Interval::new(day(18), day(18), day(12)),
        Interval::new(day(23), day(23), day(17)),
    ];
    let actual = EntryList::build_intervals(Frequency::WEEKLY, &entries);
    assert_eq!(expected, actual);
}

#[test]
fn test_build_intervals2() {
    let entries = vec![
        Entry::new(day(8), YES_MANUAL),
        Entry::new(day(18), YES_MANUAL),
        Entry::new(day(23), YES_MANUAL),
    ];
    let expected = vec![
        Interval::new(day(8), day(8), day(8)),
        Interval::new(day(18), day(18), day(18)),
        Interval::new(day(23), day(23), day(23)),
    ];
    let actual = EntryList::build_intervals(Frequency::DAILY, &entries);
    assert_eq!(expected, actual);
}

#[test]
fn test_build_intervals3() {
    let entries = vec![
        Entry::new(day(8), YES_MANUAL),
        Entry::new(day(15), YES_MANUAL),
        Entry::new(day(18), YES_MANUAL),
        Entry::new(day(22), YES_MANUAL),
        Entry::new(day(23), YES_MANUAL),
    ];
    let expected = vec![
        Interval::new(day(18), day(15), day(12)),
        Interval::new(day(22), day(18), day(16)),
        Interval::new(day(23), day(22), day(17)),
    ];
    let actual = EntryList::build_intervals(Frequency::TWO_TIMES_PER_WEEK, &entries);
    assert_eq!(expected, actual);
}

#[test]
fn test_build_intervals4() {
    let entries = vec![
        Entry::new(day(10), YES_MANUAL),
        Entry::new(day(20), SKIP),
        Entry::new(day(30), YES_MANUAL),
    ];
    let expected = vec![
        Interval::new(day(10), day(10), day(8)),
        Interval::new(day(30), day(30), day(28)),
    ];
    let actual = EntryList::build_intervals(Frequency::new(1, 3), &entries);
    assert_eq!(expected, actual);
}

#[test]
fn test_weekday_frequency() {
    let mut entries = EntryList::new();
    let mut random = KotlinRandom::new(123);
    let mut weekday_count = [[0i32; 7]; 12];
    let mut month_count = [0i32; 12];

    // Add repetitions randomly from January to December
    let mut day = ymd(2015, 1, 1);
    for _ in 0..=364 {
        if random.next_boolean() {
            let month = (day.month() - 1) as usize;
            let weekday = ((day.day_of_week().days_since_sunday() + 1) % 7) as usize;

            // Leave the month of March empty, to check that it returns null
            if month == 2 {
                day = day.plus(1);
                continue;
            }

            entries.add(Entry::new(day, YES_MANUAL));
            weekday_count[month][weekday] += 1;
            month_count[month] += 1;
        }
        day = day.plus(1);
    }

    let freq = entries.compute_weekday_frequency(false);

    // Repetitions should be counted correctly
    for month in 0..12 {
        let month_start = ymd(2015, month as i32 + 1, 1);
        let actual_count = freq.get(&month_start);
        if month_count[month] == 0 {
            assert_eq!(None, actual_count);
        } else {
            assert_eq!(Some(&weekday_count[month]), actual_count);
        }
    }
}
