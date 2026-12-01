//! Time zones for the fake shell: fixed UTC offsets, and two zones with
//! daylight saving time (America/Chicago and Europe/London, current rules).
//!
//! A real shell asks the platform (`TimeZone.getOffset`, `TimeZone.current`)
//! for the offset at an instant and resolves a local wall-clock time into an
//! instant with the zone's rules. This is the same, hand-rolled for two zones
//! so the tests need no tz database.

use habits_domain::LocalDate;

pub const MINUTE: i64 = 60_000;
pub const HOUR: i64 = 60 * MINUTE;
pub const DAY: i64 = 24 * HOUR;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Zone {
    /// A fixed offset from UTC, in minutes (e.g. +345 for Asia/Kathmandu).
    Fixed(i32),
    /// UTC−6 (CST), and UTC−5 (CDT) from the second Sunday of March at 02:00
    /// local to the first Sunday of November at 02:00 local.
    Chicago,
    /// UTC+0 (GMT), and UTC+1 (BST) from the last Sunday of March at 01:00 UTC
    /// to the last Sunday of October at 01:00 UTC.
    London,
}

/// How a local wall-clock time maps to instants.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Resolved {
    Unique(i64),
    /// Skipped by a spring-forward change; `ends` is the transition instant,
    /// the first instant after the gap.
    Gap {
        ends: i64,
    },
    /// Repeated by a fall-back change.
    Overlap {
        earlier: i64,
        later: i64,
    },
}

/// Midnight UTC of `y-m-d`, in epoch ms.
pub fn utc_midnight(y: i32, m: i32, d: i32) -> i64 {
    LocalDate::from_ymd(y, m, d).unix_time_ms()
}

fn nth_sunday(y: i32, m: i32, n: i32) -> LocalDate {
    let first = LocalDate::from_ymd(y, m, 1);
    let to_sunday = (7 - first.day_of_week().days_since_sunday()) % 7;
    first.plus(to_sunday + 7 * (n - 1))
}

fn last_sunday(y: i32, m: i32) -> LocalDate {
    let last = LocalDate::from_ymd(y, m, 1).plus(LocalDate::from_ymd(y, m, 1).month_length() - 1);
    last.minus(last.day_of_week().days_since_sunday())
}

impl Zone {
    /// Standard and daylight offsets, in ms.
    fn offsets(self) -> (i64, i64) {
        match self {
            Zone::Fixed(minutes) => (i64::from(minutes) * MINUTE, i64::from(minutes) * MINUTE),
            Zone::Chicago => (-6 * HOUR, -5 * HOUR),
            Zone::London => (0, HOUR),
        }
    }

    /// The instants daylight time starts and ends in year `y`.
    pub fn dst(self, y: i32) -> Option<(i64, i64)> {
        match self {
            Zone::Fixed(_) => None,
            Zone::Chicago => Some((
                // 02:00 CST = 08:00 UTC; 02:00 CDT = 07:00 UTC.
                nth_sunday(y, 3, 2).unix_time_ms() + 8 * HOUR,
                nth_sunday(y, 11, 1).unix_time_ms() + 7 * HOUR,
            )),
            Zone::London => Some((
                last_sunday(y, 3).unix_time_ms() + HOUR,
                last_sunday(y, 10).unix_time_ms() + HOUR,
            )),
        }
    }

    /// The UTC offset at `epoch_ms`, in ms (`TimeZone.getOffset`).
    pub fn offset_at(self, epoch_ms: i64) -> i32 {
        let (standard, daylight) = self.offsets();
        let year = LocalDate::from_unix_time_ms(epoch_ms).year();
        let offset = match self.dst(year) {
            Some((start, end)) if (start..end).contains(&epoch_ms) => daylight,
            _ => standard,
        };
        offset as i32
    }

    /// Local wall-clock ms (as if UTC) at `epoch_ms`.
    pub fn local(self, epoch_ms: i64) -> i64 {
        epoch_ms + i64::from(self.offset_at(epoch_ms))
    }

    /// The instants whose local time is `local_ms`.
    pub fn resolve(self, local_ms: i64) -> Resolved {
        let (standard, daylight) = self.offsets();
        let mut valid: Vec<i64> = [local_ms - standard, local_ms - daylight]
            .into_iter()
            .filter(|&t| self.local(t) == local_ms)
            .collect();
        valid.sort_unstable();
        valid.dedup();
        match valid[..] {
            [t] => Resolved::Unique(t),
            [earlier, later] => Resolved::Overlap { earlier, later },
            _ => {
                let year = LocalDate::from_unix_time_ms(local_ms).year();
                let (start, _) = self.dst(year).expect("only DST zones have gaps");
                Resolved::Gap { ends: start }
            }
        }
    }

    /// The instant at local `date` `hour:minute`, unique or the earlier one.
    pub fn instant(self, date: LocalDate, hour: i32, minute: i32) -> i64 {
        let local = date.unix_time_ms() + i64::from(hour) * HOUR + i64::from(minute) * MINUTE;
        match self.resolve(local) {
            Resolved::Unique(t) | Resolved::Overlap { earlier: t, .. } => t,
            Resolved::Gap { ends } => ends,
        }
    }
}
