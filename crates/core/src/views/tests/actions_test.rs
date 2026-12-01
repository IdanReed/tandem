//! Port of `uhabits-core/src/commonTest/.../core/ui/widgets/WidgetBehaviorTest.kt`
//! (upstream checks the `CreateRepetitionCommand` it runs and the
//! `notificationTray.cancel` call; here the returned `EntryAction` carries
//! both), plus the widget-tap test of the Android `CheckmarkWidgetTest`.

use habits_domain::testing::HabitFixtures;
use habits_domain::{Entry, LocalDate};

use crate::views::ViewPrefs;
use crate::views::actions::{
    EntryUpdate, add_repetition, decrement, increment, remove_repetition, set_value,
    toggle_repetition, value_from_amount,
};

fn update(uuid: &str, day: LocalDate, value: i32, notes: &str) -> EntryUpdate {
    EntryUpdate {
        uuid: uuid.to_owned(),
        day: day.days_since_2000(),
        value,
        notes: notes.to_owned(),
    }
}

#[test]
fn test_on_add_repetition() {
    let mut fixtures = HabitFixtures::default();
    let habit = fixtures.create_empty_habit();
    let today = fixtures.clock.today;

    let result = add_repetition(&habit.habit, &habit.original_entries, today);

    assert_eq!(
        result.update,
        update(&habit.habit.uuid, today, Entry::YES_MANUAL, "")
    );
    assert!(result.cancel_notification);
}

#[test]
fn test_on_remove_repetition() {
    let mut fixtures = HabitFixtures::default();
    let habit = fixtures.create_empty_habit();
    let today = fixtures.clock.today;

    let result = remove_repetition(&habit.habit, &habit.original_entries, today);

    assert_eq!(
        result.update,
        update(&habit.habit.uuid, today, Entry::NO, "")
    );
    assert!(result.cancel_notification);
}

#[test]
fn test_on_toggle_repetition() {
    let mut fixtures = HabitFixtures::default();
    let mut habit = fixtures.create_empty_habit();
    let today = fixtures.clock.today;
    for skip_enabled in [true, false] {
        for current_value in [Entry::NO, Entry::YES_MANUAL, Entry::YES_AUTO, Entry::SKIP] {
            let prefs = ViewPrefs {
                skip_enabled,
                ..ViewPrefs::default()
            };
            let next_value = Entry::next_toggle_value(current_value, skip_enabled, false);
            habit.original_entries.add(Entry::new(today, current_value));

            let result = toggle_repetition(&habit.habit, &habit.original_entries, today, &prefs);

            assert_eq!(
                result.update,
                update(&habit.habit.uuid, today, next_value, "")
            );
            assert!(result.cancel_notification);
        }
    }
}

#[test]
fn test_on_increment() {
    let mut fixtures = HabitFixtures::default();
    let mut habit = fixtures.create_numerical_habit();
    let today = fixtures.clock.today;
    habit.original_entries.add(Entry::new(today, 500));
    habit.recompute();

    let result = increment(&habit.habit, &habit.computed, today, 100);

    assert_eq!(result.update, update(&habit.habit.uuid, today, 600, ""));
    assert!(result.cancel_notification);
}

#[test]
fn test_on_decrement() {
    let mut fixtures = HabitFixtures::default();
    let mut habit = fixtures.create_numerical_habit();
    let today = fixtures.clock.today;
    habit.original_entries.add(Entry::new(today, 500));
    habit.recompute();

    let result = decrement(&habit.habit, &habit.computed, today, 100);

    assert_eq!(result.update, update(&habit.habit.uuid, today, 400, ""));
    assert!(result.cancel_notification);
}

// ── Not in WidgetBehaviorTest: quirks of the same code ──

/// PLAN.md §5 quirk: `onIncrement` adds to the computed value, and a day
/// without an entry is UNKNOWN (-1), so +1000 writes 999.
#[test]
fn increment_from_unknown_gives_999() {
    let mut fixtures = HabitFixtures::default();
    let habit = fixtures.create_numerical_habit();
    let day = fixtures.clock.today.minus(2); // no entry that day
    assert_eq!(
        habit.computed.computed_entries.get_value(day),
        Entry::UNKNOWN
    );

    let result = increment(&habit.habit, &habit.computed, day, 1000);

    assert_eq!(result.update.value, 999);
}

/// Toggle reads the original entry (a YES_AUTO day has no original entry,
/// so it toggles from UNKNOWN to YES_MANUAL), and keeps the day's notes.
#[test]
fn toggle_reads_the_original_entry_and_keeps_notes() {
    let mut fixtures = HabitFixtures::default();
    let mut habit = fixtures.create_short_habit();
    let today = fixtures.clock.today;
    let prefs = ViewPrefs::default();

    // createShortHabit: today-1 is NO with notes "Sick".
    let sick = today.minus(1);
    let result = toggle_repetition(&habit.habit, &habit.original_entries, sick, &prefs);
    assert_eq!(result.update.value, Entry::YES_MANUAL);
    assert_eq!(result.update.notes, "Sick");

    // A day only the computed entries fill in (YES_AUTO).
    habit.original_entries = habit
        .original_entries
        .get_known()
        .into_iter()
        .filter(|e| e.date != today.minus(2))
        .collect();
    habit.recompute();
    assert_eq!(
        habit.computed.computed_entries.get_value(today.minus(2)),
        Entry::YES_AUTO
    );
    let result = toggle_repetition(
        &habit.habit,
        &habit.original_entries,
        today.minus(2),
        &prefs,
    );
    assert_eq!(result.update.value, Entry::YES_MANUAL);
}

/// Android `CheckmarkWidgetTest.testClick`: with skips enabled, tapping a
/// checked widget skips the day, and tapping again clears it.
#[test]
fn checkmark_widget_click_cycles_yes_skip_no() {
    let mut fixtures = HabitFixtures::default();
    let mut habit = fixtures.create_empty_habit();
    let today = fixtures.clock.today;
    habit
        .original_entries
        .add(Entry::new(today, Entry::YES_MANUAL));
    let prefs = ViewPrefs {
        skip_enabled: true,
        ..ViewPrefs::default()
    };

    let first = toggle_repetition(&habit.habit, &habit.original_entries, today, &prefs);
    assert_eq!(first.update.value, Entry::SKIP);
    habit
        .original_entries
        .add(Entry::new(today, first.update.value));

    let second = toggle_repetition(&habit.habit, &habit.original_entries, today, &prefs);
    assert_eq!(second.update.value, Entry::NO);
}

#[test]
fn set_value_writes_as_given() {
    let mut fixtures = HabitFixtures::default();
    let habit = fixtures.create_numerical_habit();
    let day = fixtures.clock.today.minus(4);
    assert_eq!(
        set_value(&habit.habit, day, 2500, "Hilly".to_owned()),
        update(&habit.habit.uuid, day, 2500, "Hilly")
    );
}

/// `(newValue * 1000).roundToInt()` in `HistoryCardPresenter.showNumberPopup`
/// and `ListHabitsBehavior.onEdit`: half up, saturating.
#[test]
fn amounts_round_half_up_to_thousandths() {
    assert_eq!(value_from_amount(2.5), 2500);
    assert_eq!(value_from_amount(0.0015), 2); // 1.5 → 2
    assert_eq!(value_from_amount(-0.0015), -1); // -1.5 → -1 (half up)
    assert_eq!(value_from_amount(-0.001), -1); // UNKNOWN from the popup
    assert_eq!(value_from_amount(0.003), 3); // SKIP from the popup
    assert_eq!(value_from_amount(1e12), i32::MAX);
    assert_eq!(value_from_amount(-1e12), i32::MIN);
    assert_eq!(value_from_amount(f64::NAN), 0);
}
