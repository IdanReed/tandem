//! Port of `EntryList` (models/EntryList.kt): the date-keyed container plus
//! the algorithms that derive computed entries from original ones.
//!
//! Upstream reads "today" and the first weekday from globals; these functions
//! take a [`Clock`] instead.

use std::collections::{BTreeMap, HashSet};

use crate::habit::Clock;
use crate::jvm;
use crate::models::{Entry, Frequency, TargetType};
use crate::time::{DayOfWeek, LocalDate, TruncateField};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct EntryList {
    entries: BTreeMap<LocalDate, Entry>,
}

/// Upstream `EntryList.Interval`: a run of days around `center` that a
/// non-daily boolean habit's repetitions cover. `begin` is the oldest day.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Interval {
    pub begin: LocalDate,
    pub center: LocalDate,
    pub end: LocalDate,
}

impl Interval {
    pub fn new(begin: LocalDate, center: LocalDate, end: LocalDate) -> Self {
        Interval { begin, center, end }
    }

    pub fn length(self) -> i32 {
        self.begin.days_until(self.end) + 1
    }
}

impl EntryList {
    pub fn new() -> Self {
        Self::default()
    }

    /// The entry for `date`, or `Entry(date, UNKNOWN)` if none was added.
    pub fn get(&self, date: LocalDate) -> Entry {
        self.entries
            .get(&date)
            .cloned()
            .unwrap_or_else(|| Entry::new(date, Entry::UNKNOWN))
    }

    /// The value for `date` (`get(date).value` without cloning the notes).
    pub fn get_value(&self, date: LocalDate) -> i32 {
        self.entries.get(&date).map_or(Entry::UNKNOWN, |e| e.value)
    }

    /// One entry per day in `[from, to]`, **newest first**. Empty if `from > to`.
    pub fn get_by_interval(&self, from: LocalDate, to: LocalDate) -> Vec<Entry> {
        if from.is_newer_than(to) {
            return Vec::new();
        }
        (from.0..=to.0)
            .rev()
            .map(|d| self.get(LocalDate(d)))
            .collect()
    }

    /// Adds `entry`, replacing any entry on the same date.
    pub fn add(&mut self, entry: Entry) {
        self.entries.insert(entry.date, entry);
    }

    /// All stored entries (including UNKNOWN placeholders), **newest first**.
    pub fn get_known(&self) -> Vec<Entry> {
        self.entries.values().rev().cloned().collect()
    }

    /// The oldest stored entry: upstream `getKnown().lastOrNull()`.
    pub fn oldest(&self) -> Option<&Entry> {
        self.entries.values().next()
    }

    /// The newest stored entry: upstream `getKnown().firstOrNull()`.
    pub fn newest(&self) -> Option<&Entry> {
        self.entries.values().next_back()
    }

    pub fn clear(&mut self) {
        self.entries.clear();
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Upstream `recomputeFrom`: replaces all entries in this list by entries
    /// computed from `original_entries`.
    ///
    /// Boolean habits get additional YES_AUTO entries according to the
    /// frequency. Numerical habits copy every entry and are densified: every
    /// day from the oldest entry to today gets an entry, with UNKNOWN
    /// placeholders for days without data.
    pub fn recompute_from(
        &mut self,
        original_entries: &EntryList,
        frequency: Frequency,
        is_numerical: bool,
        clock: Clock,
    ) {
        self.clear();
        let original = original_entries.get_known();
        if is_numerical {
            for entry in &original {
                self.add(entry.clone());
            }
            self.densify_with_unknown_placeholders(&original, clock.today);
        } else {
            let mut intervals = Self::build_intervals(frequency, &original);
            Self::snap_intervals_together(&mut intervals);
            let computed = Self::build_entries_from_interval(&original, &intervals);
            for entry in computed {
                if entry.value != Entry::UNKNOWN || !entry.notes.is_empty() {
                    self.add(entry);
                }
            }
        }
    }

    fn densify_with_unknown_placeholders(&mut self, original: &[Entry], today: LocalDate) {
        let Some(oldest) = original.last().map(|e| e.date) else {
            return;
        };
        let existing: HashSet<LocalDate> = original.iter().map(|e| e.date).collect();
        let mut current = today;
        while current >= oldest {
            if !existing.contains(&current) {
                self.add(Entry::new(current, Entry::UNKNOWN));
            }
            current = current.minus(1);
        }
    }

    /// Upstream `recomputeCompletion`: recomputes the `completed` flag of
    /// every entry from the habit's frequency and target.
    ///
    /// Boolean entries are completed unless NO or UNKNOWN. Numerical
    /// completion is per period (day, week or month by denominator): the sum
    /// of the clamped values in the period is compared with the period target,
    /// reduced by the number of skipped days. If today's period has no entries
    /// and the target is met (AT_MOST, or a zero target), a completed UNKNOWN
    /// entry is added for today.
    pub fn recompute_completion(
        &mut self,
        frequency: Frequency,
        is_numerical: bool,
        target_type: TargetType,
        target_value: f64,
        clock: Clock,
    ) {
        if !is_numerical {
            for entry in self.entries.values_mut() {
                entry.completed = entry.value != Entry::NO && entry.value != Entry::UNKNOWN;
            }
            return;
        }

        let first_weekday = clock.first_weekday;
        let period_target = PeriodTarget::new(frequency, target_type, target_value);

        let mut periods: BTreeMap<LocalDate, Vec<Entry>> = BTreeMap::new();
        for entry in self.entries.values().rev() {
            periods
                .entry(period_start(entry.date, first_weekday, frequency))
                .or_default()
                .push(entry.clone());
        }
        let today = clock.today;
        periods
            .entry(period_start(today, first_weekday, frequency))
            .or_default();

        for entries in periods.into_values() {
            let met = period_target.met(entries.iter());
            if entries.is_empty() && met {
                self.add(Entry::full(today, Entry::UNKNOWN, "", true));
            } else {
                for entry in entries {
                    if entry.completed != met {
                        self.add(Entry {
                            completed: met,
                            ..entry
                        });
                    }
                }
            }
        }
    }

    /// For a numerical habit whose original entries are `self`: whether
    /// [`EntryList::recompute_from`] then [`EntryList::recompute_completion`]
    /// would mark `clock.today` completed — `recompute(..).is_completed_on(
    /// clock.today)` — reading only the stored entries of today's period.
    ///
    /// Densifying adds UNKNOWN placeholders, which add nothing to a period's
    /// sum or skipped days; it only decides whether today has an entry at
    /// all: one is stored, or today is not older than the oldest entry.
    /// Without one, today is completed only when its period is empty and met.
    pub fn numerical_completed_today(
        &self,
        frequency: Frequency,
        target_type: TargetType,
        target_value: f64,
        clock: Clock,
    ) -> bool {
        let today = clock.today;
        let start = period_start(today, clock.first_weekday, frequency);
        let period = || {
            self.entries
                .range(start..)
                .map(|(_, e)| e)
                .take_while(|e| period_start(e.date, clock.first_weekday, frequency) == start)
        };
        let met = PeriodTarget::new(frequency, target_type, target_value).met(period());
        let has_entry_today =
            self.entries.contains_key(&today) || self.oldest().is_some_and(|e| e.date <= today);
        if has_entry_today {
            met
        } else {
            met && period().next().is_none()
        }
    }

    /// Upstream `computeWeekdayFrequency`: per month (keyed by its first day),
    /// the number of YES_MANUAL entries on each weekday — or, for numerical
    /// habits, the sum of the raw values (UNKNOWN and SKIP included, as
    /// upstream does). Index 0 is Saturday, as in `WeekdayList`. Months
    /// without any stored entry are absent.
    pub fn compute_weekday_frequency(&self, is_numerical: bool) -> BTreeMap<LocalDate, [i32; 7]> {
        let mut map: BTreeMap<LocalDate, [i32; 7]> = BTreeMap::new();
        for entry in self.entries.values().rev() {
            let weekday = ((entry.date.day_of_week().days_since_sunday() + 1) % 7) as usize;
            let list = map.entry(entry.date.start_of_month()).or_insert([0; 7]);
            if is_numerical {
                list[weekday] = list[weekday].wrapping_add(entry.value);
            } else if entry.value == Entry::YES_MANUAL {
                list[weekday] += 1;
            }
        }
        map
    }

    /// Upstream `buildEntriesFromInterval`: converts intervals into entries.
    /// Days outside every interval are UNKNOWN, days inside an interval but
    /// absent from `original` are YES_AUTO, and `original` entries are copied
    /// over — except that inside an interval only SKIP and YES_MANUAL survive
    /// (anything else, including an explicit NO, becomes YES_AUTO). Notes are
    /// always kept.
    ///
    /// `original` and `intervals` are newest first; so is the result.
    pub fn build_entries_from_interval(original: &[Entry], intervals: &[Interval]) -> Vec<Entry> {
        let Some(first) = original.first() else {
            return Vec::new();
        };
        let mut from = first.date;
        let mut to = first.date;
        for e in original {
            if e.date < from {
                from = e.date;
            }
            if e.date > to {
                to = e.date;
            }
        }
        for interval in intervals {
            if interval.begin < from {
                from = interval.begin;
            }
            if interval.end > to {
                to = interval.end;
            }
        }

        let mut result: Vec<Entry> = (from.0..=to.0)
            .rev()
            .map(|d| Entry::new(LocalDate(d), Entry::UNKNOWN))
            .collect();
        let offset = |date: LocalDate| date.days_until(to) as usize;

        for interval in intervals {
            let mut current = interval.end;
            while current >= interval.begin {
                result[offset(current)] = Entry::new(current, Entry::YES_AUTO);
                current = current.minus(1);
            }
        }

        for entry in original {
            let i = offset(entry.date);
            let value = if result[i].value == Entry::UNKNOWN
                || entry.value == Entry::SKIP
                || entry.value == Entry::YES_MANUAL
            {
                entry.value
            } else {
                Entry::YES_AUTO
            };
            result[i] = Entry::with_notes(entry.date, value, entry.notes.clone());
        }
        result
    }

    /// Upstream `snapIntervalsTogether`: starting from the second newest
    /// interval, slides each interval back into the past so that gaps are
    /// eliminated and streaks are maximised. `intervals` is newest first.
    pub fn snap_intervals_together(intervals: &mut [Interval]) {
        for i in 1..intervals.len() {
            let curr = intervals[i];
            let next = intervals[i - 1];
            let gap_next_to_current = next.begin.days_until(curr.end);
            let gap_center_to_end = curr.center.days_until(curr.end);
            if gap_next_to_current >= 0 {
                let shift = gap_center_to_end.min(gap_next_to_current + 1);
                intervals[i] =
                    Interval::new(curr.begin.minus(shift), curr.center, curr.end.minus(shift));
            }
        }
    }

    /// Upstream `buildIntervals`: one interval for every `numerator`
    /// consecutive YES_MANUAL entries that fit within `denominator` days
    /// (a calendar month for denominators 30 and 31). `entries` is newest
    /// first; so is the result.
    ///
    /// Upstream throws for a numerator below 1; this returns no intervals
    /// (see `docs/deviations.md`).
    pub fn build_intervals(freq: Frequency, entries: &[Entry]) -> Vec<Interval> {
        let filtered: Vec<&Entry> = entries
            .iter()
            .filter(|e| e.value == Entry::YES_MANUAL)
            .collect();
        let num = freq.numerator;
        let den = freq.denominator;
        let mut intervals = Vec::new();
        if num < 1 {
            return intervals;
        }
        let num = num as usize;
        for i in (num - 1)..filtered.len() {
            let begin = filtered[i].date;
            let center = filtered[i + 1 - num].date;
            let mut size = den;
            if den == 30 || den == 31 {
                size = if begin.day() == begin.month_length() {
                    begin.plus(1).month_length()
                } else {
                    begin.month_length()
                };
            }
            if begin.days_until(center) < size {
                intervals.push(Interval::new(begin, center, begin.plus(size - 1)));
            }
        }
        intervals
    }
}

impl FromIterator<Entry> for EntryList {
    fn from_iter<I: IntoIterator<Item = Entry>>(iter: I) -> Self {
        let mut list = EntryList::new();
        for e in iter {
            list.add(e);
        }
        list
    }
}

/// The per-period target of upstream `recomputeCompletion` for a numerical
/// habit: the frequency's target spread over a day, week or month.
#[derive(Clone, Copy)]
struct PeriodTarget {
    daily_target: f64,
    base_target: f64,
    target_type: TargetType,
}

impl PeriodTarget {
    fn new(frequency: Frequency, target_type: TargetType, target_value: f64) -> Self {
        let denominator = frequency.denominator;
        let period_length = if denominator <= 1 {
            1
        } else if denominator <= 7 {
            7
        } else {
            30
        };
        let daily_target = target_value / denominator as f64;
        let base_target = if denominator == period_length {
            target_value
        } else {
            daily_target * period_length as f64
        };
        PeriodTarget {
            daily_target,
            base_target,
            target_type,
        }
    }

    /// Whether a period holding `entries` meets its target: the sum of the
    /// clamped values against the target reduced by the skipped days.
    fn met<'a>(self, entries: impl Iterator<Item = &'a Entry> + Clone) -> bool {
        // Kotlin `sumOf { Int }` is an Int sum: it wraps on overflow.
        let period_sum = entries
            .clone()
            .fold(0i32, |acc, e| acc.wrapping_add(clamped_value(e)));
        let skipped_days = entries.filter(|e| e.value == Entry::SKIP).count() as i32;
        let target = jvm::max(
            0.0,
            self.base_target - self.daily_target * skipped_days as f64,
        );
        match self.target_type {
            TargetType::AtLeast => period_sum as f64 / 1000.0 >= target,
            TargetType::AtMost => period_sum as f64 / 1000.0 <= target,
        }
    }
}

fn period_start(date: LocalDate, first_weekday: DayOfWeek, frequency: Frequency) -> LocalDate {
    if frequency.denominator <= 1 {
        date
    } else if frequency.denominator <= 7 {
        date.start_of_week(first_weekday)
    } else {
        date.start_of_month()
    }
}

fn clamped_value(entry: &Entry) -> i32 {
    if entry.value == Entry::SKIP {
        0
    } else {
        entry.value.max(0)
    }
}

/// Upstream `List<Entry>.groupedSum`: truncates each entry's date to
/// `truncate_field`, groups by it and sums the values, newest group first.
///
/// Numerical values are clamped at zero and SKIP counts as zero; for boolean
/// habits YES_MANUAL counts as 1000 and everything else as zero. Groups with
/// no entries are absent. `first_weekday` only matters for weeks (upstream's
/// default argument is Saturday).
pub fn grouped_sum(
    entries: &[Entry],
    truncate_field: TruncateField,
    first_weekday: DayOfWeek,
    is_numerical: bool,
) -> Vec<Entry> {
    group_and_sum(entries, truncate_field, first_weekday, |value| {
        if is_numerical {
            if value == Entry::SKIP {
                0
            } else {
                value.max(0)
            }
        } else if value == Entry::YES_MANUAL {
            1000
        } else {
            0
        }
    })
}

/// Upstream `List<Entry>.countSkippedDays`: the number of SKIP entries per
/// truncated period, newest first.
pub fn count_skipped_days(
    entries: &[Entry],
    truncate_field: TruncateField,
    first_weekday: DayOfWeek,
) -> Vec<Entry> {
    group_and_sum(entries, truncate_field, first_weekday, |value| {
        i32::from(value == Entry::SKIP)
    })
}

fn group_and_sum(
    entries: &[Entry],
    truncate_field: TruncateField,
    first_weekday: DayOfWeek,
    map: impl Fn(i32) -> i32,
) -> Vec<Entry> {
    let mut groups: BTreeMap<LocalDate, i32> = BTreeMap::new();
    for entry in entries {
        let key = entry.date.truncate(truncate_field, first_weekday);
        let sum = groups.entry(key).or_insert(0);
        *sum = sum.wrapping_add(map(entry.value));
    }
    groups
        .into_iter()
        .rev()
        .map(|(date, sum)| Entry::new(date, sum))
        .collect()
}
