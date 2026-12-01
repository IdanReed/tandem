//! Port of `LoopDBImporter` as a pure planner: it reads a Loop `.db` file
//! (any version from 8 to 26, migrated on an in-memory copy) and works out
//! what upstream's import would do to the current habit list, without
//! touching storage.
//!
//! Upstream merge semantics (`LoopDBImporter.importHabitsFromFile`), for each
//! habit row in `ORDER BY position`:
//!
//! - **UUID not in the list** → `CreateHabitCommand`: a new habit with every
//!   field from the file, except that `HabitList.add` overwrites `position`
//!   with the current list size (it is appended at the end).
//! - **UUID already in the list** → `EditHabitCommand`: every field of the
//!   existing habit is replaced by the file's, **including `position`**
//!   (verbatim, so positions can collide until upstream's next
//!   `SQLiteHabitList.loadRecords` renumbers them) and the reminder (cleared
//!   when the file has none).
//! - **Entries are merged, never deleted**: for each `Repetitions` row of
//!   that habit, newest first, the entry for its day is written when its value
//!   or notes differ from what the habit has on that day (a missing entry
//!   reads as `UNKNOWN` with empty notes). Days only the existing habit has
//!   are kept.
//! - A habit whose `uuid` is NULL makes upstream crash with an NPE in
//!   `getByUUID`; here the whole import fails with [`Error::MissingUuid`].
//! - Two rows with the same UUID in one file: the first creates (or edits),
//!   the second edits the result and merges its entries into it.

use std::collections::HashMap;
use std::fs::File;
use std::io::Read;
use std::path::Path;

use habits_domain::{Entry, EntryList, Habit, LocalDate};

use crate::error::{Error, Result};
use crate::habit_data::{load_entries, load_habits};
use crate::migrations::{DATABASE_VERSION, get_version, migrate_to};
use crate::sqlite::{open_copy_in_memory, open_read_only};

/// Upstream `isSQLite3File`: the first 16 bytes start with
/// `"SQLite format 3"`.
pub fn is_sqlite3_file(path: &Path) -> bool {
    let Ok(file) = File::open(path) else {
        return false;
    };
    let mut header = Vec::with_capacity(16);
    if file.take(16).read_to_end(&mut header).is_err() {
        return false;
    }
    header.starts_with(b"SQLite format 3")
}

/// Upstream `LoopDBImporter.canHandle`: an SQLite file with both a `Habits`
/// and a `Repetitions` table, at a version no newer than
/// [`DATABASE_VERSION`]. Any error reading the file counts as "no".
pub fn can_handle_loop_db(path: &Path) -> bool {
    check_loop_db(path).is_ok()
}

fn check_loop_db(path: &Path) -> Result<()> {
    if !is_sqlite3_file(path) {
        return Err(Error::NotLoopDatabase(path.to_path_buf()));
    }
    let conn = open_read_only(path)?;
    let count: i64 = conn.query_row(
        "select count(*) from SQLITE_MASTER where name='Habits' or name='Repetitions'",
        [],
        |row| row.get(0),
    )?;
    if count != 2 {
        return Err(Error::NotLoopDatabase(path.to_path_buf()));
    }
    let version = get_version(&conn)?;
    if version > DATABASE_VERSION {
        return Err(Error::UnsupportedDatabaseVersion(version));
    }
    Ok(())
}

/// One habit read from a Loop `.db` file.
#[derive(Clone, Debug, PartialEq)]
pub struct LoopDbHabit {
    /// Every field as stored in the file (`position` included).
    pub habit: Habit,
    /// The habit's `Repetitions`, newest timestamp first, as upstream reads
    /// them (NULL timestamp/value rows skipped, timestamps floored to days).
    pub entries: Vec<Entry>,
}

/// Reads every habit and repetition from a Loop `.db` file, migrating an
/// in-memory copy to v26 first. The file itself is never modified.
pub fn read_loop_db(path: &Path) -> Result<Vec<LoopDbHabit>> {
    check_loop_db(path)?;
    let conn = open_copy_in_memory(path)?;
    migrate_to(&conn, DATABASE_VERSION)?;
    let mut result = Vec::new();
    for data in load_habits(&conn)? {
        let habit = data.to_habit()?;
        let entries = match data.id {
            Some(id) => load_entries(&conn, id)?,
            None => Vec::new(),
        };
        result.push(LoopDbHabit { habit, entries });
    }
    Ok(result)
}

/// What happens to one habit of the file.
#[derive(Clone, Debug, PartialEq)]
pub enum HabitChange {
    /// No habit with this UUID exists yet: create it. `position` is already
    /// the list size at that point (upstream `HabitList.add`).
    Create(Habit),
    /// Replace every field of the habit with this UUID (upstream
    /// `EditHabitCommand`), `position` and reminder included.
    Update(Habit),
}

impl HabitChange {
    pub fn habit(&self) -> &Habit {
        match self {
            HabitChange::Create(h) | HabitChange::Update(h) => h,
        }
    }
}

/// One step of an [`ImportPlan`].
#[derive(Clone, Debug, PartialEq)]
pub struct HabitImport {
    pub change: HabitChange,
    /// Entries to write into the habit's original entries, in order; each
    /// replaces whatever is stored on its date (upstream
    /// `SQLiteEntryList.add`). Only entries that differ from the current
    /// value or notes are listed. Existing entries on other dates stay.
    pub entries: Vec<Entry>,
}

/// The effect of importing a Loop `.db` file into a habit list. Steps must be
/// applied **in order**: a later step can update a habit an earlier step
/// created (duplicate UUIDs in the file).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ImportPlan {
    pub habits: Vec<HabitImport>,
}

impl ImportPlan {
    /// Applies the plan to an in-memory habit list the way upstream mutates
    /// its `HabitList`: creates are appended, updates replace the habit
    /// definition in place, entries are added on top of the existing ones.
    ///
    /// # Panics
    /// If an [`HabitChange::Update`] names a UUID that is not in `habits`,
    /// i.e. the plan was computed against a different list.
    pub fn apply(&self, habits: &mut Vec<(Habit, EntryList)>) {
        for step in &self.habits {
            let index = match &step.change {
                HabitChange::Create(habit) => {
                    habits.push((habit.clone(), EntryList::new()));
                    habits.len() - 1
                }
                HabitChange::Update(habit) => {
                    let index = habits
                        .iter()
                        .position(|(h, _)| h.uuid == habit.uuid)
                        .expect("ImportPlan::apply: updated habit is not in the list");
                    habits[index].0 = habit.clone();
                    index
                }
            };
            for entry in &step.entries {
                habits[index].1.add(entry.clone());
            }
        }
    }

    pub fn created(&self) -> impl Iterator<Item = &Habit> {
        self.habits.iter().filter_map(|s| match &s.change {
            HabitChange::Create(h) => Some(h),
            HabitChange::Update(_) => None,
        })
    }

    pub fn updated(&self) -> impl Iterator<Item = &Habit> {
        self.habits.iter().filter_map(|s| match &s.change {
            HabitChange::Update(h) => Some(h),
            HabitChange::Create(_) => None,
        })
    }
}

/// The entries of one habit while the plan is being built: the existing
/// list plus everything planned so far.
struct WorkingEntries<'a> {
    base: Option<&'a EntryList>,
    overlay: HashMap<LocalDate, (i32, String)>,
}

impl WorkingEntries<'_> {
    fn differs(&self, entry: &Entry) -> bool {
        match self.overlay.get(&entry.date) {
            Some((value, notes)) => *value != entry.value || *notes != entry.notes,
            None => {
                let current = self.base.map_or_else(
                    || Entry::new(entry.date, Entry::UNKNOWN),
                    |b| b.get(entry.date),
                );
                current.value != entry.value || current.notes != entry.notes
            }
        }
    }

    fn add(&mut self, entry: &Entry) {
        self.overlay
            .insert(entry.date, (entry.value, entry.notes.clone()));
    }
}

/// Plans the import of already-read file contents into `existing` (the
/// current habits with their original entries). See the module docs for the
/// merge rules.
pub fn plan_import(file: &[LoopDbHabit], existing: &[(Habit, EntryList)]) -> ImportPlan {
    let mut by_uuid: HashMap<&str, usize> = HashMap::new();
    let mut working: Vec<WorkingEntries<'_>> = Vec::new();
    for (habit, entries) in existing {
        by_uuid.entry(habit.uuid.as_str()).or_insert(working.len());
        working.push(WorkingEntries {
            base: Some(entries),
            overlay: HashMap::new(),
        });
    }
    let mut plan = ImportPlan::default();
    for item in file {
        let uuid = item.habit.uuid.as_str();
        let (change, slot) = match by_uuid.get(uuid) {
            Some(&slot) => (HabitChange::Update(item.habit.clone()), slot),
            None => {
                // HabitList.add: the new habit's position is the list size.
                let slot = working.len();
                let mut habit = item.habit.clone();
                habit.position = i32::try_from(slot).unwrap_or(i32::MAX);
                working.push(WorkingEntries {
                    base: None,
                    overlay: HashMap::new(),
                });
                by_uuid.insert(uuid, slot);
                (HabitChange::Create(habit), slot)
            }
        };
        let mut entries = Vec::new();
        for entry in &item.entries {
            if working[slot].differs(entry) {
                working[slot].add(entry);
                entries.push(entry.clone());
            }
        }
        plan.habits.push(HabitImport { change, entries });
    }
    plan
}

/// Upstream `LoopDBImporter` (via `GenericImporter`): checks the file, reads
/// it and plans its merge into `existing`. Fails without a partial result.
pub fn import_loop_db(path: &Path, existing: &[(Habit, EntryList)]) -> Result<ImportPlan> {
    let file = read_loop_db(path)?;
    Ok(plan_import(&file, existing))
}
