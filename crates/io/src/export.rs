//! Loop `.db` export: the file upstream's "Export full backup" produces.
//!
//! Upstream exports by copying its live database file
//! (`DatabaseUtils.saveDatabaseCopy`). That file was created by
//! `HabitsDatabaseOpener.onCreate` (an empty database at version 8, then
//! migrations 09–26) and filled through `HabitRepository.insert` and
//! `EntryRepository.insert`. This module builds the same file from scratch:
//! the schema comes from running the same migration scripts through the same
//! parser, so `sqlite_master` (tables, columns, defaults, indexes, the unused
//! `Events` table) matches byte for byte, and `user_version` is 26.
//!
//! Not written: Android's `android_metadata` table, which the Android
//! framework adds by itself whenever it opens a database.

use std::fs;
use std::path::{Path, PathBuf};

use habits_domain::{EntryList, Habit};
use rusqlite::Connection;

use crate::error::Result;
use crate::habit_data::{HabitData, insert_entry, insert_habit};
use crate::migrations::open_empty_in_memory;
use crate::sqlite::copy_database;

/// Builds a v26 Loop database in memory holding `habits`. Habits get ids
/// `1..=n` in slice order and keep their `position`; each habit's stored
/// entries (`EntryList::get_known`, placeholders included) become
/// `Repetitions` rows, oldest first.
pub fn build_loop_db(habits: &[(Habit, EntryList)]) -> Result<Connection> {
    let conn = open_empty_in_memory()?;
    let tx = conn.unchecked_transaction()?;
    for (habit, entries) in habits {
        let id = insert_habit(&tx, &HabitData::from_habit(habit))?;
        for entry in entries.get_known().iter().rev() {
            insert_entry(&tx, id, entry)?;
        }
    }
    tx.commit()?;
    Ok(conn)
}

/// Writes `habits` to a Loop `.db` file at `path` that upstream's
/// `LoopDBImporter` (and this crate's [`crate::import_loop_db`]) can import.
/// The file is written next to `path` first and renamed into place, so an
/// existing file is replaced atomically.
pub fn export_loop_db(path: &Path, habits: &[(Habit, EntryList)]) -> Result<()> {
    let conn = build_loop_db(habits)?;
    let tmp = temp_path(path);
    let _ = fs::remove_file(&tmp);
    let written = write_connection(&conn, &tmp).and_then(|()| Ok(fs::rename(&tmp, path)?));
    if written.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    written
}

fn temp_path(path: &Path) -> PathBuf {
    let mut name = path
        .file_name()
        .map(|n| n.to_os_string())
        .unwrap_or_default();
    name.push(".tmp");
    path.with_file_name(name)
}

/// Copies an in-memory database to a fresh file through SQLite's backup API.
fn write_connection(conn: &Connection, path: &Path) -> Result<()> {
    let mut dst = Connection::open(path)?;
    copy_database(conn, &mut dst)?;
    dst.close().map_err(|(_, e)| e)?;
    Ok(())
}
