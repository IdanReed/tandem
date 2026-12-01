//! Upstream `Habit.recompute()`: everything derived from a habit's definition
//! and its original entries. Derived data is never stored or synced.

use serde::{Deserialize, Serialize};

use crate::entries::EntryList;
use crate::models::{Entry, Habit};
use crate::time::{DayOfWeek, LocalDate};
use crate::{score, streak};

/// The day context upstream reads from globals (`getToday`, `getFirstWeekday`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Clock {
    pub today: LocalDate,
    pub first_weekday: DayOfWeek,
}

impl Clock {
    pub fn new(today: LocalDate, first_weekday: DayOfWeek) -> Self {
        Clock {
            today,
            first_weekday,
        }
    }
}

/// One computed score (upstream `Score`).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Score {
    pub date: LocalDate,
    pub value: f64,
}

/// A run of consecutive completed days, both ends inclusive (upstream `Streak`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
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

impl ComputedHabit {
    /// Upstream `habit.scores[date]`: zero outside the computed range.
    pub fn score(&self, date: LocalDate) -> Score {
        score::score_at(&self.scores, date)
    }

    /// Upstream `habit.scores[date].value`: 0.0 for days without a score.
    /// O(1) for days in the computed range.
    pub fn score_on(&self, date: LocalDate) -> f64 {
        self.score(date).value
    }

    /// Upstream `habit.scores.getByInterval(from, to)`, newest first.
    pub fn scores_by_interval(&self, from: LocalDate, to: LocalDate) -> Vec<Score> {
        score::scores_by_interval(&self.scores, from, to)
    }

    /// Upstream `habit.streaks.getBest(limit)`.
    pub fn best_streaks(&self, limit: usize) -> Vec<Streak> {
        streak::best_streaks(&self.streaks, limit)
    }

    /// Upstream `Habit.isCompletedOn(date)`.
    pub fn is_completed_on(&self, date: LocalDate) -> bool {
        self.computed_entries.get(date).completed
    }

    /// Upstream `Habit.isCompletedToday()`.
    pub fn is_completed_today(&self, clock: Clock) -> bool {
        self.is_completed_on(clock.today)
    }

    /// Upstream `Habit.isEnteredToday()`: today's computed value is not UNKNOWN.
    pub fn is_entered_today(&self, clock: Clock) -> bool {
        self.computed_entries.get_value(clock.today) != Entry::UNKNOWN
    }
}

/// Upstream `Habit.recompute()`: computed entries, completion, then scores
/// and streaks from the oldest computed entry to today + 30.
pub fn recompute(habit: &Habit, original_entries: &EntryList, clock: Clock) -> ComputedHabit {
    let is_numerical = habit.is_numerical();
    let mut computed_entries = EntryList::new();
    computed_entries.recompute_from(original_entries, habit.frequency, is_numerical, clock);
    computed_entries.recompute_completion(
        habit.frequency,
        is_numerical,
        habit.target_type,
        habit.target_value,
        clock,
    );

    let today = clock.today;
    let to = today.plus(30);
    let mut from = computed_entries.oldest().map_or(today, |e| e.date);
    if from.is_newer_than(to) {
        from = to;
    }

    let scores = score::compute_scores(
        habit.frequency,
        is_numerical,
        habit.target_type,
        habit.target_value,
        &computed_entries,
        from,
        to,
    );
    let streaks = streak::compute_streaks(&computed_entries, from, to, today);
    ComputedHabit {
        computed_entries,
        scores,
        streaks,
    }
}
