//! Port of `uhabits-core/src/commonTest/.../core/models/HabitTest.kt`.

use habits_domain::testing::HabitFixtures;
use habits_domain::{Entry, Frequency, HabitType, PaletteColor, Reminder, TargetType, WeekdayList};

#[test]
fn test_copy_attributes() {
    let mut fixtures = HabitFixtures::default();
    let mut model = fixtures.build_habit().habit;
    model.archived = true;
    model.color = PaletteColor(0);
    model.frequency = Frequency::new(10, 20);
    model.reminder = Some(Reminder {
        hour: 8,
        minute: 30,
        days: WeekdayList::from_packed(1),
    });
    let mut habit = fixtures.build_habit().habit;
    habit.copy_from(&model);
    assert_eq!(habit.archived, model.archived);
    assert_eq!(model.archived, habit.archived);
    assert_eq!(model.color, habit.color);
    assert_eq!(model.frequency, habit.frequency);
    assert_eq!(model.reminder, habit.reminder);
}

#[test]
fn test_has_reminder() {
    let mut h = HabitFixtures::default().build_habit().habit;
    assert!(!h.has_reminder());
    h.reminder = Some(Reminder {
        hour: 8,
        minute: 30,
        days: WeekdayList::EVERY_DAY,
    });
    assert!(h.has_reminder());
}

#[test]
fn test_is_completed() {
    let mut h = HabitFixtures::default().build_habit();
    let clock = h.clock;
    assert!(!h.computed.is_completed_today(clock));
    h.original_entries
        .add(Entry::new(clock.today, Entry::YES_MANUAL));
    h.recompute();
    assert!(h.computed.is_completed_today(clock));
}

#[test]
fn test_is_entered() {
    let mut h = HabitFixtures::default().build_habit();
    let clock = h.clock;
    assert!(!h.computed.is_entered_today(clock));
    h.original_entries.add(Entry::new(clock.today, Entry::NO));
    h.recompute();
    assert!(h.computed.is_entered_today(clock));
}

#[test]
fn test_is_completed_numerical() {
    let mut h = HabitFixtures::default().build_habit();
    let clock = h.clock;
    let today = clock.today;
    h.habit.habit_type = HabitType::Numerical;
    h.habit.target_type = TargetType::AtLeast;
    h.habit.target_value = 100.0;
    assert!(!h.computed.is_completed_today(clock));
    h.original_entries.add(Entry::new(today, 200_000));
    h.recompute();
    assert!(h.computed.is_completed_today(clock));
    h.original_entries.add(Entry::new(today, 100_000));
    h.recompute();
    assert!(h.computed.is_completed_today(clock));
    h.original_entries.add(Entry::new(today, 50_000));
    h.recompute();
    assert!(!h.computed.is_completed_today(clock));
    h.habit.target_type = TargetType::AtMost;
    h.original_entries.add(Entry::new(today, 200_000));
    h.recompute();
    assert!(!h.computed.is_completed_today(clock));
    h.original_entries.add(Entry::new(today, 100_000));
    h.recompute();
    assert!(h.computed.is_completed_today(clock));
    h.original_entries.add(Entry::new(today, 50_000));
    h.recompute();
    assert!(h.computed.is_completed_today(clock));
}
