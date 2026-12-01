//! Upstream `Habit.recompute()`: everything derived from a habit's definition
//! and its original entries. Derived data is never stored or synced.

use crate::entries::EntryList;
use crate::models::Habit;
use crate::time::{DayOfWeek, LocalDate};

/// The day context upstream reads from globals (`getToday`, `getFirstWeekday`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Clock {
    pub today: LocalDate,
    pub first_weekday: DayOfWeek,
}

/// One computed score (upstream `Score`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Score {
    pub date: LocalDate,
    pub value: f64,
}

/// A run of consecutive completed days, both ends inclusive (upstream `Streak`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Streak {
    pub start: LocalDate,
    pub end: LocalDate,
}

impl Streak {
    pub fn length(self) -> i32 {
        self.start.days_until(self.end) + 1
    }
}

/// Upstream's `computedEntries`, `scores` and `streaks` for one habit.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ComputedHabit {
    pub computed_entries: EntryList,
    /// Newest first, covering upstream's full `recompute` range (to today + 30).
    pub scores: Vec<Score>,
    /// As upstream `StreakList` stores them.
    pub streaks: Vec<Streak>,
}

/// Upstream `Habit.recompute()`. Implemented by the M1 algorithm track.
pub fn recompute(habit: &Habit, original_entries: &EntryList, clock: Clock) -> ComputedHabit {
    let _ = (habit, original_entries, clock);
    todo!("M1 algorithm track: port Habit.recompute()")
}
