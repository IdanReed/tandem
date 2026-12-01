//! Upstream's schema migrations (`uhabits-core/assets/main/migrations/NN.sql`,
//! embedded verbatim) and its runner (`Database.migrateTo` in
//! `org.isoron.platform.io.Database`).

use rusqlite::Connection;
use rusqlite::config::DbConfig;

use crate::error::{Error, Result};
use crate::sql_parser;

/// Upstream `DATABASE_VERSION` (`Constants.kt`).
pub const DATABASE_VERSION: i32 = 26;

/// The version Android's `HabitsDatabaseOpener.onCreate` stamps on an empty
/// database before migrating it. Anything older has no migration path and is
/// rejected with `UnsupportedDatabaseVersionException`.
pub const MIN_DATABASE_VERSION: i32 = 8;

const MIGRATIONS: [&str; 18] = [
    include_str!("../migrations/09.sql"),
    include_str!("../migrations/10.sql"),
    include_str!("../migrations/11.sql"),
    include_str!("../migrations/12.sql"),
    include_str!("../migrations/13.sql"),
    include_str!("../migrations/14.sql"),
    include_str!("../migrations/15.sql"),
    include_str!("../migrations/16.sql"),
    include_str!("../migrations/17.sql"),
    include_str!("../migrations/18.sql"),
    include_str!("../migrations/19.sql"),
    include_str!("../migrations/20.sql"),
    include_str!("../migrations/21.sql"),
    include_str!("../migrations/22.sql"),
    include_str!("../migrations/23.sql"),
    include_str!("../migrations/24.sql"),
    include_str!("../migrations/25.sql"),
    include_str!("../migrations/26.sql"),
];

/// The script that upgrades a database from `version - 1` to `version`.
pub fn migration_sql(version: i32) -> Option<&'static str> {
    let index = usize::try_from(version - (MIN_DATABASE_VERSION + 1)).ok()?;
    MIGRATIONS.get(index).copied()
}

/// Makes a rusqlite connection behave like the SQLite builds upstream runs on
/// (Android framework SQLite, sqlite-jdbc):
///
/// - foreign keys **off** until migration 22 turns them on (libsqlite3-sys's
///   bundled build defaults them on);
/// - double-quoted string literals allowed, which migrations 18 and 23 use
///   (`default ""`, `set description = ""`).
pub fn configure_connection(conn: &Connection) -> Result<()> {
    conn.execute_batch("PRAGMA foreign_keys = OFF")?;
    conn.set_db_config(DbConfig::SQLITE_DBCONFIG_DQS_DDL, true)?;
    conn.set_db_config(DbConfig::SQLITE_DBCONFIG_DQS_DML, true)?;
    Ok(())
}

/// Upstream `Database.getVersion`: `PRAGMA user_version`.
pub fn get_version(conn: &Connection) -> Result<i32> {
    Ok(conn.pragma_query_value(None, "user_version", |row| row.get(0))?)
}

/// Upstream `Database.setVersion`.
pub fn set_version(conn: &Connection, version: i32) -> Result<()> {
    conn.pragma_update(None, "user_version", version)?;
    Ok(())
}

/// Upstream `Database.run`: prepare, step once, finalize.
fn run(conn: &Connection, sql: &str) -> Result<()> {
    let mut stmt = conn.prepare(sql)?;
    let mut rows = stmt.raw_query();
    rows.next()?;
    Ok(())
}

/// Upstream `Database.migrateTo`: runs every migration after the current
/// `user_version` up to `target`, one script at a time, bumping
/// `user_version` after each. A database already at or past `target` is left
/// alone.
///
/// Errors with [`Error::UnsupportedDatabaseVersion`] when the current version
/// is older than [`MIN_DATABASE_VERSION`] or a script is missing (upstream's
/// core runner fails there on the missing `NN.sql` resource; the Android
/// opener throws `UnsupportedDatabaseVersionException`).
pub fn migrate_to(conn: &Connection, target: i32) -> Result<()> {
    let current = get_version(conn)?;
    if current >= target {
        return Ok(());
    }
    if current < MIN_DATABASE_VERSION {
        return Err(Error::UnsupportedDatabaseVersion(current));
    }
    for version in (current + 1)..=target {
        let sql = migration_sql(version).ok_or(Error::UnsupportedDatabaseVersion(current))?;
        for command in sql_parser::parse(sql) {
            run(conn, &command)?;
        }
        set_version(conn, version)?;
    }
    Ok(())
}

/// Builds the current schema in an empty database exactly like the upstream
/// app does for a fresh install (`HabitsDatabaseOpener.onCreate`: version 8,
/// then every migration up to [`DATABASE_VERSION`]). This is also how
/// upstream's tests make a database (`TestDatabaseHelper.createEmptyDatabase`).
pub fn create_empty_database(conn: &Connection) -> Result<()> {
    set_version(conn, MIN_DATABASE_VERSION)?;
    migrate_to(conn, DATABASE_VERSION)
}

/// A fresh in-memory database at [`DATABASE_VERSION`].
pub fn open_empty_in_memory() -> Result<Connection> {
    let conn = Connection::open_in_memory()?;
    configure_connection(&conn)?;
    create_empty_database(&conn)?;
    Ok(conn)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_version_has_a_script() {
        assert_eq!(migration_sql(8), None);
        for v in 9..=DATABASE_VERSION {
            assert!(migration_sql(v).is_some(), "missing {v:02}.sql");
        }
        assert_eq!(migration_sql(DATABASE_VERSION + 1), None);
        assert!(migration_sql(9).unwrap().contains("create table Habits"));
        assert!(migration_sql(26).unwrap().contains("category"));
    }
}
