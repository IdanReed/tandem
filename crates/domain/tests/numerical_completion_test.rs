//! `EntryList::numerical_completed_today` (the reminder schedule's shortcut,
//! M4 perf) must agree with a full `recompute(..).is_completed_on(today)` on
//! every input: random entry sets with SKIPs, explicit UNKNOWN rows, future
//! entries, empty periods and zero targets, for every period length and
//! first weekday; and on the M4 dataset around its last day.

mod dataset;

use dataset::Rng;
use habits_domain::{
    Clock, DayOfWeek, Entry, EntryList, Frequency, Habit, HabitType, LocalDate, TargetType,
    recompute,
};

fn full(habit: &Habit, entries: &EntryList, clock: Clock) -> bool {
    recompute(habit, entries, clock).is_completed_on(clock.today)
}

fn fast(habit: &Habit, entries: &EntryList, clock: Clock) -> bool {
    entries.numerical_completed_today(
        habit.frequency,
        habit.target_type,
        habit.target_value,
        clock,
    )
}

fn random_habit(rng: &mut Rng) -> Habit {
    let mut habit = Habit::new("0".repeat(32));
    habit.habit_type = HabitType::Numerical;
    let den = [1, 1, 2, 5, 7, 7, 10, 14, 30, 31][rng.below(10) as usize];
    let num = 1 + rng.below(3) as i32;
    habit.frequency = Frequency::new(num, den);
    habit.target_type = if rng.chance(0.5) {
        TargetType::AtLeast
    } else {
        TargetType::AtMost
    };
    habit.target_value = [0.0, 0.5, 1.0, 2.5, 10.0, 100.0][rng.below(6) as usize];
    habit
}

fn random_entries(rng: &mut Rng, around: LocalDate) -> EntryList {
    let span = [0, 1, 3, 10, 40, 120][rng.below(6) as usize];
    let density = [0.05, 0.3, 0.8, 1.0][rng.below(4) as usize];
    let start = around.minus(rng.below(span as u64 + 1) as i32);
    let mut list = EntryList::new();
    for d in 0..=span {
        if !rng.chance(density) {
            continue;
        }
        let value = match rng.below(10) {
            0 => Entry::SKIP,
            1 => Entry::UNKNOWN,
            2 => 0,
            3 => i32::MAX - rng.below(1000) as i32,
            _ => rng.below(5000) as i32,
        };
        list.add(Entry::new(start.plus(d), value));
    }
    list
}

#[test]
fn agrees_with_recompute_on_random_inputs() {
    let mut rng = Rng::new(0x00c0_ffee);
    let base = LocalDate::from_ymd(2026, 12, 1);
    for case in 0..20_000 {
        let habit = random_habit(&mut rng);
        let entries = random_entries(&mut rng, base);
        let today = base.plus(rng.below(80) as i32 - 40);
        let first_weekday = DayOfWeek::from_days_since_sunday(rng.below(7) as i32);
        let clock = Clock::new(today, first_weekday);
        assert_eq!(
            fast(&habit, &entries, clock),
            full(&habit, &entries, clock),
            "case {case}: {:?} {:?} {} today {today} ({first_weekday:?}), entries {:?}",
            habit.frequency,
            habit.target_type,
            habit.target_value,
            entries.get_known()
        );
    }
}

#[test]
fn agrees_with_recompute_on_the_dataset() {
    let last = LocalDate::from_ymd(2026, 12, 1);
    for (habit, entries) in dataset::habits(last) {
        if !habit.is_numerical() {
            continue;
        }
        let entries: EntryList = entries.into_iter().collect();
        for offset in -40..=16 {
            for first_weekday in [DayOfWeek::Sunday, DayOfWeek::Monday, DayOfWeek::Saturday] {
                let clock = Clock::new(last.plus(offset), first_weekday);
                assert_eq!(
                    fast(&habit, &entries, clock),
                    full(&habit, &entries, clock),
                    "{} on {}",
                    habit.name,
                    clock.today
                );
            }
        }
    }
}

#[test]
fn empty_and_future_only_entries() {
    let today = LocalDate::from_ymd(2026, 12, 1);
    let clock = Clock::new(today, DayOfWeek::Sunday);
    let mut habit = Habit::new("0".repeat(32));
    habit.habit_type = HabitType::Numerical;
    for (target_type, target) in [
        (TargetType::AtLeast, 0.0),
        (TargetType::AtLeast, 5.0),
        (TargetType::AtMost, 0.0),
        (TargetType::AtMost, 5.0),
    ] {
        habit.target_type = target_type;
        habit.target_value = target;
        for den in [1, 7, 30] {
            habit.frequency = Frequency::new(1, den);
            let none = EntryList::new();
            assert_eq!(fast(&habit, &none, clock), full(&habit, &none, clock));
            // Only an entry after today, in and out of today's period.
            for later in [1, 3, 40] {
                let future: EntryList = [Entry::new(today.plus(later), 8000)].into_iter().collect();
                assert_eq!(
                    fast(&habit, &future, clock),
                    full(&habit, &future, clock),
                    "{target_type:?} {target} 1/{den}, entry {later} days ahead"
                );
            }
        }
    }
}
