//! Port of `uhabits-core/src/commonTest/.../core/models/StreakListTest.kt`.

use habits_domain::testing::{FixtureHabit, HabitFixtures};
use habits_domain::{Entry, Frequency, LocalDate, TargetType};

struct T {
    fixtures: HabitFixtures,
    habit: FixtureHabit,
    today: LocalDate,
}

fn set_up() -> T {
    let mut fixtures = HabitFixtures::default();
    let mut habit = fixtures.create_long_habit();
    habit.habit.frequency = Frequency::DAILY;
    habit.recompute();
    let today = fixtures.clock.today;
    T {
        fixtures,
        habit,
        today,
    }
}

#[test]
fn test_get_best() {
    let t = set_up();
    let streaks = &t.habit.computed;
    let mut best = streaks.best_streaks(4);
    assert_eq!(4, best.len());
    assert_eq!(4, best[0].length());
    assert_eq!(3, best[1].length());
    assert_eq!(5, best[2].length());
    assert_eq!(6, best[3].length());
    best = streaks.best_streaks(2);
    assert_eq!(2, best.len());
    assert_eq!(5, best[0].length());
    assert_eq!(6, best[1].length());
}

#[test]
fn test_get_best_with_unknowns() {
    let mut t = set_up();
    t.habit.original_entries.clear();
    t.habit
        .original_entries
        .add(Entry::new(t.today, Entry::YES_MANUAL));
    t.habit
        .original_entries
        .add(Entry::new(t.today.minus(5), Entry::NO));
    t.habit.recompute();
    let best = t.habit.computed.best_streaks(5);
    assert_eq!(1, best.len());
    assert_eq!(1, best[0].length());
}

#[test]
fn test_get_best_skip_does_not_break_numerical_at_least_streak() {
    let mut t = set_up();
    t.habit = t.fixtures.create_empty_numerical_habit(TargetType::AtLeast);
    let entries = &mut t.habit.original_entries;
    entries.add(Entry::new(t.today, 2000));
    entries.add(Entry::new(t.today.minus(1), Entry::SKIP));
    entries.add(Entry::new(t.today.minus(2), 2000));
    t.habit.recompute();
    let best = t.habit.computed.best_streaks(10);
    assert_eq!(1, best.len());
    assert_eq!(3, best[0].length());
}
