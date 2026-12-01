//! Port of `Streak` and `StreakList` (models/Streak.kt, models/StreakList.kt).

use std::cmp::Ordering;

use crate::entries::EntryList;
use crate::habit::Streak;
use crate::time::LocalDate;

impl Streak {
    pub fn new(start: LocalDate, end: LocalDate) -> Self {
        Streak { start, end }
    }

    /// Upstream `compareLonger`: by length, then by end date.
    pub fn compare_longer(self, other: Streak) -> Ordering {
        if self.length() != other.length() {
            self.length().cmp(&other.length())
        } else {
            self.compare_newer(other)
        }
    }

    /// Upstream `compareNewer`: by end date.
    pub fn compare_newer(self, other: Streak) -> Ordering {
        self.end.cmp(&other.end)
    }
}

/// Upstream `StreakList.recompute`: runs of consecutive completed days in
/// `[from, to]`, ignoring days after `today`, **newest first**.
pub fn compute_streaks(
    computed_entries: &EntryList,
    from: LocalDate,
    to: LocalDate,
    today: LocalDate,
) -> Vec<Streak> {
    let dates: Vec<LocalDate> = computed_entries
        .get_by_interval(from, to)
        .into_iter()
        .filter(|e| !e.date.is_newer_than(today) && e.completed)
        .map(|e| e.date)
        .collect();

    let mut list = Vec::new();
    let Some(&first) = dates.first() else {
        return list;
    };
    let mut begin = first;
    let mut end = first;
    for &current in &dates[1..] {
        if current == begin.minus(1) {
            begin = current;
        } else {
            list.push(Streak::new(begin, end));
            begin = current;
            end = current;
        }
    }
    list.push(Streak::new(begin, end));
    list
}

/// Upstream `StreakList.getBest`: the `limit` longest streaks (newer wins
/// ties), ordered newest first.
pub fn best_streaks(streaks: &[Streak], limit: usize) -> Vec<Streak> {
    let mut list = streaks.to_vec();
    list.sort_by(|s1, s2| s2.compare_longer(*s1));
    list.truncate(limit);
    list.sort_by(|s1, s2| s2.compare_newer(*s1));
    list
}
