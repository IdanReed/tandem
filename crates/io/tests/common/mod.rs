//! Shared helpers for the integration tests (upstream `BaseUnitTest`).
#![allow(dead_code)]

use std::path::{Path, PathBuf};

use rusqlite::Connection;

pub mod csv_fixture;

/// `fixtures/upstream/<rel>` (upstream `uhabits-core/assets/test/<rel>`).
pub fn fixture(rel: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/upstream")
        .join(rel)
}

/// Upstream `openDatabaseResource`: the fixture copied, then opened. Here the
/// copy is in memory, so the fixture is never modified.
pub fn open_fixture_db(rel: &str) -> Connection {
    habits_io::open_copy_in_memory(&fixture(rel)).expect("open fixture database")
}

/// Upstream `copyResourceToTempFile`.
pub fn copy_fixture_to_temp(rel: &str, dir: &tempfile::TempDir) -> PathBuf {
    let dst = dir.path().join(Path::new(rel).file_name().unwrap());
    std::fs::copy(fixture(rel), &dst).expect("copy fixture");
    dst
}

pub fn count(conn: &Connection, sql: &str) -> i64 {
    conn.query_row(sql, [], |row| row.get(0)).unwrap()
}

/// `(type, name, tbl_name, sql)` of every schema object except Android's
/// `android_metadata`, sorted by type and name.
pub fn schema(conn: &Connection) -> Vec<(String, String, String, Option<String>)> {
    let mut stmt = conn
        .prepare(
            "select type, name, tbl_name, sql from sqlite_master \
             where name != 'android_metadata' order by type, name",
        )
        .unwrap();
    stmt.query_map([], |row| {
        Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
    })
    .unwrap()
    .map(Result::unwrap)
    .collect()
}
