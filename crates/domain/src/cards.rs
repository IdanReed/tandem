//! Pure data behind the habit detail screen's cards, ported from the
//! presenters in `core/ui/screens/habits/show/views/*.kt` and
//! `ShowHabitPresenter.buildState`, plus `toShortString` from
//! `core/ui/views/NumberButton.kt`.
//!
//! Each `*Card` struct holds what upstream's `*CardState` holds, minus the
//! theme. Colours stay palette indices; resolving them is the shell's job.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::entries::{EntryList, count_skipped_days, grouped_sum};
use crate::habit::{Clock, ComputedHabit, Score, Streak};
use crate::jvm;
use crate::models::{Entry, Frequency, Habit, PaletteColor, Reminder, TargetType};
use crate::time::{DayOfWeek, LocalDate, TruncateField};

/// Upstream `SubtitleCardState`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SubtitleCard {
    pub color: PaletteColor,
    pub frequency: Frequency,
    pub is_numerical: bool,
    pub question: String,
    pub reminder: Option<Reminder>,
    pub target_value: f64,
    pub target_type: TargetType,
    pub unit: String,
    pub category: String,
}

/// Upstream `SubtitleCardPresenter.buildState`.
pub fn subtitle(habit: &Habit) -> SubtitleCard {
    SubtitleCard {
        color: habit.color,
        frequency: habit.frequency,
        is_numerical: habit.is_numerical(),
        question: habit.question.clone(),
        reminder: habit.reminder,
        target_value: habit.target_value,
        target_type: habit.target_type,
        unit: habit.unit.clone(),
        category: habit.category.clone(),
    }
}

/// Upstream `OverviewCardState`. Upstream converts the scores to `Float`
/// before subtracting, so the diffs are `f32` arithmetic.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OverviewCard {
    pub color: PaletteColor,
    pub score_month_diff: f32,
    pub score_year_diff: f32,
    pub score_today: f32,
    /// Number of YES_MANUAL original entries.
    pub total_count: i64,
}

/// Upstream `OverviewCardPresenter.buildState`.
pub fn overview(
    habit: &Habit,
    original_entries: &EntryList,
    computed: &ComputedHabit,
    today: LocalDate,
) -> OverviewCard {
    let last_month = today.minus(30);
    let last_year = today.minus(365);
    let score_today = computed.score(today).value as f32;
    let score_last_month = computed.score(last_month).value as f32;
    let score_last_year = computed.score(last_year).value as f32;
    let total_count = original_entries
        .get_known()
        .iter()
        .filter(|e| e.value == Entry::YES_MANUAL)
        .count() as i64;
    OverviewCard {
        color: habit.color,
        score_today,
        score_month_diff: score_today - score_last_month,
        score_year_diff: score_today - score_last_year,
        total_count,
    }
}

/// Upstream `NotesCardState`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NotesCard {
    pub description: String,
}

/// Upstream `NotesCardPresenter.buildState`.
pub fn notes(habit: &Habit) -> NotesCard {
    NotesCard {
        description: habit.description.clone(),
    }
}

/// Upstream `TargetCardState`: parallel lists, one element per period shown
/// (today, this week, this month, this quarter, this year — the shorter ones
/// only when the frequency's denominator allows them).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TargetCard {
    pub color: PaletteColor,
    /// Amount done in each period (×1 000 removed).
    pub values: Vec<f64>,
    /// Target for each period, reduced by its skipped days.
    pub targets: Vec<f64>,
    /// Nominal period length in days: 1, 7, 30, 91 or 365.
    pub intervals: Vec<i32>,
}

/// Upstream `TargetCardPresenter.buildState`.
pub fn target(habit: &Habit, computed: &ComputedHabit, clock: Clock) -> TargetCard {
    let today = clock.today;
    let first_weekday = clock.first_weekday;
    // Upstream's default `firstWeekday` argument (only used for weeks).
    let default_weekday = DayOfWeek::Saturday;
    let is_numerical = habit.is_numerical();
    let oldest = computed.computed_entries.oldest().map_or(today, |e| e.date);
    // Upstream groups every day from the oldest entry, then reads only the
    // newest group of each grouping: the period holding today. The longest
    // of those starts at this year's first day, or at this week's when the
    // week began last year; days before it can't change any of the sums.
    let from = oldest.max(
        today
            .start_of_year()
            .min(today.start_of_week(first_weekday)),
    );
    let entries = computed.computed_entries.get_by_interval(from, today);

    let first_value = |field: TruncateField, weekday: DayOfWeek| -> i32 {
        grouped_sum(&entries, field, weekday, is_numerical)
            .first()
            .map_or(0, |e| e.value)
    };
    let first_skipped = |field: TruncateField, weekday: DayOfWeek| -> i32 {
        count_skipped_days(&entries, field, weekday)
            .first()
            .map_or(0, |e| e.value)
    };

    let value_today = first_value(TruncateField::Day, default_weekday);
    let skipped_day_today = first_skipped(TruncateField::Day, default_weekday);
    let value_this_week = first_value(TruncateField::WeekNumber, first_weekday);
    let skipped_days_this_week = first_skipped(TruncateField::WeekNumber, first_weekday);
    let value_this_month = first_value(TruncateField::Month, default_weekday);
    let skipped_days_this_month = first_skipped(TruncateField::Month, default_weekday);
    let value_this_quarter = first_value(TruncateField::Quarter, default_weekday);
    let skipped_days_this_quarter = first_skipped(TruncateField::Quarter, default_weekday);
    let value_this_year = first_value(TruncateField::Year, default_weekday);
    let skipped_days_this_year = first_skipped(TruncateField::Year, default_weekday);

    let days_in_month = today.month_length();
    let days_in_week = 7;
    let days_in_quarter = 91;
    let days_in_year = today.year_length();
    let weeks_in_month = days_in_month / 7;
    let weeks_in_quarter = 13;
    let weeks_in_year = 52;
    let months_in_quarter = 3;
    let months_in_year = 12;

    let denominator = habit.frequency.denominator;
    let target_value = habit.target_value;
    let daily_target = target_value / denominator as f64;

    let mut target_today = daily_target;
    let mut target_this_week = match denominator {
        7 => target_value,
        _ => daily_target * days_in_week as f64,
    };
    let mut target_this_month = match denominator {
        30 => target_value,
        7 => target_value * weeks_in_month as f64,
        _ => daily_target * days_in_month as f64,
    };
    let mut target_this_quarter = match denominator {
        30 => target_value * months_in_quarter as f64,
        7 => target_value * weeks_in_quarter as f64,
        _ => daily_target * days_in_quarter as f64,
    };
    let mut target_this_year = match denominator {
        30 => target_value * months_in_year as f64,
        7 => target_value * weeks_in_year as f64,
        _ => daily_target * days_in_year as f64,
    };

    target_today = jvm::max(0.0, target_today - daily_target * skipped_day_today as f64);
    target_this_week = jvm::max(
        0.0,
        target_this_week - daily_target * skipped_days_this_week as f64,
    );
    target_this_month = jvm::max(
        0.0,
        target_this_month - daily_target * skipped_days_this_month as f64,
    );
    target_this_quarter = jvm::max(
        0.0,
        target_this_quarter - daily_target * skipped_days_this_quarter as f64,
    );
    target_this_year = jvm::max(
        0.0,
        target_this_year - daily_target * skipped_days_this_year as f64,
    );

    let mut values = Vec::new();
    let mut targets = Vec::new();
    let mut intervals = Vec::new();
    if denominator <= 1 {
        values.push(value_today as f64 / 1e3);
        targets.push(target_today);
        intervals.push(1);
    }
    if denominator <= 7 {
        values.push(value_this_week as f64 / 1e3);
        targets.push(target_this_week);
        intervals.push(7);
    }
    values.push(value_this_month as f64 / 1e3);
    values.push(value_this_quarter as f64 / 1e3);
    values.push(value_this_year as f64 / 1e3);
    targets.push(target_this_month);
    targets.push(target_this_quarter);
    targets.push(target_this_year);
    intervals.extend([30, 91, 365]);

    TargetCard {
        color: habit.color,
        values,
        targets,
        intervals,
    }
}

/// Upstream `StreakCardState`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StreakCard {
    pub color: PaletteColor,
    /// The 10 best streaks, newest first.
    pub best_streaks: Vec<Streak>,
}

/// Upstream `StreakCartPresenter.buildState`.
pub fn streaks(habit: &Habit, computed: &ComputedHabit) -> StreakCard {
    StreakCard {
        color: habit.color,
        best_streaks: computed.best_streaks(10),
    }
}

/// Upstream `ScoreCardPresenter.BUCKET_SIZES` (day, week, month, quarter,
/// year), indexed by the spinner position.
pub const SCORE_BUCKET_SIZES: [i32; 5] = [1, 7, 31, 92, 365];

/// Upstream `ScoreCardPresenter.getTruncateField`.
pub fn truncate_field_for_bucket(bucket_size: i32) -> TruncateField {
    match bucket_size {
        1 => TruncateField::Day,
        7 => TruncateField::WeekNumber,
        31 => TruncateField::Month,
        92 => TruncateField::Quarter,
        365 => TruncateField::Year,
        _ => TruncateField::Month,
    }
}

/// Upstream `ScoreCardState`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ScoreCard {
    /// Average score per bucket, newest bucket first, keyed by the bucket's
    /// first day.
    pub scores: Vec<Score>,
    pub bucket_size: i32,
    pub spinner_position: usize,
    pub color: PaletteColor,
}

/// Upstream `ScoreCardPresenter.buildState`. `spinner_position` is clamped
/// to the bucket list, as upstream's preference getter does.
pub fn score(
    habit: &Habit,
    computed: &ComputedHabit,
    clock: Clock,
    spinner_position: usize,
) -> ScoreCard {
    let spinner_position = spinner_position.min(SCORE_BUCKET_SIZES.len() - 1);
    let bucket_size = SCORE_BUCKET_SIZES[spinner_position];
    let field = truncate_field_for_bucket(bucket_size);
    let today = clock.today;
    let oldest = computed.computed_entries.oldest().map_or(today, |e| e.date);

    // groupBy + average(): each bucket sums its scores in encounter order
    // (newest first), then divides by the count.
    let mut buckets: BTreeMap<LocalDate, (f64, i32)> = BTreeMap::new();
    for s in computed.scores_by_interval(oldest, today) {
        let key = s.date.truncate(field, clock.first_weekday);
        let (sum, count) = buckets.entry(key).or_insert((0.0, 0));
        *sum += s.value;
        *count += 1;
    }
    let scores = buckets
        .into_iter()
        .rev()
        .map(|(date, (sum, count))| Score {
            date,
            value: sum / count as f64,
        })
        .collect();

    ScoreCard {
        scores,
        bucket_size,
        spinner_position,
        color: habit.color,
    }
}

/// Upstream `FrequencyCardState`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FrequencyCard {
    pub color: PaletteColor,
    pub first_weekday: DayOfWeek,
    /// See [`EntryList::compute_weekday_frequency`]: per month (first day),
    /// indexed 0 = Saturday … 6 = Friday.
    pub frequency: BTreeMap<LocalDate, [i32; 7]>,
    pub is_numerical: bool,
}

/// Upstream `FrequencyCardPresenter.buildState` (from the original entries).
pub fn frequency(
    habit: &Habit,
    original_entries: &EntryList,
    first_weekday: DayOfWeek,
) -> FrequencyCard {
    FrequencyCard {
        color: habit.color,
        first_weekday,
        frequency: original_entries.compute_weekday_frequency(habit.is_numerical()),
        is_numerical: habit.is_numerical(),
    }
}

/// Upstream `HistoryChart.Square`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum HistorySquare {
    /// Done (palette colour).
    On,
    /// Not done (low-contrast grey).
    Off,
    /// Numerical: some amount, but the period target is not met (medium grey).
    Grey,
    /// Done automatically / period target met without an amount (half colour).
    Dimmed,
    /// Skipped (half colour, hatched).
    Hatched,
}

/// Upstream `HistoryCardState`: one square per day from today back to the
/// oldest computed entry; days beyond the series use `default_square`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HistoryCard {
    pub color: PaletteColor,
    pub first_weekday: DayOfWeek,
    /// Newest (today) first.
    pub series: Vec<HistorySquare>,
    pub default_square: HistorySquare,
    /// Whether each day of `series` has notes (the dot in the corner).
    pub notes_indicators: Vec<bool>,
    pub today: LocalDate,
}

/// Upstream `HistoryCardPresenter.buildState`.
pub fn history(habit: &Habit, computed: &ComputedHabit, clock: Clock) -> HistoryCard {
    let today = clock.today;
    let oldest = computed.computed_entries.oldest().map_or(today, |e| e.date);
    let entries = computed.computed_entries.get_by_interval(oldest, today);
    let series = if habit.is_numerical() {
        entries
            .iter()
            .map(|e| {
                if e.value == Entry::SKIP {
                    HistorySquare::Hatched
                } else if e.completed && e.value > 0 {
                    HistorySquare::On
                } else if e.completed {
                    HistorySquare::Dimmed
                } else if e.value > 0 {
                    HistorySquare::Grey
                } else {
                    HistorySquare::Off
                }
            })
            .collect()
    } else {
        entries
            .iter()
            .map(|e| match e.value {
                Entry::YES_MANUAL => HistorySquare::On,
                Entry::YES_AUTO => HistorySquare::Dimmed,
                Entry::SKIP => HistorySquare::Hatched,
                _ => HistorySquare::Off,
            })
            .collect()
    };
    let notes_indicators = entries.iter().map(|e| !e.notes.is_empty()).collect();
    HistoryCard {
        color: habit.color,
        first_weekday: clock.first_weekday,
        series,
        default_square: HistorySquare::Off,
        notes_indicators,
        today,
    }
}

/// Upstream `BarCardPresenter.numericalBucketSizes`.
pub const BAR_NUMERICAL_BUCKET_SIZES: [i32; 5] = [1, 7, 31, 92, 365];
/// Upstream `BarCardPresenter.boolBucketSizes`.
pub const BAR_BOOL_BUCKET_SIZES: [i32; 4] = [7, 31, 92, 365];

/// Upstream `BarCardState`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BarCard {
    pub bool_spinner_position: usize,
    pub bucket_size: i32,
    pub color: PaletteColor,
    /// [`grouped_sum`] per bucket, newest first: values ×1 000 (a YES_MANUAL
    /// day counts as 1 000). Buckets without entries are absent.
    pub entries: Vec<Entry>,
    pub is_numerical: bool,
    pub numerical_spinner_position: usize,
}

/// Upstream `BarCardPresenter.buildState`. Spinner positions are clamped to
/// their bucket lists, as upstream's preference getters do.
pub fn bar(
    habit: &Habit,
    computed: &ComputedHabit,
    clock: Clock,
    numerical_spinner_position: usize,
    bool_spinner_position: usize,
) -> BarCard {
    let numerical_spinner_position =
        numerical_spinner_position.min(BAR_NUMERICAL_BUCKET_SIZES.len() - 1);
    let bool_spinner_position = bool_spinner_position.min(BAR_BOOL_BUCKET_SIZES.len() - 1);
    let bucket_size = if habit.is_numerical() {
        BAR_NUMERICAL_BUCKET_SIZES[numerical_spinner_position]
    } else {
        BAR_BOOL_BUCKET_SIZES[bool_spinner_position]
    };
    let today = clock.today;
    let oldest = computed.computed_entries.oldest().map_or(today, |e| e.date);
    let entries = grouped_sum(
        &computed.computed_entries.get_by_interval(oldest, today),
        truncate_field_for_bucket(bucket_size),
        clock.first_weekday,
        habit.is_numerical(),
    );
    BarCard {
        bool_spinner_position,
        bucket_size,
        color: habit.color,
        entries,
        is_numerical: habit.is_numerical(),
        numerical_spinner_position,
    }
}

/// The detail screen's spinner preferences. `Default` is upstream's
/// preference defaults (score card by week; bar card by week / by day).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardPreferences {
    pub score_spinner_position: usize,
    pub bar_bool_spinner_position: usize,
    pub bar_numerical_spinner_position: usize,
}

impl Default for CardPreferences {
    fn default() -> Self {
        CardPreferences {
            score_spinner_position: 1,
            bar_bool_spinner_position: 0,
            bar_numerical_spinner_position: 0,
        }
    }
}

/// Upstream `ShowHabitState`, without the theme.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ShowHabitCards {
    pub title: String,
    pub is_numerical: bool,
    pub color: PaletteColor,
    pub subtitle: SubtitleCard,
    pub overview: OverviewCard,
    pub notes: NotesCard,
    pub target: TargetCard,
    pub streaks: StreakCard,
    pub scores: ScoreCard,
    pub frequency: FrequencyCard,
    pub history: HistoryCard,
    pub bar: BarCard,
}

/// Upstream `ShowHabitPresenter.buildState`.
pub fn show_habit(
    habit: &Habit,
    original_entries: &EntryList,
    computed: &ComputedHabit,
    clock: Clock,
    prefs: CardPreferences,
) -> ShowHabitCards {
    ShowHabitCards {
        title: habit.name.clone(),
        is_numerical: habit.is_numerical(),
        color: habit.color,
        subtitle: subtitle(habit),
        overview: overview(habit, original_entries, computed, clock.today),
        notes: notes(habit),
        target: target(habit, computed, clock),
        streaks: streaks(habit, computed),
        scores: score(habit, computed, clock, prefs.score_spinner_position),
        frequency: frequency(habit, original_entries, clock.first_weekday),
        history: history(habit, computed, clock),
        bar: bar(
            habit,
            computed,
            clock,
            prefs.bar_numerical_spinner_position,
            prefs.bar_bool_spinner_position,
        ),
    }
}

/// Upstream `Double.toShortString()` (NumberButton.kt): the compact label of
/// list-screen number buttons and bar-chart bars, e.g. `1.5k`, `12`, `0.25`.
pub fn to_short_string(v: f64) -> String {
    let f = jvm::format_fixed;
    if v >= 1e9 {
        format!("{}G", f(v / 1e9, 1))
    } else if v >= 1e8 {
        format!("{}M", f(v / 1e6, 0))
    } else if v >= 1e6 {
        format!("{}M", f(v / 1e6, 1))
    } else if v >= 1e5 {
        format!("{}k", f(v / 1e3, 0))
    } else if v >= 1e3 {
        format!("{}k", f(v / 1e3, 1))
    } else if v >= 1e2 {
        f(v, 0)
    } else if v >= 1e1 {
        if v.round_ties_even() == v {
            f(v, 0)
        } else {
            f(v, 1)
        }
    } else if v.round_ties_even() == v {
        f(v, 0)
    } else if (v * 10.0).round_ties_even() == v * 10.0 {
        f(v, 1)
    } else {
        f(v, 2)
    }
}
