//! Port of `org.isoron.platform.time` (Dates.kt). Upstream keeps "today" and
//! the first weekday in globals; this port passes them explicitly instead.

use serde::{Deserialize, Serialize};

/// Day of week, numbered like upstream (`daysSinceSunday`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[repr(u8)]
pub enum DayOfWeek {
    Sunday = 0,
    Monday = 1,
    Tuesday = 2,
    Wednesday = 3,
    Thursday = 4,
    Friday = 5,
    Saturday = 6,
}

impl DayOfWeek {
    pub const ALL: [DayOfWeek; 7] = [
        DayOfWeek::Sunday,
        DayOfWeek::Monday,
        DayOfWeek::Tuesday,
        DayOfWeek::Wednesday,
        DayOfWeek::Thursday,
        DayOfWeek::Friday,
        DayOfWeek::Saturday,
    ];

    pub fn days_since_sunday(self) -> i32 {
        self as i32
    }

    pub fn from_days_since_sunday(n: i32) -> DayOfWeek {
        Self::ALL[n.rem_euclid(7) as usize]
    }

    /// Upstream's integer weekday preference (`firstWeekdayInt`, also
    /// `Calendar.DAY_OF_WEEK`): 1 = Sunday … 7 = Saturday. Upstream indexes
    /// `DayOfWeek.entries[n - 1]`, so values outside 1..=7 are rejected.
    pub fn from_calendar_int(n: i32) -> Option<DayOfWeek> {
        (1..=7).contains(&n).then(|| Self::ALL[(n - 1) as usize])
    }

    /// Inverse of [`DayOfWeek::from_calendar_int`].
    pub fn to_calendar_int(self) -> i32 {
        self as i32 + 1
    }
}

/// Upstream `TruncateField`: the bucket a date is truncated to in grouped
/// views (bar chart, score chart, target card).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TruncateField {
    Day,
    WeekNumber,
    Month,
    Quarter,
    Year,
}

/// Upstream `getWeekdaySequence`: seven weekdays starting at `first`.
pub fn weekday_sequence(first: DayOfWeek) -> [DayOfWeek; 7] {
    std::array::from_fn(|offset| {
        DayOfWeek::from_days_since_sunday(first.days_since_sunday() + offset as i32)
    })
}

const LEAP_OFFSET: [i32; 13] = [0, 31, 60, 91, 121, 152, 182, 213, 244, 274, 305, 335, 366];
const NON_LEAP_OFFSET: [i32; 13] = [0, 31, 59, 90, 120, 151, 181, 212, 243, 273, 304, 334, 365];
const EPOCH_2000_MILLIS: i64 = 946_684_800_000;
const MILLIS_PER_DAY: i64 = 86_400_000;

pub fn is_leap_year(year: i32) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

/// Upstream `daysSince2000(year, month, day)`, including its use of `ceil` on
/// negative offsets for years before 2000.
fn days_since_2000(year: i32, month: i32, day: i32) -> i32 {
    let y = (year - 2000) as f64;
    let mut result = 365 * (year - 2000);
    result += (y / 4.0).ceil() as i32;
    result -= (y / 100.0).ceil() as i32;
    result += (y / 400.0).ceil() as i32;
    let offsets = if is_leap_year(year) {
        &LEAP_OFFSET
    } else {
        &NON_LEAP_OFFSET
    };
    result += offsets[(month - 1) as usize];
    result += day - 1;
    result
}

/// A calendar date, stored as days since 2000-01-01 (a Saturday). This is the
/// sync key for entries: never convert through a timestamp in local time.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct LocalDate(pub i32);

impl LocalDate {
    pub const fn new(days_since_2000: i32) -> Self {
        LocalDate(days_since_2000)
    }

    pub fn from_ymd(year: i32, month: i32, day: i32) -> Self {
        LocalDate(days_since_2000(year, month, day))
    }

    pub fn days_since_2000(self) -> i32 {
        self.0
    }

    pub fn day_of_week(self) -> DayOfWeek {
        match self.0.rem_euclid(7) {
            0 => DayOfWeek::Saturday,
            1 => DayOfWeek::Sunday,
            2 => DayOfWeek::Monday,
            3 => DayOfWeek::Tuesday,
            4 => DayOfWeek::Wednesday,
            5 => DayOfWeek::Thursday,
            _ => DayOfWeek::Friday,
        }
    }

    /// Upstream `updateYearMonthDayCache`. Like upstream, only supports dates
    /// from 1600-01-01 onwards.
    pub fn ymd(self) -> (i32, i32, i32) {
        let mut year = 2000;
        let mut curr_day = 0;
        if self.0 < 0 {
            year -= 400;
            curr_day -= 146_097;
        }
        loop {
            let len = if is_leap_year(year) { 366 } else { 365 };
            if self.0 < curr_day + len {
                break;
            }
            year += 1;
            curr_day += len;
        }
        let offsets = if is_leap_year(year) {
            &LEAP_OFFSET
        } else {
            &NON_LEAP_OFFSET
        };
        let mut month = 1;
        while self.0 >= curr_day + offsets[month] {
            month += 1;
        }
        curr_day += offsets[month - 1];
        (year, month as i32, self.0 - curr_day + 1)
    }

    pub fn year(self) -> i32 {
        self.ymd().0
    }

    pub fn month(self) -> i32 {
        self.ymd().1
    }

    pub fn day(self) -> i32 {
        self.ymd().2
    }

    pub fn month_length(self) -> i32 {
        let (year, month, _) = self.ymd();
        match month {
            4 | 6 | 9 | 11 => 30,
            2 if is_leap_year(year) => 29,
            2 => 28,
            _ => 31,
        }
    }

    pub fn year_length(self) -> i32 {
        if is_leap_year(self.year()) { 366 } else { 365 }
    }

    pub fn is_older_than(self, other: LocalDate) -> bool {
        self.0 < other.0
    }

    pub fn is_newer_than(self, other: LocalDate) -> bool {
        self.0 > other.0
    }

    pub fn plus(self, days: i32) -> LocalDate {
        LocalDate(self.0 + days)
    }

    pub fn minus(self, days: i32) -> LocalDate {
        LocalDate(self.0 - days)
    }

    pub fn days_until(self, other: LocalDate) -> i32 {
        other.0 - self.0
    }

    /// Milliseconds since the Unix epoch at UTC midnight of this date. This is
    /// the `timestamp` column of the Loop `.db` Repetitions table.
    pub fn unix_time_ms(self) -> i64 {
        EPOCH_2000_MILLIS + self.0 as i64 * MILLIS_PER_DAY
    }

    /// Upstream `LocalDate.fromUnixTime`. Only meaningful for timestamps in
    /// the supported range; use [`LocalDate::try_from_unix_time_ms`] for
    /// untrusted input.
    pub fn from_unix_time_ms(millis: i64) -> LocalDate {
        let diff = millis - EPOCH_2000_MILLIS;
        let days = if diff >= 0 {
            diff / MILLIS_PER_DAY
        } else {
            (diff - MILLIS_PER_DAY + 1) / MILLIS_PER_DAY
        };
        LocalDate(days as i32)
    }

    /// Like [`LocalDate::from_unix_time_ms`], but `None` unless the date is
    /// within [`LocalDate::MIN_SUPPORTED`]..=[`LocalDate::MAX_SUPPORTED`].
    /// Use this for timestamps from files or the network: a wild date would
    /// otherwise make every per-day computation span billions of days.
    pub fn try_from_unix_time_ms(millis: i64) -> Option<LocalDate> {
        let diff = millis.checked_sub(EPOCH_2000_MILLIS)?;
        let days = diff.div_euclid(MILLIS_PER_DAY);
        let date = LocalDate(i32::try_from(days).ok()?);
        date.is_supported().then_some(date)
    }

    /// Earliest date accepted from untrusted input (1900-01-01).
    pub const MIN_SUPPORTED: LocalDate = LocalDate(-36_524);
    /// Latest date accepted from untrusted input (2199-12-31).
    pub const MAX_SUPPORTED: LocalDate = LocalDate(73_048);

    pub fn is_supported(self) -> bool {
        (Self::MIN_SUPPORTED..=Self::MAX_SUPPORTED).contains(&self)
    }

    pub fn start_of_week(self, first_weekday: DayOfWeek) -> LocalDate {
        let mut delta = self.day_of_week().days_since_sunday() - first_weekday.days_since_sunday();
        if delta < 0 {
            delta += 7;
        }
        self.minus(delta)
    }

    pub fn start_of_month(self) -> LocalDate {
        let (y, m, _) = self.ymd();
        LocalDate::from_ymd(y, m, 1)
    }

    pub fn start_of_quarter(self) -> LocalDate {
        let (y, m, _) = self.ymd();
        LocalDate::from_ymd(y, ((m - 1) / 3) * 3 + 1, 1)
    }

    pub fn start_of_year(self) -> LocalDate {
        LocalDate::from_ymd(self.year(), 1, 1)
    }

    /// Upstream `truncateDate` (EntryList.kt): the first day of the bucket
    /// containing this date. `first_weekday` only matters for weeks.
    pub fn truncate(self, field: TruncateField, first_weekday: DayOfWeek) -> LocalDate {
        match field {
            TruncateField::Day => self,
            TruncateField::WeekNumber => self.start_of_week(first_weekday),
            TruncateField::Month => self.start_of_month(),
            TruncateField::Quarter => self.start_of_quarter(),
            TruncateField::Year => self.start_of_year(),
        }
    }

    /// `YYYY-MM-DD`, as used in CSV exports.
    pub fn to_csv_string(self) -> String {
        let (y, m, d) = self.ymd();
        format!("{y:04}-{m:02}-{d:02}")
    }
}

impl std::fmt::Display for LocalDate {
    /// Upstream `LocalDate.toString()`: `LocalDate(2015-1-25)`.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let (y, m, d) = self.ymd();
        write!(f, "LocalDate({y}-{m}-{d})")
    }
}

/// Upstream `countWeekdayOccurrencesInMonth`. Indexed like `WeekdayList`
/// (0 = Saturday … 6 = Friday).
pub fn count_weekday_occurrences_in_month(start_of_month: LocalDate) -> [i32; 7] {
    let weekday = (start_of_month.day_of_week().days_since_sunday() + 1) % 7;
    let mut freq = [0; 7];
    for day in weekday..weekday + start_of_month.month_length() {
        freq[(day % 7) as usize] += 1;
    }
    freq
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn epoch_is_saturday() {
        assert_eq!(LocalDate::new(0).day_of_week(), DayOfWeek::Saturday);
        assert_eq!(LocalDate::new(0).ymd(), (2000, 1, 1));
    }

    #[test]
    fn ymd_round_trip() {
        for days in -146_097..20_000 {
            let d = LocalDate::new(days);
            let (y, m, day) = d.ymd();
            assert_eq!(LocalDate::from_ymd(y, m, day), d, "{y}-{m}-{day}");
        }
    }

    #[test]
    fn known_dates() {
        assert_eq!(
            LocalDate::from_ymd(2015, 1, 25).to_csv_string(),
            "2015-01-25"
        );
        assert_eq!(LocalDate::from_ymd(2024, 2, 29).month_length(), 29);
        assert_eq!(
            LocalDate::from_ymd(2026, 11, 30).day_of_week(),
            DayOfWeek::Monday
        );
    }

    #[test]
    fn unix_time_round_trip() {
        for days in [-1000, -1, 0, 1, 9000] {
            let d = LocalDate::new(days);
            assert_eq!(LocalDate::from_unix_time_ms(d.unix_time_ms()), d);
            assert_eq!(
                LocalDate::from_unix_time_ms(d.unix_time_ms() + MILLIS_PER_DAY - 1),
                d
            );
        }
    }

    #[test]
    fn supported_range() {
        assert_eq!(LocalDate::MIN_SUPPORTED, LocalDate::from_ymd(1900, 1, 1));
        assert_eq!(LocalDate::MAX_SUPPORTED, LocalDate::from_ymd(2199, 12, 31));
        for d in [
            LocalDate::MIN_SUPPORTED,
            LocalDate(0),
            LocalDate::MAX_SUPPORTED,
        ] {
            assert_eq!(LocalDate::try_from_unix_time_ms(d.unix_time_ms()), Some(d));
            assert_eq!(
                LocalDate::try_from_unix_time_ms(d.unix_time_ms() + MILLIS_PER_DAY - 1),
                Some(d)
            );
        }
        for ms in [
            i64::MIN,
            i64::MAX,
            LocalDate::MIN_SUPPORTED.unix_time_ms() - 1,
            LocalDate::MAX_SUPPORTED.unix_time_ms() + MILLIS_PER_DAY,
        ] {
            assert_eq!(LocalDate::try_from_unix_time_ms(ms), None, "{ms}");
        }
    }

    #[test]
    fn start_of_week() {
        let d = LocalDate::from_ymd(2026, 11, 30); // Monday
        assert_eq!(
            d.start_of_week(DayOfWeek::Sunday),
            LocalDate::from_ymd(2026, 11, 29)
        );
        assert_eq!(d.start_of_week(DayOfWeek::Monday), d);
        assert_eq!(
            d.start_of_week(DayOfWeek::Saturday),
            LocalDate::from_ymd(2026, 11, 28)
        );
    }
}
