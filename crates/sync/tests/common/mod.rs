//! Proptest strategies for replication types, shared by the property tests.
//!
//! Generated changes draw from small pools of habits, days and timestamps so
//! that they collide on registers often. They honour the replication
//! invariant (no node stamps two *different* values for one register with
//! the same HLC) via [`normalize`].
#![allow(dead_code)]

use std::collections::HashMap;
use std::mem::Discriminant;

use habits_domain::{
    Entry, Frequency, HabitType, LocalDate, PaletteColor, Reminder, TargetType, WeekdayList,
};
use habits_sync::{Change, HabitField, Hlc};
use proptest::prelude::*;

pub const HABITS: &[&str] = &["h0", "h1", "h2", "h3"];

pub fn hlc() -> impl Strategy<Value = Hlc> {
    (0i64..30, 0u32..3, 1u64..5).prop_map(|(wall_ms, counter, node)| Hlc {
        wall_ms,
        counter,
        node,
    })
}

pub fn short_text() -> impl Strategy<Value = String> {
    prop_oneof![
        Just(String::new()),
        "[a-c]{1,3}",
        Just("ünïcødé ✓".to_owned()),
    ]
}

/// A valid order key: base-62, non-empty, not ending in `'0'`.
pub fn order_key() -> impl Strategy<Value = String> {
    "[0-9A-Za-z]{0,5}[1-9A-Za-z]"
}

pub fn reminder() -> impl Strategy<Value = Option<Reminder>> {
    proptest::option::of((0i32..24, 0i32..60, 0i32..128).prop_map(|(hour, minute, days)| {
        Reminder {
            hour,
            minute,
            days: WeekdayList::from_packed(days),
        }
    }))
}

/// Any habit field except the tombstone.
pub fn non_tombstone_field() -> impl Strategy<Value = HabitField> {
    prop_oneof![
        short_text().prop_map(HabitField::Name),
        short_text().prop_map(HabitField::Question),
        short_text().prop_map(HabitField::Description),
        short_text().prop_map(HabitField::Category),
        (0i32..20).prop_map(|c| HabitField::Color(PaletteColor(c))),
        (1i32..8, 1i32..8).prop_map(|(n, d)| HabitField::Frequency(Frequency::new(n, d))),
        prop_oneof![Just(HabitType::YesNo), Just(HabitType::Numerical)]
            .prop_map(HabitField::HabitType),
        prop_oneof![Just(TargetType::AtLeast), Just(TargetType::AtMost)]
            .prop_map(HabitField::TargetType),
        (-1.0e6f64..1.0e6).prop_map(HabitField::TargetValue),
        short_text().prop_map(HabitField::Unit),
        any::<bool>().prop_map(HabitField::Archived),
        reminder().prop_map(HabitField::Reminder),
        order_key().prop_map(HabitField::OrderKey),
    ]
}

pub fn habit_field() -> impl Strategy<Value = HabitField> {
    prop_oneof![
        8 => non_tombstone_field(),
        1 => any::<bool>().prop_map(HabitField::Deleted),
    ]
}

pub fn entry_value() -> impl Strategy<Value = i32> {
    prop_oneof![
        Just(Entry::UNKNOWN),
        Just(Entry::NO),
        Just(Entry::YES_AUTO),
        Just(Entry::YES_MANUAL),
        Just(Entry::SKIP),
        0i32..100_000,
    ]
}

pub fn habit_id() -> impl Strategy<Value = String> {
    proptest::sample::select(HABITS).prop_map(str::to_owned)
}

pub fn change() -> impl Strategy<Value = Change> {
    prop_oneof![
        3 => (habit_id(), habit_field(), hlc())
            .prop_map(|(habit, field, hlc)| Change::Habit { habit, field, hlc }),
        2 => (habit_id(), 0i32..6, entry_value(), hlc()).prop_map(|(habit, day, value, hlc)| {
            Change::EntryValue {
                habit,
                day: LocalDate(day),
                value,
                hlc,
            }
        }),
        1 => (habit_id(), 0i32..6, short_text(), hlc()).prop_map(|(habit, day, notes, hlc)| {
            Change::EntryNotes {
                habit,
                day: LocalDate(day),
                notes,
                hlc,
            }
        }),
    ]
}

/// Which register a change writes.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Register {
    Habit(String, Discriminant<HabitField>),
    Value(String, LocalDate),
    Notes(String, LocalDate),
}

pub fn register(c: &Change) -> Register {
    match c {
        Change::Habit { habit, field, .. } => {
            Register::Habit(habit.clone(), std::mem::discriminant(field))
        }
        Change::EntryValue { habit, day, .. } => Register::Value(habit.clone(), *day),
        Change::EntryNotes { habit, day, .. } => Register::Notes(habit.clone(), *day),
    }
}

/// Enforces the HLC invariant: a later change to the same register with the
/// same HLC becomes a copy of the first one (a re-delivery).
pub fn normalize(changes: Vec<Change>) -> Vec<Change> {
    let mut first: HashMap<(Register, Hlc), Change> = HashMap::new();
    changes
        .into_iter()
        .map(|c| {
            first
                .entry((register(&c), c.hlc()))
                .or_insert_with(|| c.clone())
                .clone()
        })
        .collect()
}

pub fn changes(max: usize) -> impl Strategy<Value = Vec<Change>> {
    proptest::collection::vec(change(), 0..max).prop_map(normalize)
}
