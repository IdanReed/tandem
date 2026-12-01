use std::collections::BTreeMap;
use std::ops::Bound;

use habits_domain::{
    Entry, EntryList, Frequency, Habit, HabitType, LocalDate, PaletteColor, Reminder, TargetType,
};
use serde::{Deserialize, Serialize};

use crate::{Change, HabitField, HabitUuid, Hlc};

/// Last-writer-wins register.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Lww<T> {
    pub value: T,
    pub hlc: Hlc,
}

impl<T> Lww<T> {
    fn unwritten(value: T) -> Self {
        Lww {
            value,
            hlc: Hlc::ZERO,
        }
    }

    /// Applies the write if `hlc` is newer. Returns whether the register changed.
    pub fn set(&mut self, value: T, hlc: Hlc) -> bool {
        if hlc > self.hlc {
            self.value = value;
            self.hlc = hlc;
            true
        } else {
            false
        }
    }

    pub fn is_written(&self) -> bool {
        self.hlc > Hlc::ZERO
    }
}

/// All registers of one habit. Registers never written hold upstream's
/// `Habit` defaults at [`Hlc::ZERO`].
#[derive(Clone, Debug, PartialEq)]
pub struct HabitRecord {
    pub uuid: HabitUuid,
    pub name: Lww<String>,
    pub question: Lww<String>,
    pub description: Lww<String>,
    pub category: Lww<String>,
    pub color: Lww<PaletteColor>,
    pub frequency: Lww<Frequency>,
    pub habit_type: Lww<HabitType>,
    pub target_type: Lww<TargetType>,
    pub target_value: Lww<f64>,
    pub unit: Lww<String>,
    pub archived: Lww<bool>,
    pub reminder: Lww<Option<Reminder>>,
    pub order_key: Lww<String>,
    pub deleted: Lww<bool>,
}

impl HabitRecord {
    pub fn new(uuid: HabitUuid) -> Self {
        let d = Habit::new(uuid.clone());
        HabitRecord {
            uuid,
            name: Lww::unwritten(d.name),
            question: Lww::unwritten(d.question),
            description: Lww::unwritten(d.description),
            category: Lww::unwritten(d.category),
            color: Lww::unwritten(d.color),
            frequency: Lww::unwritten(d.frequency),
            habit_type: Lww::unwritten(d.habit_type),
            target_type: Lww::unwritten(d.target_type),
            target_value: Lww::unwritten(d.target_value),
            unit: Lww::unwritten(d.unit),
            archived: Lww::unwritten(d.archived),
            reminder: Lww::unwritten(d.reminder),
            order_key: Lww::unwritten(String::new()),
            deleted: Lww::unwritten(false),
        }
    }

    pub fn apply(&mut self, field: &HabitField, hlc: Hlc) -> bool {
        match field.clone() {
            HabitField::Name(v) => self.name.set(v, hlc),
            HabitField::Question(v) => self.question.set(v, hlc),
            HabitField::Description(v) => self.description.set(v, hlc),
            HabitField::Category(v) => self.category.set(v, hlc),
            HabitField::Color(v) => self.color.set(v, hlc),
            HabitField::Frequency(v) => self.frequency.set(v, hlc),
            HabitField::HabitType(v) => self.habit_type.set(v, hlc),
            HabitField::TargetType(v) => self.target_type.set(v, hlc),
            HabitField::TargetValue(v) => self.target_value.set(v, hlc),
            HabitField::Unit(v) => self.unit.set(v, hlc),
            HabitField::Archived(v) => self.archived.set(v, hlc),
            HabitField::Reminder(v) => self.reminder.set(v, hlc),
            HabitField::OrderKey(v) => self.order_key.set(v, hlc),
            HabitField::Deleted(v) => self.deleted.set(v, hlc),
        }
    }

    /// Every written register, as changes.
    pub fn to_changes(&self) -> Vec<Change> {
        let fields = [
            (HabitField::Name(self.name.value.clone()), self.name.hlc),
            (
                HabitField::Question(self.question.value.clone()),
                self.question.hlc,
            ),
            (
                HabitField::Description(self.description.value.clone()),
                self.description.hlc,
            ),
            (
                HabitField::Category(self.category.value.clone()),
                self.category.hlc,
            ),
            (HabitField::Color(self.color.value), self.color.hlc),
            (
                HabitField::Frequency(self.frequency.value),
                self.frequency.hlc,
            ),
            (
                HabitField::HabitType(self.habit_type.value),
                self.habit_type.hlc,
            ),
            (
                HabitField::TargetType(self.target_type.value),
                self.target_type.hlc,
            ),
            (
                HabitField::TargetValue(self.target_value.value),
                self.target_value.hlc,
            ),
            (HabitField::Unit(self.unit.value.clone()), self.unit.hlc),
            (HabitField::Archived(self.archived.value), self.archived.hlc),
            (HabitField::Reminder(self.reminder.value), self.reminder.hlc),
            (
                HabitField::OrderKey(self.order_key.value.clone()),
                self.order_key.hlc,
            ),
            (HabitField::Deleted(self.deleted.value), self.deleted.hlc),
        ];
        fields
            .into_iter()
            .filter(|(_, hlc)| *hlc > Hlc::ZERO)
            .map(|(field, hlc)| Change::Habit {
                habit: self.uuid.clone(),
                field,
                hlc,
            })
            .collect()
    }

    fn hlcs(&self) -> [Hlc; 14] {
        [
            self.name.hlc,
            self.question.hlc,
            self.description.hlc,
            self.category.hlc,
            self.color.hlc,
            self.frequency.hlc,
            self.habit_type.hlc,
            self.target_type.hlc,
            self.target_value.hlc,
            self.unit.hlc,
            self.archived.hlc,
            self.reminder.hlc,
            self.order_key.hlc,
            self.deleted.hlc,
        ]
    }

    /// Some register was written, i.e. the habit is known to this replica.
    pub fn is_known(&self) -> bool {
        self.hlcs().iter().any(|h| *h > Hlc::ZERO)
    }

    /// Known and not tombstoned.
    pub fn is_live(&self) -> bool {
        !self.deleted.value && self.is_known()
    }

    /// Upstream `Habit` with the given display position.
    pub fn to_habit(&self, position: i32) -> Habit {
        Habit {
            uuid: self.uuid.clone(),
            name: self.name.value.clone(),
            question: self.question.value.clone(),
            description: self.description.value.clone(),
            category: self.category.value.clone(),
            color: self.color.value,
            frequency: self.frequency.value,
            habit_type: self.habit_type.value,
            target_type: self.target_type.value,
            target_value: self.target_value.value,
            unit: self.unit.value.clone(),
            archived: self.archived.value,
            position,
            reminder: self.reminder.value,
        }
    }
}

/// One day of one habit. Upstream stores explicit UNKNOWN rows, so an entry
/// exists once either register was written, even if its value is UNKNOWN.
#[derive(Clone, Debug, PartialEq)]
pub struct EntryRecord {
    pub value: Lww<i32>,
    pub notes: Lww<String>,
}

impl Default for EntryRecord {
    fn default() -> Self {
        EntryRecord {
            value: Lww::unwritten(Entry::UNKNOWN),
            notes: Lww::unwritten(String::new()),
        }
    }
}

/// A replica's full state for one user.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ReplicaState {
    habits: BTreeMap<HabitUuid, HabitRecord>,
    entries: BTreeMap<(HabitUuid, LocalDate), EntryRecord>,
    /// Max over every register's stamp. Registers only move forward, so this
    /// equals the max over the winning changes ever applied.
    max_hlc: Hlc,
}

impl ReplicaState {
    pub fn new() -> Self {
        Self::default()
    }

    /// Applies one change. Returns whether any register changed. Entry changes
    /// for a habit this replica has not seen yet are kept (order-independence).
    pub fn apply(&mut self, change: &Change) -> bool {
        let changed = match change {
            Change::Habit { habit, field, hlc } => self
                .habits
                .entry(habit.clone())
                .or_insert_with(|| HabitRecord::new(habit.clone()))
                .apply(field, *hlc),
            Change::EntryValue {
                habit,
                day,
                value,
                hlc,
            } => self
                .entries
                .entry((habit.clone(), *day))
                .or_default()
                .value
                .set(*value, *hlc),
            Change::EntryNotes {
                habit,
                day,
                notes,
                hlc,
            } => self
                .entries
                .entry((habit.clone(), *day))
                .or_default()
                .notes
                .set(notes.clone(), *hlc),
        };
        if changed {
            self.max_hlc = self.max_hlc.max(change.hlc());
        }
        changed
    }

    /// Applies each change; returns the ones that changed state.
    pub fn apply_all<'a>(&mut self, changes: impl IntoIterator<Item = &'a Change>) -> Vec<Change> {
        changes
            .into_iter()
            .filter(|c| self.apply(c))
            .cloned()
            .collect()
    }

    pub fn habit(&self, uuid: &str) -> Option<&HabitRecord> {
        self.habits.get(uuid)
    }

    /// Every habit record, including tombstoned ones, by uuid.
    pub fn habit_records(&self) -> impl Iterator<Item = &HabitRecord> {
        self.habits.values()
    }

    /// Live habits in manual order: by `(order_key, uuid)`, with `position`
    /// set to the index. Upstream sorting/filtering is applied on top of this.
    pub fn habits(&self) -> Vec<Habit> {
        let mut live: Vec<&HabitRecord> = self.habits.values().filter(|h| h.is_live()).collect();
        live.sort_by(|a, b| (&a.order_key.value, &a.uuid).cmp(&(&b.order_key.value, &b.uuid)));
        live.iter()
            .enumerate()
            .map(|(i, h)| h.to_habit(i as i32))
            .collect()
    }

    fn entry_range(&self, uuid: &str) -> impl Iterator<Item = (&LocalDate, &EntryRecord)> {
        let lo = (uuid.to_owned(), LocalDate(i32::MIN));
        let hi = (uuid.to_owned(), LocalDate(i32::MAX));
        self.entries
            .range((Bound::Included(lo), Bound::Included(hi)))
            .map(|((_, day), rec)| (day, rec))
    }

    /// The habit's upstream `originalEntries`.
    pub fn entries(&self, uuid: &str) -> EntryList {
        self.entry_range(uuid)
            .filter(|(_, r)| r.value.is_written() || r.notes.is_written())
            .map(|(day, r)| Entry::with_notes(*day, r.value.value, r.notes.value.clone()))
            .collect()
    }

    pub fn entry_record(&self, uuid: &str, day: LocalDate) -> Option<&EntryRecord> {
        self.entries.get(&(uuid.to_owned(), day))
    }

    /// The whole state as changes; applying them to an empty replica rebuilds it.
    pub fn to_changes(&self) -> Vec<Change> {
        let mut out: Vec<Change> = self
            .habits
            .values()
            .flat_map(HabitRecord::to_changes)
            .collect();
        for ((habit, day), r) in &self.entries {
            if r.value.is_written() {
                out.push(Change::EntryValue {
                    habit: habit.clone(),
                    day: *day,
                    value: r.value.value,
                    hlc: r.value.hlc,
                });
            }
            if r.notes.is_written() {
                out.push(Change::EntryNotes {
                    habit: habit.clone(),
                    day: *day,
                    notes: r.notes.value.clone(),
                    hlc: r.notes.hlc,
                });
            }
        }
        out
    }

    /// Newest timestamp in the state (to seed a restored [`crate::HlcClock`]).
    pub fn max_hlc(&self) -> Hlc {
        self.max_hlc
    }
}

/// Changes turning `old` into `new` (all fields when `old` is `None`), stamped
/// `hlc`. `position` is ignored: ordering is replicated via `OrderKey`.
pub fn habit_changes(old: Option<&Habit>, new: &Habit, hlc: Hlc) -> Vec<Change> {
    let mut fields = Vec::new();
    macro_rules! diff {
        ($field:ident, $variant:ident) => {
            if old.is_none_or(|o| o.$field != new.$field) {
                fields.push(HabitField::$variant(new.$field.clone()));
            }
        };
    }
    diff!(name, Name);
    diff!(question, Question);
    diff!(description, Description);
    diff!(category, Category);
    diff!(color, Color);
    diff!(frequency, Frequency);
    diff!(habit_type, HabitType);
    diff!(target_type, TargetType);
    diff!(target_value, TargetValue);
    diff!(unit, Unit);
    diff!(archived, Archived);
    diff!(reminder, Reminder);
    fields
        .into_iter()
        .map(|field| Change::Habit {
            habit: new.uuid.clone(),
            field,
            hlc,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hlc(wall_ms: i64, node: u64) -> Hlc {
        Hlc {
            wall_ms,
            counter: 0,
            node,
        }
    }

    fn sample() -> Vec<Change> {
        let mut h = Habit::new("aa");
        h.name = "Meditate".into();
        let mut out = habit_changes(None, &h, hlc(10, 1));
        out.push(Change::Habit {
            habit: "aa".into(),
            field: HabitField::OrderKey("V".into()),
            hlc: hlc(10, 1),
        });
        out.push(Change::EntryValue {
            habit: "aa".into(),
            day: LocalDate(5),
            value: Entry::YES_MANUAL,
            hlc: hlc(11, 1),
        });
        out.push(Change::EntryValue {
            habit: "aa".into(),
            day: LocalDate(5),
            value: Entry::NO,
            hlc: hlc(12, 2),
        });
        out.push(Change::EntryNotes {
            habit: "aa".into(),
            day: LocalDate(6),
            notes: "hi".into(),
            hlc: hlc(13, 2),
        });
        out.push(Change::Habit {
            habit: "aa".into(),
            field: HabitField::Name("Sit".into()),
            hlc: hlc(9, 2),
        });
        out
    }

    #[test]
    fn order_independent_and_idempotent() {
        let changes = sample();
        let mut fwd = ReplicaState::new();
        fwd.apply_all(&changes);
        let mut rev = ReplicaState::new();
        rev.apply_all(changes.iter().rev());
        rev.apply_all(&changes);
        assert_eq!(fwd, rev);
        assert_eq!(fwd.habits()[0].name, "Meditate");
    }

    #[test]
    fn entries_projection_keeps_notes_only_days() {
        let mut s = ReplicaState::new();
        s.apply_all(&sample());
        let e = s.entries("aa").get_known();
        assert_eq!(e.len(), 2);
        assert_eq!(e[0], Entry::with_notes(LocalDate(6), Entry::UNKNOWN, "hi"));
        assert_eq!(e[1].value, Entry::NO);
    }

    #[test]
    fn snapshot_round_trip() {
        let mut s = ReplicaState::new();
        s.apply_all(&sample());
        let mut t = ReplicaState::new();
        t.apply_all(&s.to_changes());
        assert_eq!(s, t);
        assert_eq!(s.max_hlc(), hlc(13, 2));
    }

    #[test]
    fn tombstone_hides_habit() {
        let mut s = ReplicaState::new();
        s.apply_all(&sample());
        s.apply(&Change::Habit {
            habit: "aa".into(),
            field: HabitField::Deleted(true),
            hlc: hlc(20, 1),
        });
        s.apply(&Change::Habit {
            habit: "aa".into(),
            field: HabitField::Name("late edit".into()),
            hlc: hlc(21, 2),
        });
        assert!(s.habits().is_empty());
    }

    #[test]
    fn manual_order_and_positions() {
        let mut s = ReplicaState::new();
        for (uuid, key) in [("b", "V"), ("a", "V"), ("c", "1")] {
            s.apply_all(&habit_changes(None, &Habit::new(uuid), hlc(1, 1)));
            s.apply(&Change::Habit {
                habit: uuid.into(),
                field: HabitField::OrderKey(key.into()),
                hlc: hlc(1, 1),
            });
        }
        let order: Vec<_> = s
            .habits()
            .iter()
            .map(|h| (h.uuid.clone(), h.position))
            .collect();
        assert_eq!(order, [("c".into(), 0), ("a".into(), 1), ("b".into(), 2)]);
    }

    #[test]
    fn wire_format_is_tagged() {
        let c = Change::Habit {
            habit: "aa".into(),
            field: HabitField::Archived(true),
            hlc: hlc(1, 2),
        };
        let json = serde_json::to_string(&c).unwrap();
        assert_eq!(
            json,
            r#"{"kind":"habit","habit":"aa","field":{"field":"archived","value":true},"hlc":{"wall_ms":1,"counter":0,"node":2}}"#
        );
        assert_eq!(serde_json::from_str::<Change>(&json).unwrap(), c);
    }
}
