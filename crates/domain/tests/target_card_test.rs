//! `cards::target` reads only the days of the periods holding today (M4
//! perf). It must equal upstream's `TargetCardPresenter.buildState`, which
//! groups every day from the oldest entry: `upstream_target` below is the
//! implementation before that change, verbatim. Compared on the M4 dataset
//! around year, quarter, month and week boundaries for every first weekday,
//! and on random histories (the oracle also checks it against the JVM).

mod dataset;

use dataset::Rng;
use habits_domain::cards::{self, TargetCard};
use habits_domain::{
    Clock, ComputedHabit, DayOfWeek, Entry, EntryList, Frequency, Habit, HabitType, LocalDate,
    TargetType, TruncateField, count_skipped_days, grouped_sum, jvm, recompute,
};

fn upstream_target(habit: &Habit, computed: &ComputedHabit, clock: Clock) -> TargetCard {
    let today = clock.today;
    let first_weekday = clock.first_weekday;
    // Upstream's default `firstWeekday` argument (only used for weeks).
    let default_weekday = DayOfWeek::Saturday;
    let is_numerical = habit.is_numerical();
    let oldest = computed.computed_entries.oldest().map_or(today, |e| e.date);
    let entries = computed.computed_entries.get_by_interval(oldest, today);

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

fn days_to_check() -> Vec<LocalDate> {
    let mut days = Vec::new();
    for year in [2025, 2026] {
        for month in 1..=12 {
            let first = LocalDate::from_ymd(year, month, 1);
            for d in [-1, 0, 1, 6] {
                days.push(first.plus(d));
            }
        }
    }
    days
}

#[test]
fn equals_upstream_on_the_dataset() {
    let last = LocalDate::from_ymd(2026, 12, 1);
    let habits = dataset::habits(last);
    for (habit, entries) in habits.iter().filter(|(h, _)| h.is_numerical()) {
        let original: EntryList = entries.iter().cloned().collect();
        for today in days_to_check() {
            for first_weekday in DayOfWeek::ALL {
                let clock = Clock::new(today, first_weekday);
                let computed = recompute(habit, &original, clock);
                assert_eq!(
                    cards::target(habit, &computed, clock),
                    upstream_target(habit, &computed, clock),
                    "{} on {today} ({first_weekday:?})",
                    habit.name
                );
            }
        }
    }
}

#[test]
fn equals_upstream_on_random_histories() {
    let mut rng = Rng::new(0x007a_59e7);
    let base = LocalDate::from_ymd(2026, 1, 1);
    for case in 0..3_000 {
        let mut habit = Habit::new("0".repeat(32));
        habit.habit_type = if rng.chance(0.8) {
            HabitType::Numerical
        } else {
            HabitType::YesNo
        };
        habit.frequency = Frequency::new(1, [1, 7, 30][rng.below(3) as usize]);
        habit.target_type = if rng.chance(0.5) {
            TargetType::AtLeast
        } else {
            TargetType::AtMost
        };
        habit.target_value = rng.below(50) as f64;
        let today = base.plus(rng.below(400) as i32 - 200);
        let span = [5, 40, 200, 800][rng.below(4) as usize];
        let mut original = EntryList::new();
        for d in 0..span {
            if rng.chance(0.6) {
                let value = match rng.below(8) {
                    0 => Entry::SKIP,
                    1 => Entry::UNKNOWN,
                    2 => Entry::YES_MANUAL,
                    _ => rng.below(9000) as i32,
                };
                original.add(Entry::new(today.plus(10).minus(d), value));
            }
        }
        let clock = Clock::new(
            today,
            DayOfWeek::from_days_since_sunday(rng.below(7) as i32),
        );
        let computed: ComputedHabit = recompute(&habit, &original, clock);
        assert_eq!(
            cards::target(&habit, &computed, clock),
            upstream_target(&habit, &computed, clock),
            "case {case}"
        );
    }
}
