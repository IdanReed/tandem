//! Entry changes made from widgets and notifications, ported from
//! `core/ui/widgets/WidgetBehavior.kt`.
//!
//! Each function returns the entry to write (the value and notes upstream's
//! `CreateRepetitionCommand` gets) and whether the habit's reminder
//! notification is dismissed. The Crux app turns the update into a sync
//! change. Upstream quirks are kept: toggling reads the *original* entry,
//! while incrementing and decrementing read the *computed* one, so
//! incrementing a numerical day with no entry (UNKNOWN, -1) by 1 000 writes
//! 999.

use facet::Facet;
use serde::{Deserialize, Serialize};

use habits_domain::{ComputedHabit, Entry, EntryList, Habit, LocalDate};

use super::ViewPrefs;

/// An entry to write.
#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct EntryUpdate {
    pub uuid: String,
    /// Days since 2000-01-01.
    pub day: i32,
    /// An `Entry` constant, or the amount ×1000 for numerical habits.
    pub value: i32,
    pub notes: String,
}

/// The outcome of a widget or notification action.
#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct EntryAction {
    pub update: EntryUpdate,
    /// Dismiss the habit's reminder notification (`notificationTray.cancel`).
    pub cancel_notification: bool,
}

fn action(habit: &Habit, date: LocalDate, value: i32, notes: String) -> EntryAction {
    EntryAction {
        update: set_value(habit, date, value, notes),
        cancel_notification: true,
    }
}

/// `WidgetBehavior.onAddRepetition`: YES_MANUAL, keeping the day's notes
/// (the notification's "Yes").
pub fn add_repetition(habit: &Habit, original_entries: &EntryList, date: LocalDate) -> EntryAction {
    let entry = original_entries.get(date);
    action(habit, date, Entry::YES_MANUAL, entry.notes)
}

/// `WidgetBehavior.onRemoveRepetition`: NO, keeping the day's notes (the
/// notification's "No").
pub fn remove_repetition(
    habit: &Habit,
    original_entries: &EntryList,
    date: LocalDate,
) -> EntryAction {
    let entry = original_entries.get(date);
    action(habit, date, Entry::NO, entry.notes)
}

/// `WidgetBehavior.onToggleRepetition`: the next value in the toggle cycle
/// after the day's *original* value (the checkmark widget's tap).
pub fn toggle_repetition(
    habit: &Habit,
    original_entries: &EntryList,
    date: LocalDate,
    prefs: &ViewPrefs,
) -> EntryAction {
    let entry = original_entries.get(date);
    let value = Entry::next_toggle_value(
        entry.value,
        prefs.skip_enabled,
        prefs.question_marks_enabled,
    );
    action(habit, date, value, entry.notes)
}

/// `WidgetBehavior.onIncrement`: the day's *computed* value plus `amount`
/// (×1000), with Kotlin's wrapping `Int` addition.
pub fn increment(
    habit: &Habit,
    computed: &ComputedHabit,
    date: LocalDate,
    amount: i32,
) -> EntryAction {
    let entry = computed.computed_entries.get(date);
    action(habit, date, entry.value.wrapping_add(amount), entry.notes)
}

/// `WidgetBehavior.onDecrement`: the day's *computed* value minus `amount`.
pub fn decrement(
    habit: &Habit,
    computed: &ComputedHabit,
    date: LocalDate,
    amount: i32,
) -> EntryAction {
    let entry = computed.computed_entries.get(date);
    action(habit, date, entry.value.wrapping_sub(amount), entry.notes)
}

/// `WidgetBehavior.setValue`: write `value` and `notes` as given. Unlike the
/// actions above, it leaves the notification alone.
pub fn set_value(habit: &Habit, date: LocalDate, value: i32, notes: String) -> EntryUpdate {
    EntryUpdate {
        uuid: habit.uuid.clone(),
        day: date.days_since_2000(),
        value,
        notes,
    }
}

/// The stored value for an amount typed in the number popup:
/// `(newValue * 1000).roundToInt()` (half up, saturating; NaN, which
/// Kotlin rejects, gives 0).
pub fn value_from_amount(amount: f64) -> i32 {
    let x = amount * 1000.0;
    if x.is_nan() {
        return 0;
    }
    let floor = x.floor();
    let rounded = if x - floor >= 0.5 { floor + 1.0 } else { floor };
    // `as` saturates at the i32 bounds, like `roundToInt`.
    rounded as i32
}
