//! Port of `HabitData` / `HabitRepository` / `EntryRepository` (the `Habits`
//! and `Repetitions` rows of a v26 database) and of
//! `SQLiteHabitList.copyFrom` / `copyTo`, which map rows to habits.

use habits_domain::{
    Entry, Frequency, Habit, HabitType, LocalDate, PaletteColor, Reminder, TargetType, WeekdayList,
};
use rusqlite::{Connection, params};

use crate::error::{Error, Result};
use crate::sqlite::{int_or_null, long_or_null, real_or_null, text_or_null};

/// One `Habits` row, as upstream's `HabitData`.
#[derive(Clone, Debug, PartialEq)]
pub struct HabitData {
    pub id: Option<i64>,
    pub name: String,
    pub description: String,
    pub question: String,
    pub freq_num: i32,
    pub freq_den: i32,
    pub color: i32,
    pub position: i32,
    pub reminder_hour: Option<i32>,
    pub reminder_min: Option<i32>,
    pub reminder_days: i32,
    pub highlight: i32,
    pub archived: i32,
    pub habit_type: i32,
    pub target_value: f64,
    pub target_type: i32,
    pub unit: String,
    pub uuid: Option<String>,
    pub category: String,
}

/// Upstream's constructor defaults (frequency 1/1, everything else empty).
impl Default for HabitData {
    fn default() -> Self {
        HabitData {
            id: None,
            name: String::new(),
            description: String::new(),
            question: String::new(),
            freq_num: 1,
            freq_den: 1,
            color: 0,
            position: 0,
            reminder_hour: None,
            reminder_min: None,
            reminder_days: 0,
            highlight: 0,
            archived: 0,
            habit_type: 0,
            target_value: 0.0,
            target_type: 0,
            unit: String::new(),
            uuid: None,
            category: String::new(),
        }
    }
}

impl HabitData {
    /// `SQLiteHabitList.copyFrom(habit)` (with `id = null`).
    pub fn from_habit(habit: &Habit) -> Self {
        HabitData {
            id: None,
            name: habit.name.clone(),
            description: habit.description.clone(),
            question: habit.question.clone(),
            freq_num: habit.frequency.numerator,
            freq_den: habit.frequency.denominator,
            color: habit.color.0,
            position: habit.position,
            reminder_hour: habit.reminder.map(|r| r.hour),
            reminder_min: habit.reminder.map(|r| r.minute),
            reminder_days: habit.reminder.map_or(0, |r| r.days.to_packed()),
            highlight: 0,
            archived: i32::from(habit.archived),
            habit_type: habit.habit_type as i32,
            target_value: habit.target_value,
            target_type: habit.target_type as i32,
            unit: habit.unit.clone(),
            uuid: Some(habit.uuid.clone()),
            category: habit.category.clone(),
        }
    }

    /// `SQLiteHabitList.copyTo(data, freshHabit)`. A reminder is set only when
    /// both hour and minute are present; `highlight` is dropped.
    pub fn to_habit(&self) -> Result<Habit> {
        let habit_id = self.id.unwrap_or(-1);
        let uuid = self.uuid.clone().ok_or(Error::MissingUuid { habit_id })?;
        let habit_type = HabitType::from_i32(self.habit_type).ok_or(Error::InvalidHabitType {
            habit_id,
            value: self.habit_type,
        })?;
        let target_type =
            TargetType::from_i32(self.target_type).ok_or(Error::InvalidTargetType {
                habit_id,
                value: self.target_type,
            })?;
        let reminder = match (self.reminder_hour, self.reminder_min) {
            (Some(hour), Some(minute)) => Some(Reminder {
                hour,
                minute,
                days: WeekdayList::from_packed(self.reminder_days),
            }),
            _ => None,
        };
        Ok(Habit {
            uuid,
            name: self.name.clone(),
            question: self.question.clone(),
            description: self.description.clone(),
            category: self.category.clone(),
            color: PaletteColor(self.color),
            frequency: Frequency::new(self.freq_num, self.freq_den),
            habit_type,
            target_type,
            target_value: self.target_value,
            unit: self.unit.clone(),
            archived: self.archived != 0,
            position: self.position,
            reminder,
        })
    }
}

const SELECT_HABITS: &str = "SELECT id, name, description, question, freq_num, freq_den, color, \
     position, reminder_hour, reminder_min, reminder_days, highlight, \
     archived, type, target_value, target_type, unit, uuid, category \
     FROM Habits ORDER BY position";

const INSERT_HABIT: &str = "INSERT INTO Habits(name, description, question, freq_num, freq_den, \
     color, position, reminder_hour, reminder_min, reminder_days, \
     highlight, archived, type, target_value, target_type, unit, uuid, category) \
     VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)";

const INSERT_HABIT_WITH_ID: &str = "INSERT INTO Habits(id, name, description, question, freq_num, freq_den, \
     color, position, reminder_hour, reminder_min, reminder_days, \
     highlight, archived, type, target_value, target_type, unit, uuid, category) \
     VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)";

const SELECT_REPETITIONS: &str =
    "SELECT timestamp, value, notes FROM Repetitions WHERE habit = ? ORDER BY timestamp DESC";

const INSERT_REPETITION: &str =
    "INSERT INTO Repetitions(habit, timestamp, value, notes) VALUES (?, ?, ?, ?)";

/// `LoopDBImporter.loadHabits`: every `Habits` row ordered by `position`,
/// with upstream's defaults for NULL columns. A NULL `category` reads as `""`
/// (upstream's non-null `getText` would throw; the v26 column is
/// `not null default ''`, so only hand-made files hit this).
pub fn load_habits(conn: &Connection) -> Result<Vec<HabitData>> {
    let mut stmt = conn.prepare(SELECT_HABITS)?;
    let mut rows = stmt.query([])?;
    let mut result = Vec::new();
    while let Some(row) = rows.next()? {
        result.push(HabitData {
            id: long_or_null(row, 0)?,
            name: text_or_null(row, 1)?.unwrap_or_default(),
            description: text_or_null(row, 2)?.unwrap_or_default(),
            question: text_or_null(row, 3)?.unwrap_or_default(),
            freq_num: int_or_null(row, 4)?.unwrap_or(1),
            freq_den: int_or_null(row, 5)?.unwrap_or(1),
            color: int_or_null(row, 6)?.unwrap_or(0),
            position: int_or_null(row, 7)?.unwrap_or(0),
            reminder_hour: int_or_null(row, 8)?,
            reminder_min: int_or_null(row, 9)?,
            reminder_days: int_or_null(row, 10)?.unwrap_or(0),
            highlight: int_or_null(row, 11)?.unwrap_or(0),
            archived: int_or_null(row, 12)?.unwrap_or(0),
            habit_type: int_or_null(row, 13)?.unwrap_or(0),
            target_value: real_or_null(row, 14)?.unwrap_or(0.0),
            target_type: int_or_null(row, 15)?.unwrap_or(0),
            unit: text_or_null(row, 16)?.unwrap_or_default(),
            uuid: text_or_null(row, 17)?,
            category: text_or_null(row, 18)?.unwrap_or_default(),
        });
    }
    Ok(result)
}

/// The repetitions of one habit as `LoopDBImporter` reads them: newest
/// timestamp first, rows with a NULL timestamp or value skipped, NULL notes
/// as `""`, timestamps floored to their UTC day.
pub fn load_entries(conn: &Connection, habit_id: i64) -> Result<Vec<Entry>> {
    let mut stmt = conn.prepare(SELECT_REPETITIONS)?;
    let mut rows = stmt.query([habit_id])?;
    let mut result = Vec::new();
    while let Some(row) = rows.next()? {
        let Some(timestamp) = long_or_null(row, 0)? else {
            continue;
        };
        let Some(value) = int_or_null(row, 1)? else {
            continue;
        };
        let notes = text_or_null(row, 2)?.unwrap_or_default();
        let date = LocalDate::try_from_unix_time_ms(timestamp).ok_or(Error::InvalidTimestamp {
            habit_id,
            timestamp,
        })?;
        result.push(Entry::with_notes(date, value, notes));
    }
    Ok(result)
}

/// `HabitRepository.insert`: with `data.id` set, the row gets that id;
/// otherwise SQLite assigns the next one. Returns the row's id.
pub fn insert_habit(conn: &Connection, data: &HabitData) -> Result<i64> {
    let columns = params![
        data.name,
        data.description,
        data.question,
        data.freq_num,
        data.freq_den,
        data.color,
        data.position,
        data.reminder_hour,
        data.reminder_min,
        data.reminder_days,
        data.highlight,
        data.archived,
        data.habit_type,
        data.target_value,
        data.target_type,
        data.unit,
        data.uuid,
        data.category,
    ];
    match data.id {
        Some(id) => {
            let mut with_id: Vec<&dyn rusqlite::ToSql> = vec![&id];
            with_id.extend_from_slice(columns);
            conn.execute(INSERT_HABIT_WITH_ID, with_id.as_slice())?;
            Ok(id)
        }
        None => {
            conn.execute(INSERT_HABIT, columns)?;
            Ok(conn.last_insert_rowid())
        }
    }
}

/// `EntryRepository.insert` (what `SQLiteEntryList.add` writes).
pub fn insert_entry(conn: &Connection, habit_id: i64, entry: &Entry) -> Result<()> {
    conn.execute(
        INSERT_REPETITION,
        params![
            habit_id,
            entry.date.unix_time_ms(),
            entry.value,
            entry.notes
        ],
    )?;
    Ok(())
}
