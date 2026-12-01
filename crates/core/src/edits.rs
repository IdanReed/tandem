//! Local edits: upstream's commands (`CreateRepetitionCommand`,
//! `CreateHabitCommand`, …) as replicated changes.
//!
//! An event computes a [`LocalEdit`] (the values to set) and [`submit`]s it;
//! when the time comes back, [`apply`] ticks the HLC once for the whole
//! batch, turns every mutation into at most one change per register (ADR 0004
//! invariant), applies them to the replica, recomputes the touched habits and
//! persists them with `Store::ApplyLocal`.
//!
//! Mutations in one edit are evaluated against the state before the batch, so
//! they must not depend on each other; multi-step input (an import with
//! duplicate uuids) is folded first.

use std::collections::{BTreeMap, BTreeSet};

use crux_core::Command;
use habits_domain::{Habit, LocalDate};
use habits_sync::{Change, HabitField, Hlc, ReplicaState, habit_changes, plan_move};

use crate::app;
use crate::cmd::{self, Cmd};
use crate::effects::{NotifyOperation, StoreOperation};
use crate::event::Internal;
use crate::model::{LocalEdit, Model, Mutation, Pending};
use crate::{reminders, sync, widgets};

/// Stamp `edit` once the time is known.
pub fn submit(edit: LocalEdit) -> Cmd {
    cmd::now(Pending::Edit(Box::new(edit)))
}

/// Apply a stamped edit (the `Time::Now` reply has been applied already).
pub fn apply(edit: LocalEdit, model: &mut Model) -> Cmd {
    let now_ms = model.now.map_or(0, |n| n.epoch_ms);
    let creates = edit
        .mutations
        .iter()
        .any(|m| matches!(m, Mutation::CreateHabit { .. }));
    // New habits take their uuid from a tick of their own, so the uuid is
    // never derived from the batch stamp shared with other changes.
    let uuid_hlc = creates.then(|| model.replica.clock.tick(now_ms));
    let hlc = model.replica.clock.tick(now_ms);

    let mut set = ChangeSet::default();
    let mut cancels = Vec::new();
    for mutation in &edit.mutations {
        mutation_changes(mutation, model, hlc, uuid_hlc, &mut set);
        match mutation {
            Mutation::SetEntry { habit, .. } | Mutation::SetEntryNotes { habit, .. } => {
                cancels.push(habit.clone());
            }
            Mutation::Delete { habits } => cancels.extend(habits.iter().cloned()),
            _ => {}
        }
    }
    // The server rejects a whole request with one invalid change (ADR
    // 0004), so out-of-bounds input (a 20 kB note) never reaches the outbox.
    let (changes, invalid): (Vec<Change>, Vec<Change>) = set
        .into_changes()
        .into_iter()
        .partition(|c| c.validate(now_ms).is_ok());
    let mut commands = vec![commit(changes, model)];
    if !invalid.is_empty() {
        commands.push(cmd::message(crate::strings::SAVE_FAILED));
    }
    commands.extend(cancels.into_iter().map(|habit| {
        // NotificationTray.onCommandFinished.
        cmd::notify(NotifyOperation::Cancel { habit })
    }));
    if let Some(text) = edit.message {
        commands.push(cmd::message(text));
    }
    Command::all(commands)
}

/// Applies local changes: replica, cache, outbox, then the follow-ups
/// (persist, sync debounce, reminders, widgets).
pub fn commit(changes: Vec<Change>, model: &mut Model) -> Cmd {
    if changes.is_empty() {
        return Command::done();
    }
    let touched: BTreeSet<String> = changes.iter().map(|c| c.habit().to_owned()).collect();
    model.replica.state.apply_all(&changes);
    model.cache.refresh(&model.replica.state, &touched);
    model.replica.outbox_len += changes.len();
    app::close_routes_for_missing(model);
    let last_hlc = model.replica.clock.last();
    Command::all([
        cmd::store(
            StoreOperation::ApplyLocal { changes, last_hlc },
            Internal::LocalSaved,
        ),
        sync::schedule_debounced(model),
        widgets::push(model),
        // Completion and definitions feed the reminder plan (B4).
        reminders::schedule_all(model),
    ])
}

/// The changes of one batch, one per register (the last write wins).
#[derive(Default)]
struct ChangeSet {
    changes: Vec<Change>,
    index: BTreeMap<(String, u8, i32), usize>,
}

impl ChangeSet {
    fn push(&mut self, change: Change) {
        let key = register(&change);
        if let Some(&i) = self.index.get(&key) {
            self.changes[i] = change;
        } else {
            self.index.insert(key, self.changes.len());
            self.changes.push(change);
        }
    }

    fn extend(&mut self, changes: impl IntoIterator<Item = Change>) {
        for c in changes {
            self.push(c);
        }
    }

    fn into_changes(self) -> Vec<Change> {
        self.changes
    }
}

/// The register a change writes.
fn register(change: &Change) -> (String, u8, i32) {
    match change {
        Change::Habit { habit, field, .. } => {
            let i = match field {
                HabitField::Name(_) => 0,
                HabitField::Question(_) => 1,
                HabitField::Description(_) => 2,
                HabitField::Category(_) => 3,
                HabitField::Color(_) => 4,
                HabitField::Frequency(_) => 5,
                HabitField::HabitType(_) => 6,
                HabitField::TargetType(_) => 7,
                HabitField::TargetValue(_) => 8,
                HabitField::Unit(_) => 9,
                HabitField::Archived(_) => 10,
                HabitField::Reminder(_) => 11,
                HabitField::OrderKey(_) => 12,
                HabitField::Deleted(_) => 13,
            };
            (habit.clone(), i, 0)
        }
        Change::EntryValue { habit, day, .. } => (habit.clone(), 100, day.0),
        Change::EntryNotes { habit, day, .. } => (habit.clone(), 101, day.0),
    }
}

fn field(habit: &str, field: HabitField, hlc: Hlc) -> Change {
    Change::Habit {
        habit: habit.to_owned(),
        field,
        hlc,
    }
}

fn mutation_changes(
    mutation: &Mutation,
    model: &Model,
    hlc: Hlc,
    uuid_hlc: Option<Hlc>,
    set: &mut ChangeSet,
) {
    let state = &model.replica.state;
    let live = |uuid: &str| model.cache.habit(uuid);
    match mutation {
        Mutation::SetEntry {
            habit,
            date,
            value,
            notes,
        } => {
            if live(habit).is_some() {
                set.extend(entry_changes(state, habit, *date, Some(*value), notes, hlc));
            }
        }
        Mutation::SetEntryNotes { habit, date, notes } => {
            if live(habit).is_some() {
                set.extend(entry_changes(state, habit, *date, None, notes, hlc));
            }
        }
        Mutation::CreateHabit { habit } => {
            let stamp = uuid_hlc.unwrap_or(hlc);
            let mut habit = (**habit).clone();
            habit.uuid = new_uuid(stamp);
            set.extend(habit_changes(None, &habit, hlc));
            // HabitList.add appends.
            let order = manual_order(state);
            for (uuid, key) in plan_move(&order, &habit.uuid, order.len()) {
                set.push(field(&uuid, HabitField::OrderKey(key), hlc));
            }
        }
        Mutation::EditHabit { habit, baseline } => {
            if let Some(old) = live(&habit.uuid) {
                let new = match baseline {
                    Some(baseline) => rebase(old, baseline, habit),
                    None => (**habit).clone(),
                };
                set.extend(habit_changes(Some(old), &new, hlc));
            }
        }
        Mutation::SetArchived { habits, archived } => {
            for h in habits.iter().filter_map(|u| live(u)) {
                if h.archived != *archived {
                    set.push(field(&h.uuid, HabitField::Archived(*archived), hlc));
                }
            }
        }
        Mutation::SetColor { habits, color } => {
            for h in habits.iter().filter_map(|u| live(u)) {
                if h.color != *color {
                    set.push(field(&h.uuid, HabitField::Color(*color), hlc));
                }
            }
        }
        Mutation::SetCategory { habits, category } => {
            for h in habits.iter().filter_map(|u| live(u)) {
                if h.category != *category {
                    set.push(field(&h.uuid, HabitField::Category(category.clone()), hlc));
                }
            }
        }
        Mutation::RenameCategory { old, new } => {
            // RenameCategoryCommand: exact match over every habit.
            for h in model.cache.habits.iter().filter(|h| h.category == *old) {
                if old != new {
                    set.push(field(&h.uuid, HabitField::Category(new.clone()), hlc));
                }
            }
        }
        Mutation::Delete { habits } => {
            for h in habits.iter().filter_map(|u| live(u)) {
                set.push(field(&h.uuid, HabitField::Deleted(true), hlc));
            }
        }
        Mutation::Reorder {
            habit,
            reference,
            before,
            category,
        } => {
            let Some(h) = live(habit) else {
                return;
            };
            if h.category != *category {
                set.push(field(habit, HabitField::Category(category.clone()), hlc));
            }
            let Some(reference) = reference.as_deref().filter(|r| *r != habit) else {
                return;
            };
            // moveBefore / moveAfter in the full list (archived included).
            let order = manual_order(state);
            let Some(ref_index) = order
                .iter()
                .filter(|(u, _)| u != habit)
                .position(|(u, _)| u == reference)
            else {
                return;
            };
            let to = if *before { ref_index } else { ref_index + 1 };
            for (uuid, key) in plan_move(&order, habit, to) {
                set.push(field(&uuid, HabitField::OrderKey(key), hlc));
            }
        }
        Mutation::Import { steps } => import_changes(steps, model, hlc, set),
    }
}

/// `live` with the fields where `edited` differs from `baseline` (what the
/// user changed in the form) taken from `edited`. Every other field keeps its
/// live value, which another device may have changed since the form opened.
/// The fields are `habit_changes`' (the replicated ones).
fn rebase(live: &Habit, baseline: &Habit, edited: &Habit) -> Habit {
    let mut out = live.clone();
    macro_rules! changed {
        ($($field:ident),*) => {
            $(
                if edited.$field != baseline.$field {
                    out.$field = edited.$field.clone();
                }
            )*
        };
    }
    changed!(
        name,
        question,
        description,
        category,
        color,
        frequency,
        habit_type,
        target_type,
        target_value,
        unit,
        archived,
        reminder
    );
    out
}

/// Upstream `entries.add(Entry(date, value, notes))`: the registers that
/// differ. A day without any entry gets its value written even when it is
/// UNKNOWN, as upstream stores explicit UNKNOWN rows. With no `value`, only
/// the notes are written (a notes-only edit leaves the value register alone).
fn entry_changes(
    state: &ReplicaState,
    habit: &str,
    day: LocalDate,
    value: Option<i32>,
    notes: &str,
    hlc: Hlc,
) -> Vec<Change> {
    let mut out = Vec::new();
    let (old_value, old_notes, exists) = match state.entry_record(habit, day) {
        Some(r) if r.value.is_written() || r.notes.is_written() => {
            (r.value.value, r.notes.value.as_str(), true)
        }
        _ => (habits_domain::Entry::UNKNOWN, "", false),
    };
    if let Some(value) = value
        && (!exists || old_value != value)
    {
        out.push(Change::EntryValue {
            habit: habit.to_owned(),
            day,
            value,
            hlc,
        });
    }
    if old_notes != notes {
        out.push(Change::EntryNotes {
            habit: habit.to_owned(),
            day,
            notes: notes.to_owned(),
            hlc,
        });
    }
    out
}

/// `ImportPlan` steps folded into final values, then diffed against the
/// replica: one change per register even when the file names a habit twice.
fn import_changes(
    steps: &[crate::effects::ImportStep],
    model: &Model,
    hlc: Hlc,
    set: &mut ChangeSet,
) {
    let state = &model.replica.state;
    let mut habits: BTreeMap<String, Habit> = BTreeMap::new();
    let mut created: Vec<String> = Vec::new();
    let mut entries: BTreeMap<(String, LocalDate), (i32, String)> = BTreeMap::new();
    for step in steps {
        let uuid = step.habit.uuid.clone();
        if model.cache.habit(&uuid).is_none() && !created.contains(&uuid) {
            created.push(uuid.clone());
        }
        habits.insert(uuid.clone(), step.habit.clone());
        for e in &step.entries {
            entries.insert((uuid.clone(), e.date), (e.value, e.notes.clone()));
        }
    }
    for (uuid, habit) in &habits {
        match model.cache.habit(uuid) {
            Some(old) => set.extend(habit_changes(Some(old), habit, hlc)),
            None => {
                set.extend(habit_changes(None, habit, hlc));
                if state.habit(uuid).is_some_and(|r| r.deleted.value) {
                    // Re-importing a habit deleted here brings it back.
                    set.push(field(uuid, HabitField::Deleted(false), hlc));
                }
            }
        }
    }
    // New habits are appended in file order (HabitList.add).
    let mut order = manual_order(state);
    for uuid in &created {
        for (u, key) in plan_move(&order, uuid, order.len()) {
            set.push(field(&u, HabitField::OrderKey(key.clone()), hlc));
            match order.iter_mut().find(|(o, _)| *o == u) {
                Some(slot) => slot.1 = key,
                None => order.push((u, key)),
            }
        }
        order.sort_by(|a, b| (&a.1, &a.0).cmp(&(&b.1, &b.0)));
    }
    for ((uuid, day), (value, notes)) in entries {
        set.extend(entry_changes(state, &uuid, day, Some(value), &notes, hlc));
    }
}

/// A new habit's uuid: 32 hex chars, unique per install (ADR 0005).
pub fn new_uuid(hlc: Hlc) -> String {
    format!(
        "{:016x}{:011x}{:05x}",
        hlc.node,
        (hlc.wall_ms as u64) & 0xfff_ffff_ffff,
        hlc.counter & 0xf_ffff
    )
}

/// Live habits in manual order: `(uuid, order key)`.
pub fn manual_order(state: &ReplicaState) -> Vec<(String, String)> {
    let mut order: Vec<(String, String)> = state
        .habit_records()
        .filter(|r| r.is_live())
        .map(|r| (r.uuid.clone(), r.order_key.value.clone()))
        .collect();
    order.sort_by(|a, b| (&a.1, &a.0).cmp(&(&b.1, &b.0)));
    order
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uuids_are_32_hex_chars() {
        let u = new_uuid(Hlc {
            wall_ms: 1_764_460_800_000,
            counter: 3,
            node: 0xdead_beef,
        });
        assert_eq!(u.len(), 32);
        assert!(u.chars().all(|c| c.is_ascii_hexdigit()));
        // node | wall_ms (0x19ad20f2800) | counter.
        assert_eq!(u, "00000000deadbeef19ad20f280000003");
    }
}
