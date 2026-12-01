//! Loop Habit Tracker file formats, ported from uhabits-core @ `82c1ff28`:
//!
//! - Loop `.db` import ([`import_loop_db`], upstream `LoopDBImporter`): reads
//!   any schema version from 8 to 26 by running upstream's own migration
//!   scripts on an in-memory copy, then plans a merge by UUID against the
//!   caller's habits ([`ImportPlan`]). Storage stays with the caller.
//! - Loop `.db` export ([`export_loop_db`]): a v26 file with the exact schema
//!   a fresh upstream install has, which upstream can import.
//! - CSV export ([`write_csv_archive`], upstream `HabitsCSVExporter`): takes
//!   already computed entries and scores; computes nothing.
//!
//! See `docs/io.md` for the API contract and upstream's merge semantics.

pub mod csv;
pub mod error;
pub mod export;
pub mod habit_data;
pub mod import;
pub mod java_format;
pub mod migrations;
pub mod sql_parser;
mod sqlite;

pub use csv::{
    CsvFile, csv_archive_file_name, csv_export_files, write_csv_archive, write_habits_csv,
};
pub use error::{Error, Result};
pub use export::{build_loop_db, export_loop_db};
pub use import::{
    HabitChange, HabitImport, ImportPlan, LoopDbHabit, can_handle_loop_db, import_loop_db,
    is_sqlite3_file, plan_import, read_loop_db,
};
pub use migrations::{DATABASE_VERSION, MIN_DATABASE_VERSION, migrate_to};
pub use sqlite::open_copy_in_memory;
