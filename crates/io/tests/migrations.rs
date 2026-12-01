//! Ports of upstream `MigrationTest`, `Version22Test`, `Version23Test` and
//! `Version26Test`, plus checks of the migration runner on the Loop fixtures.

mod common;

use common::{count, fixture, open_fixture_db, schema};
use habits_io::migrations::{
    DATABASE_VERSION, create_empty_database, get_version, migrate_to, open_empty_in_memory,
    set_version,
};
use habits_io::{Error, open_copy_in_memory};
use rusqlite::Connection;

fn assert_constraint_error(result: rusqlite::Result<usize>) {
    let err = result.expect_err("statement should violate a constraint");
    let message = err.to_string();
    assert!(
        message.contains("constraint"),
        "unexpected error: {message}"
    );
}

// ---- MigrationTest -------------------------------------------------------

#[test]
fn migration_test_migrate_from_scratch() {
    let db = open_empty_in_memory().unwrap();
    assert_eq!(get_version(&db).unwrap(), 26);
    db.execute(
        "insert into Habits(name, freq_num, freq_den, color, position, archived, type)
         values ('Test', 1, 1, 0, 0, 0, 0)",
        [],
    )
    .unwrap();
    db.execute(
        "insert into Repetitions(habit, timestamp, value) values (1, 1000000, 2)",
        [],
    )
    .unwrap();
    let name: String = db
        .query_row("select name from Habits where id = 1", [], |r| r.get(0))
        .unwrap();
    assert_eq!(name, "Test");
}

#[test]
fn migration_test_migrate_idempotent() {
    let db = open_empty_in_memory().unwrap();
    let version = get_version(&db).unwrap();
    let before = schema(&db);
    migrate_to(&db, version).unwrap();
    assert_eq!(get_version(&db).unwrap(), version);
    assert_eq!(schema(&db), before);
}

// ---- Version22Test (fixture databases/021.db) -----------------------------

fn db021() -> Connection {
    open_fixture_db("databases/021.db")
}

#[test]
fn version22_keep_valid_reps() {
    let db = db021();
    assert_eq!(count(&db, "select count(*) from repetitions"), 3);
    migrate_to(&db, 22).unwrap();
    assert_eq!(count(&db, "select count(*) from repetitions"), 3);
}

#[test]
fn version22_remove_reps_with_invalid_id() {
    let db = db021();
    db.execute(
        "insert into Repetitions(habit, timestamp, value) values (99999, 100, 2)",
        [],
    )
    .unwrap();
    let sql = "select count(*) from repetitions where habit = 99999";
    assert_eq!(count(&db, sql), 1);
    migrate_to(&db, 22).unwrap();
    assert_eq!(count(&db, sql), 0);
}

#[test]
fn version22_disallow_new_reps_with_invalid_ref() {
    let db = db021();
    migrate_to(&db, 22).unwrap();
    assert_constraint_error(db.execute(
        "insert into Repetitions(habit, timestamp, value) values (99999, 100, 2)",
        [],
    ));
}

#[test]
fn version22_remove_repetitions_with_null_timestamp() {
    let db = db021();
    db.execute("insert into repetitions(habit, value) values (0, 2)", [])
        .unwrap();
    let sql = "select count(*) from repetitions where timestamp is null";
    assert_eq!(count(&db, sql), 1);
    migrate_to(&db, 22).unwrap();
    assert_eq!(count(&db, sql), 0);
}

#[test]
fn version22_disallow_null_timestamp() {
    let db = db021();
    migrate_to(&db, 22).unwrap();
    assert_constraint_error(db.execute("insert into Repetitions(habit, value) values (0, 2)", []));
}

#[test]
fn version22_remove_repetitions_with_null_habit() {
    let db = db021();
    db.execute(
        "insert into repetitions(timestamp, value) values (0, 2)",
        [],
    )
    .unwrap();
    let sql = "select count(*) from repetitions where habit is null";
    assert_eq!(count(&db, sql), 1);
    migrate_to(&db, 22).unwrap();
    assert_eq!(count(&db, sql), 0);
}

#[test]
fn version22_disallow_null_habit() {
    let db = db021();
    migrate_to(&db, 22).unwrap();
    assert_constraint_error(db.execute(
        "insert into Repetitions(timestamp, value) values (5, 2)",
        [],
    ));
}

#[test]
fn version22_remove_duplicate_repetitions() {
    let db = db021();
    for value in [2, 5, 10] {
        db.execute(
            "insert into repetitions(habit, timestamp, value)values (0, 100, ?)",
            [value],
        )
        .unwrap();
    }
    let sql = "select count(*) from repetitions where timestamp=100 and habit=0";
    assert_eq!(count(&db, sql), 3);
    migrate_to(&db, 22).unwrap();
    assert_eq!(count(&db, sql), 1);
}

#[test]
fn version22_disallow_new_duplicate_timestamps() {
    let db = db021();
    migrate_to(&db, 22).unwrap();
    db.execute(
        "insert into repetitions(habit, timestamp, value)values (0, 100, 2)",
        [],
    )
    .unwrap();
    assert_constraint_error(db.execute(
        "insert into repetitions(habit, timestamp, value)values (0, 100, 5)",
        [],
    ));
}

// ---- Version23Test (fixture databases/022.db) -----------------------------

fn db022() -> Connection {
    open_fixture_db("databases/022.db")
}

fn column(db: &Connection, sql: &str) -> Vec<Option<String>> {
    let mut stmt = db.prepare(sql).unwrap();
    stmt.query_map([], |r| r.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect()
}

#[test]
fn version23_creates_question_column() {
    let db = db022();
    migrate_to(&db, 23).unwrap();
    db.prepare("select question from Habits").unwrap();
}

#[test]
fn version23_moves_description_to_question_column() {
    let db = db022();
    let descriptions = column(&db, "select description from Habits");
    migrate_to(&db, 23).unwrap();
    let questions = column(&db, "select question from Habits");
    assert_eq!(descriptions.len(), 2);
    for (d, q) in descriptions.iter().zip(&questions) {
        assert_eq!(d, q);
    }
}

#[test]
fn version23_sets_description_to_blank() {
    let db = db022();
    migrate_to(&db, 23).unwrap();
    let descriptions = column(&db, "select description from Habits");
    assert!(!descriptions.is_empty());
    for d in descriptions {
        assert_eq!(d.as_deref(), Some(""));
    }
}

// ---- Version26Test (fixture databases/022.db) -----------------------------

#[test]
fn version26_creates_category_column() {
    let db = db022();
    migrate_to(&db, 26).unwrap();
    db.prepare("select category from Habits").unwrap();
}

#[test]
fn version26_defaults_existing_rows_to_blank() {
    let db = db022();
    migrate_to(&db, 26).unwrap();
    let categories = column(&db, "select category from Habits");
    assert_eq!(categories.len(), 2);
    for c in categories {
        assert_eq!(c.as_deref(), Some(""));
    }
}

// ---- Not upstream: the runner on every Loop fixture ------------------------

#[test]
fn every_fixture_migrates_to_current_version() {
    for (rel, from) in [
        ("loop.db", 12),
        ("databases/021.db", 21),
        ("databases/022.db", 22),
    ] {
        let db = open_fixture_db(rel);
        assert_eq!(get_version(&db).unwrap(), from, "{rel}");
        migrate_to(&db, DATABASE_VERSION).unwrap();
        assert_eq!(get_version(&db).unwrap(), DATABASE_VERSION, "{rel}");
        // Migration 24 gives every habit a UUID.
        assert_eq!(
            count(&db, "select count(*) from Habits where uuid is null"),
            0,
            "{rel}"
        );
        assert_eq!(
            count(&db, "select count(distinct uuid) from Habits"),
            count(&db, "select count(*) from Habits"),
            "{rel}"
        );
        db.prepare("select id, name, description, question, freq_num, freq_den, color, position, reminder_hour, reminder_min, reminder_days, highlight, archived, type, target_value, target_type, unit, uuid, category from Habits")
            .unwrap();
        db.prepare("select id, habit, timestamp, value, notes from Repetitions")
            .unwrap();
    }
}

#[test]
fn loop_db_v12_keeps_its_data() {
    let db = open_fixture_db("loop.db");
    migrate_to(&db, DATABASE_VERSION).unwrap();
    assert_eq!(count(&db, "select count(*) from Habits"), 9);
    assert_eq!(count(&db, "select count(*) from Repetitions"), 164);
    // Migration 16 adds `value` defaulting to YES_MANUAL.
    assert_eq!(
        count(&db, "select count(*) from Repetitions where value != 2"),
        0
    );
    // Migration 14 then 21 remap the old ARGB colours: -16742021 → 5 → 8.
    assert_eq!(
        count(&db, "select color from Habits where name = 'Wake up early'"),
        8
    );
    // Migration 23 moves the old description into `question`.
    let question: String = db
        .query_row(
            "select question from Habits where name = 'brush teeth'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(question, "I want to have beautiful teeth!");
    // The tables dropped by migration 20 are gone; Events (19) stays.
    for gone in ["Checkmarks", "Score", "Streak"] {
        assert_eq!(
            count(
                &db,
                &format!(
                    "select count(*) from sqlite_master where type = 'table' and name = '{gone}'"
                )
            ),
            0
        );
    }
    assert_eq!(
        count(
            &db,
            "select count(*) from sqlite_master where name = 'Events'"
        ),
        1
    );
}

/// The schema text our runner produces matches what the upstream app wrote
/// into 022.db (migrations 09–22 run by upstream), once both are at v26.
#[test]
fn fresh_schema_matches_upstream_created_database() {
    let upstream = db022();
    migrate_to(&upstream, DATABASE_VERSION).unwrap();
    let fresh = open_empty_in_memory().unwrap();
    assert_eq!(schema(&fresh), schema(&upstream));
}

#[test]
fn fresh_schema_is_pinned() {
    let fresh = open_empty_in_memory().unwrap();
    let sql: Vec<String> = schema(&fresh)
        .into_iter()
        .map(|(ty, name, _, sql)| format!("{ty} {name}: {}", sql.unwrap_or_default()))
        .collect();
    assert_eq!(
        sql,
        vec![
            "index idx_repetitions_habit_timestamp: CREATE UNIQUE INDEX idx_repetitions_habit_timestamp on Repetitions( habit, timestamp)",
            "table Events: CREATE TABLE Events ( id integer primary key autoincrement, timestamp integer, message text, server_id integer )",
            "table Habits: CREATE TABLE Habits ( id integer primary key autoincrement, archived integer, color integer, description text, freq_den integer, freq_num integer, highlight integer, name text, position integer, reminder_hour integer, reminder_min integer , reminder_days integer not null default 127, type integer not null default 0, target_type integer not null default 0, target_value real not null default 0, unit text not null default \"\", question text, uuid text, category text not null default '')",
            "table Repetitions: CREATE TABLE Repetitions ( id integer primary key autoincrement, habit integer not null references habits(id), timestamp integer not null, value integer not null, notes text)",
            "table sqlite_sequence: CREATE TABLE sqlite_sequence(name,seq)",
        ]
    );
}

#[test]
fn create_empty_database_sets_version_8_then_migrates() {
    let db = Connection::open_in_memory().unwrap();
    habits_io::migrations::configure_connection(&db).unwrap();
    create_empty_database(&db).unwrap();
    assert_eq!(get_version(&db).unwrap(), 26);
}

#[test]
fn migrating_up_to_an_intermediate_version_stops_there() {
    let db = db021();
    migrate_to(&db, 23).unwrap();
    assert_eq!(get_version(&db).unwrap(), 23);
    assert!(db.prepare("select uuid from Habits").is_err());
}

#[test]
fn versions_older_than_8_are_unsupported() {
    let db = Connection::open_in_memory().unwrap();
    habits_io::migrations::configure_connection(&db).unwrap();
    set_version(&db, 7).unwrap();
    assert!(matches!(
        migrate_to(&db, DATABASE_VERSION),
        Err(Error::UnsupportedDatabaseVersion(7))
    ));
    set_version(&db, 0).unwrap();
    assert!(matches!(
        migrate_to(&db, DATABASE_VERSION),
        Err(Error::UnsupportedDatabaseVersion(0))
    ));
}

#[test]
fn newer_databases_are_left_alone() {
    let db = open_empty_in_memory().unwrap();
    set_version(&db, 27).unwrap();
    migrate_to(&db, DATABASE_VERSION).unwrap();
    assert_eq!(get_version(&db).unwrap(), 27);
}

#[test]
fn migrating_a_copy_leaves_the_fixture_untouched() {
    let before = std::fs::read(fixture("databases/021.db")).unwrap();
    let db = open_copy_in_memory(&fixture("databases/021.db")).unwrap();
    migrate_to(&db, DATABASE_VERSION).unwrap();
    drop(db);
    assert_eq!(std::fs::read(fixture("databases/021.db")).unwrap(), before);
}
