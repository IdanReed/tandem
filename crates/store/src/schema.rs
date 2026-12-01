//! Connection setup and `PRAGMA user_version` migrations.
//!
//! Each database kind (device, server) has its own `application_id`, so a
//! device file is never opened as a server database or the other way round,
//! and its own ordered list of migrations. Migration `i` (0-based) moves the
//! schema from `user_version = i` to `i + 1` inside one transaction.

use rusqlite::Connection;

use crate::{Error, Result};

/// Which database a connection holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Device,
    Server,
}

impl Kind {
    /// `PRAGMA application_id`: "HBDV" / "HBSV".
    fn application_id(self) -> i32 {
        match self {
            Kind::Device => 0x4842_4456,
            Kind::Server => 0x4842_5356,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Kind::Device => "device",
            Kind::Server => "server",
        }
    }

    const fn migrations(self) -> &'static [&'static str] {
        match self {
            Kind::Device => DEVICE_MIGRATIONS,
            Kind::Server => SERVER_MIGRATIONS,
        }
    }

    /// Device commits survive an app crash; the server's must also survive
    /// power loss, because a 2xx sync response promises durability.
    fn synchronous(self) -> &'static str {
        match self {
            Kind::Device => "NORMAL",
            Kind::Server => "FULL",
        }
    }
}

/// Latest schema version for `kind`.
pub(crate) const fn latest_version(kind: Kind) -> i64 {
    kind.migrations().len() as i64
}

/// Pragmas, kind check and migrations. `file` is false for in-memory databases
/// (WAL does not apply to them).
pub(crate) fn prepare(conn: &mut Connection, kind: Kind, file: bool) -> Result<()> {
    conn.busy_timeout(std::time::Duration::from_secs(5))?;
    conn.execute_batch(&format!(
        "PRAGMA foreign_keys = ON;
         PRAGMA temp_store = MEMORY;
         PRAGMA synchronous = {};",
        kind.synchronous()
    ))?;
    if file {
        let mode: String = conn.query_row("PRAGMA journal_mode = WAL", [], |r| r.get(0))?;
        if !mode.eq_ignore_ascii_case("wal") {
            return Err(Error::Invalid(format!(
                "could not enable WAL (journal_mode is {mode})"
            )));
        }
    }
    migrate(conn, kind)
}

fn migrate(conn: &mut Connection, kind: Kind) -> Result<()> {
    let app_id: i32 = conn.query_row("PRAGMA application_id", [], |r| r.get(0))?;
    let version: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    if app_id != kind.application_id() && (app_id != 0 || version != 0) {
        return Err(Error::Invalid(format!(
            "not a habits {} database (application_id {app_id:#x}, user_version {version})",
            kind.name()
        )));
    }
    let migrations = kind.migrations();
    if version > migrations.len() as i64 {
        return Err(Error::Invalid(format!(
            "{} database schema version {version} is newer than this build supports ({})",
            kind.name(),
            migrations.len()
        )));
    }
    for (i, sql) in migrations.iter().enumerate().skip(version as usize) {
        let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Exclusive)?;
        tx.execute_batch(sql)?;
        tx.execute_batch(&format!(
            "PRAGMA application_id = {}; PRAGMA user_version = {};",
            kind.application_id(),
            i + 1
        ))?;
        tx.commit()?;
    }
    Ok(())
}

/// Device schema. HLCs are stored as three integer columns; the node (a
/// `u64`) is stored bit-cast to `i64` and compared in Rust, never in SQL.
const DEVICE_MIGRATIONS: &[&str] = &[
    // v1
    "CREATE TABLE meta (
         id          INTEGER PRIMARY KEY CHECK (id = 1),
         node        INTEGER NOT NULL,
         hlc_wall    INTEGER NOT NULL,
         hlc_counter INTEGER NOT NULL,
         cursor      INTEGER NOT NULL
     ) STRICT;
     CREATE TABLE habit_registers (
         habit       TEXT NOT NULL,
         field       TEXT NOT NULL,
         value       TEXT NOT NULL,
         hlc_wall    INTEGER NOT NULL,
         hlc_counter INTEGER NOT NULL,
         hlc_node    INTEGER NOT NULL,
         PRIMARY KEY (habit, field)
     ) STRICT, WITHOUT ROWID;
     CREATE TABLE entries (
         habit         TEXT NOT NULL,
         day           INTEGER NOT NULL,
         value         INTEGER NOT NULL,
         value_wall    INTEGER NOT NULL,
         value_counter INTEGER NOT NULL,
         value_node    INTEGER NOT NULL,
         notes         TEXT NOT NULL,
         notes_wall    INTEGER NOT NULL,
         notes_counter INTEGER NOT NULL,
         notes_node    INTEGER NOT NULL,
         PRIMARY KEY (habit, day)
     ) STRICT, WITHOUT ROWID;
     CREATE TABLE outbox (
         id     INTEGER PRIMARY KEY AUTOINCREMENT,
         change TEXT NOT NULL
     ) STRICT;
     CREATE TABLE prefs (
         key   TEXT PRIMARY KEY,
         value TEXT NOT NULL
     ) STRICT, WITHOUT ROWID;",
    // v2: the server database the cursor belongs to (ADR 0004 amendment);
    // empty until the first response that names one.
    "ALTER TABLE meta ADD COLUMN server_id TEXT NOT NULL DEFAULT '';",
];

/// Server schema: the device's register tables keyed by `user_id`, plus users
/// and the per-user change log.
const SERVER_MIGRATIONS: &[&str] = &[
    // v1
    "CREATE TABLE users (
         id         INTEGER PRIMARY KEY,
         sub        TEXT NOT NULL UNIQUE,
         username   TEXT NOT NULL,
         email      TEXT NOT NULL,
         seq        INTEGER NOT NULL DEFAULT 0
     ) STRICT;
     CREATE TABLE habit_registers (
         user_id     INTEGER NOT NULL REFERENCES users (id),
         habit       TEXT NOT NULL,
         field       TEXT NOT NULL,
         value       TEXT NOT NULL,
         hlc_wall    INTEGER NOT NULL,
         hlc_counter INTEGER NOT NULL,
         hlc_node    INTEGER NOT NULL,
         PRIMARY KEY (user_id, habit, field)
     ) STRICT, WITHOUT ROWID;
     CREATE TABLE entries (
         user_id       INTEGER NOT NULL REFERENCES users (id),
         habit         TEXT NOT NULL,
         day           INTEGER NOT NULL,
         value         INTEGER NOT NULL,
         value_wall    INTEGER NOT NULL,
         value_counter INTEGER NOT NULL,
         value_node    INTEGER NOT NULL,
         notes         TEXT NOT NULL,
         notes_wall    INTEGER NOT NULL,
         notes_counter INTEGER NOT NULL,
         notes_node    INTEGER NOT NULL,
         PRIMARY KEY (user_id, habit, day)
     ) STRICT, WITHOUT ROWID;
     CREATE TABLE changes (
         user_id  INTEGER NOT NULL REFERENCES users (id),
         seq      INTEGER NOT NULL,
         habit    TEXT NOT NULL,
         register TEXT NOT NULL,
         change   TEXT NOT NULL,
         PRIMARY KEY (user_id, seq)
     ) STRICT, WITHOUT ROWID;
     CREATE UNIQUE INDEX changes_by_register ON changes (user_id, habit, register);",
    // v2 (ADR 0004 amendment): the database's identity, sent with every sync
    // response, and whether a server process has it open. The row is written
    // by `ServerStore::init` with a random id.
    "CREATE TABLE meta (
         id        INTEGER PRIMARY KEY CHECK (id = 1),
         server_id TEXT NOT NULL,
         serving   INTEGER NOT NULL DEFAULT 0
     ) STRICT;",
];
