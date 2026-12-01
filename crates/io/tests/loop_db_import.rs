//! Port of the Loop-db parts of upstream `ImportTest` and
//! `FileExtensionsTest`, plus the merge semantics of `LoopDBImporter`.

mod common;

use std::path::Path;

use common::{copy_fixture_to_temp, fixture};
use habits_domain::{
    Entry, EntryList, Frequency, Habit, HabitType, LocalDate, PaletteColor, Reminder, TargetType,
    WeekdayList,
};
use habits_io::{
    Error, HabitChange, ImportPlan, can_handle_loop_db, export_loop_db, import_loop_db,
    is_sqlite3_file, read_loop_db,
};
use rusqlite::Connection;

/// Upstream `ImportTest.importFromFile` against an empty habit list: the
/// resulting list, in upstream's display order (category, then position).
fn import_into(path: &Path, existing: &mut Vec<(Habit, EntryList)>) -> ImportPlan {
    assert!(can_handle_loop_db(path));
    let plan = import_loop_db(path, existing).unwrap();
    plan.apply(existing);
    existing.sort_by(|(a, _), (b, _)| {
        a.category
            .trim()
            .to_lowercase()
            .cmp(&b.category.trim().to_lowercase())
            .then(a.position.cmp(&b.position))
    });
    plan
}

fn value(entries: &EntryList, y: i32, m: i32, d: i32) -> i32 {
    entries.get(LocalDate::from_ymd(y, m, d)).value
}

fn is_checked(entries: &EntryList, y: i32, m: i32, d: i32) -> bool {
    value(entries, y, m, d) == Entry::YES_MANUAL
}

/// A temp dir holding a Loop file made by `export_loop_db` and then edited
/// with raw SQL, for cases the exporter never produces.
fn crafted_db(habits: &[(Habit, EntryList)], sql: &str) -> (tempfile::TempDir, std::path::PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("crafted.db");
    export_loop_db(&path, habits).unwrap();
    let conn = Connection::open(&path).unwrap();
    conn.execute_batch(&format!("PRAGMA foreign_keys = OFF; {sql}"))
        .unwrap();
    drop(conn);
    (dir, path)
}

fn habit(uuid: &str, name: &str, position: i32) -> Habit {
    let mut h = Habit::new(uuid);
    h.name = name.to_string();
    h.position = position;
    h
}

fn d(days: i32) -> LocalDate {
    LocalDate::from_ymd(2024, 1, 1).plus(days)
}

// ---- ImportTest / FileExtensionsTest --------------------------------------

#[test]
fn import_test_loop_db() {
    let dir = tempfile::tempdir().unwrap();
    let path = copy_fixture_to_temp("loop.db", &dir);
    let mut list = Vec::new();
    import_into(&path, &mut list);
    assert_eq!(list.len(), 9);
    let (habit, entries) = &list[0];
    assert_eq!(habit.name, "Wake up early");
    assert_eq!(habit.frequency, Frequency::THREE_TIMES_PER_WEEK);
    assert!(is_checked(entries, 2016, 3, 14));
    assert!(is_checked(entries, 2016, 3, 16));
    assert!(!is_checked(entries, 2016, 3, 17));
}

#[test]
fn file_extensions_test_is_sqlite3_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = copy_fixture_to_temp("loop.db", &dir);
    assert!(is_sqlite3_file(&path));
}

// ---- canHandle ------------------------------------------------------------

#[test]
fn can_handle_every_loop_fixture() {
    for rel in ["loop.db", "databases/021.db", "databases/022.db"] {
        assert!(can_handle_loop_db(&fixture(rel)), "{rel}");
    }
}

#[test]
fn cannot_handle_other_files() {
    let dir = tempfile::tempdir().unwrap();
    assert!(!is_sqlite3_file(&fixture("csv_export/Habits.csv")));
    assert!(!can_handle_loop_db(&fixture("csv_export/Habits.csv")));
    assert!(!can_handle_loop_db(&dir.path().join("missing.db")));

    let empty = dir.path().join("empty.db");
    std::fs::write(&empty, b"").unwrap();
    assert!(!can_handle_loop_db(&empty));

    let other = dir.path().join("other.db");
    let conn = Connection::open(&other).unwrap();
    conn.execute_batch("create table Habits(id integer); create table Foo(id integer);")
        .unwrap();
    drop(conn);
    assert!(is_sqlite3_file(&other));
    assert!(!can_handle_loop_db(&other));
    assert!(matches!(
        import_loop_db(&other, &[]),
        Err(Error::NotLoopDatabase(_))
    ));
}

#[test]
fn cannot_handle_newer_versions() {
    let (_dir, path) = crafted_db(&[], "PRAGMA user_version = 27;");
    assert!(!can_handle_loop_db(&path));
    assert!(matches!(
        import_loop_db(&path, &[]),
        Err(Error::UnsupportedDatabaseVersion(27))
    ));
}

#[test]
fn import_never_modifies_the_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = copy_fixture_to_temp("databases/021.db", &dir);
    let before = std::fs::read(&path).unwrap();
    import_loop_db(&path, &[]).unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), before);
}

// ---- Reading rows -----------------------------------------------------------

#[test]
fn reads_every_habit_column() {
    let habits = read_loop_db(&fixture("databases/022.db")).unwrap();
    assert_eq!(habits.len(), 2);
    let work_out = &habits[0].habit;
    assert_eq!(work_out.name, "Work out");
    // Migration 23 moved the old description into the question.
    assert_eq!(work_out.question, "Did you work out?");
    assert_eq!(work_out.description, "");
    assert_eq!(work_out.category, "");
    assert_eq!(work_out.color, PaletteColor(8));
    assert_eq!(work_out.frequency, Frequency::DAILY);
    assert_eq!(work_out.position, 0);
    assert_eq!(
        work_out.reminder,
        Some(Reminder {
            hour: 18,
            minute: 0,
            days: WeekdayList::from_packed(113),
        })
    );
    assert_eq!(work_out.habit_type, HabitType::YesNo);
    assert_eq!(work_out.target_type, TargetType::AtLeast);
    assert_eq!(work_out.target_value, 100.0);
    assert!(!work_out.archived);
    assert!(!work_out.uuid.is_empty());
    // 022.db's only repetition belongs to habit id 0.
    assert_eq!(
        habits[0].entries,
        vec![Entry::new(
            LocalDate::from_ymd(2020, 1, 1),
            Entry::YES_MANUAL
        )]
    );

    let test = &habits[1];
    assert_eq!(test.habit.name, "Test");
    assert_eq!(test.habit.position, 1);
    assert_eq!(test.habit.reminder, None);
    assert!(test.entries.is_empty());
    assert_ne!(test.habit.uuid, work_out.uuid);
}

#[test]
fn entries_are_read_newest_first_with_null_notes_blank() {
    let habits = read_loop_db(&fixture("databases/021.db")).unwrap();
    assert_eq!(habits.len(), 1);
    let dates: Vec<String> = habits[0]
        .entries
        .iter()
        .map(|e| e.date.to_csv_string())
        .collect();
    assert_eq!(dates, ["2017-06-21", "2017-06-20", "2017-06-19"]);
    assert!(habits[0].entries.iter().all(|e| e.notes.is_empty()));
}

#[test]
fn reminder_needs_both_hour_and_minute() {
    let mut h = habit("u1", "A", 0);
    h.reminder = Some(Reminder {
        hour: 8,
        minute: 30,
        days: WeekdayList::from_packed(5),
    });
    let (_dir, path) = crafted_db(
        &[(h, EntryList::new())],
        "update Habits set reminder_min = null;",
    );
    let read = read_loop_db(&path).unwrap();
    assert_eq!(read[0].habit.reminder, None);
}

#[test]
fn null_columns_take_upstream_defaults() {
    let (_dir, path) = crafted_db(
        &[],
        "insert into Habits(uuid) values ('abc');
         insert into Repetitions(habit, timestamp, value, notes) values (1, 0, 2, null);",
    );
    let read = read_loop_db(&path).unwrap();
    let h = &read[0].habit;
    assert_eq!(h.uuid, "abc");
    assert_eq!(h.name, "");
    assert_eq!(h.question, "");
    assert_eq!(h.description, "");
    assert_eq!(h.frequency, Frequency::DAILY);
    // NULL colour reads as 0, unlike a new habit's default of 8.
    assert_eq!(h.color, PaletteColor(0));
    assert_eq!(h.position, 0);
    assert!(!h.archived);
    assert_eq!(h.habit_type, HabitType::YesNo);
    assert_eq!(h.unit, "");
    assert_eq!(h.category, "");
    assert_eq!(
        read[0].entries,
        vec![Entry::new(
            LocalDate::from_unix_time_ms(0),
            Entry::YES_MANUAL
        )]
    );
}

#[test]
fn null_uuid_fails_the_whole_import() {
    let (_dir, path) = crafted_db(
        &[
            (habit("u1", "A", 0), EntryList::new()),
            (habit("u2", "B", 1), EntryList::new()),
        ],
        "update Habits set uuid = null where name = 'B';",
    );
    assert!(matches!(
        import_loop_db(&path, &[]),
        Err(Error::MissingUuid { habit_id: 2 })
    ));
}

#[test]
fn invalid_types_fail_the_whole_import() {
    let h = (habit("u1", "A", 0), EntryList::new());
    let (_dir, path) = crafted_db(std::slice::from_ref(&h), "update Habits set type = 5;");
    assert!(matches!(
        import_loop_db(&path, &[]),
        Err(Error::InvalidHabitType { value: 5, .. })
    ));
    let (_dir, path) = crafted_db(&[h], "update Habits set target_type = -1;");
    assert!(matches!(
        import_loop_db(&path, &[]),
        Err(Error::InvalidTargetType { value: -1, .. })
    ));
}

// ---- Merge semantics --------------------------------------------------------

#[test]
fn new_habits_are_appended_after_the_existing_list() {
    let mut existing = vec![
        (habit("e1", "Existing 1", 0), EntryList::new()),
        (habit("e2", "Existing 2", 1), EntryList::new()),
    ];
    let dir = tempfile::tempdir().unwrap();
    let path = copy_fixture_to_temp("databases/022.db", &dir);
    let plan = import_loop_db(&path, &existing).unwrap();
    let positions: Vec<i32> = plan.created().map(|h| h.position).collect();
    assert_eq!(positions, [2, 3]);
    assert_eq!(plan.updated().count(), 0);
    plan.apply(&mut existing);
    assert_eq!(existing.len(), 4);
    assert_eq!(existing[3].0.name, "Test");
}

#[test]
fn reimporting_the_same_file_changes_nothing_but_definitions() {
    let dir = tempfile::tempdir().unwrap();
    let path = copy_fixture_to_temp("loop.db", &dir);
    let mut list = Vec::new();
    import_into(&path, &mut list);
    let snapshot = list.clone();
    // UUIDs are random in old files (migration 24), so re-import our own
    // export of the first import rather than loop.db itself.
    let exported = dir.path().join("exported.db");
    export_loop_db(&exported, &list).unwrap();
    let plan = import_loop_db(&exported, &list).unwrap();
    assert_eq!(plan.habits.len(), 9);
    for step in &plan.habits {
        assert!(matches!(step.change, HabitChange::Update(_)));
        assert!(step.entries.is_empty(), "{:?}", step.entries);
    }
    plan.apply(&mut list);
    assert_eq!(list, snapshot);
}

#[test]
fn existing_habit_is_overwritten_and_entries_merged() {
    // The file's version of habit "u1".
    let mut from_file = habit("u1", "Renamed", 7);
    from_file.question = "New question?".into();
    from_file.category = "Health".into();
    from_file.color = PaletteColor(15);
    from_file.archived = true;
    let file_entries: EntryList = [
        Entry::new(d(1), Entry::YES_MANUAL), // same as existing: skipped
        Entry::new(d(2), Entry::SKIP),       // differs: overwrites
        Entry::with_notes(d(3), Entry::NO, "notes"), // notes differ: overwrites
        Entry::new(d(4), Entry::YES_MANUAL), // new day: added
    ]
    .into_iter()
    .collect();
    let (_dir, path) = crafted_db(&[(from_file.clone(), file_entries)], "");

    // What the device has.
    let mut local = habit("u1", "Old name", 0);
    local.reminder = Some(Reminder {
        hour: 9,
        minute: 0,
        days: WeekdayList::EVERY_DAY,
    });
    let local_entries: EntryList = [
        Entry::new(d(0), Entry::YES_MANUAL), // only local: kept
        Entry::new(d(1), Entry::YES_MANUAL),
        Entry::new(d(2), Entry::YES_MANUAL),
        Entry::new(d(3), Entry::NO),
    ]
    .into_iter()
    .collect();
    let mut list = vec![
        (habit("other", "Other", 1), EntryList::new()),
        (local, local_entries),
    ];

    let plan = import_loop_db(&path, &list).unwrap();
    assert_eq!(plan.habits.len(), 1);
    // Every field comes from the file: position verbatim, reminder cleared.
    assert_eq!(
        plan.habits[0].change,
        HabitChange::Update(from_file.clone())
    );
    // Newest first, only what differs.
    assert_eq!(
        plan.habits[0].entries,
        vec![
            Entry::new(d(4), Entry::YES_MANUAL),
            Entry::with_notes(d(3), Entry::NO, "notes"),
            Entry::new(d(2), Entry::SKIP),
        ]
    );

    plan.apply(&mut list);
    assert_eq!(list.len(), 2);
    assert_eq!(list[1].0, from_file);
    let merged = &list[1].1;
    assert_eq!(merged.get(d(0)).value, Entry::YES_MANUAL);
    assert_eq!(merged.get(d(1)).value, Entry::YES_MANUAL);
    assert_eq!(merged.get(d(2)).value, Entry::SKIP);
    assert_eq!(merged.get(d(3)).notes, "notes");
    assert_eq!(merged.get(d(4)).value, Entry::YES_MANUAL);
    assert_eq!(merged.len(), 5);
}

#[test]
fn duplicate_uuids_in_one_file_create_then_update() {
    let (_dir, path) = crafted_db(
        &[
            (
                habit("dup", "First", 0),
                [Entry::new(d(0), 2000), Entry::new(d(1), 1000)]
                    .into_iter()
                    .collect(),
            ),
            (
                habit("x", "Second", 1),
                [Entry::new(d(1), 5000), Entry::new(d(2), 3000)]
                    .into_iter()
                    .collect(),
            ),
        ],
        "update Habits set uuid = 'dup';",
    );
    let mut list = Vec::new();
    let plan = import_loop_db(&path, &list).unwrap();
    assert_eq!(plan.habits.len(), 2);
    assert!(matches!(&plan.habits[0].change, HabitChange::Create(h) if h.name == "First"));
    assert!(matches!(&plan.habits[1].change, HabitChange::Update(h) if h.name == "Second"));
    plan.apply(&mut list);
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].0.name, "Second");
    assert_eq!(list[0].0.position, 1);
    let values: Vec<i32> = list[0].1.get_known().iter().map(|e| e.value).collect();
    assert_eq!(values, [3000, 5000, 2000]);
}

#[test]
fn timestamps_are_floored_and_later_rows_win() {
    // Two rows on the same UTC day (not at midnight): read newest first, so
    // the earlier timestamp is written last and wins.
    let day = d(10).unix_time_ms();
    let (_dir, path) = crafted_db(
        &[(habit("u", "A", 0), EntryList::new())],
        &format!(
            "insert into Repetitions(habit, timestamp, value) values (1, {}, 2);
             insert into Repetitions(habit, timestamp, value) values (1, {}, 3);",
            day + 5_000,
            day + 1_000
        ),
    );
    let plan = import_loop_db(&path, &[]).unwrap();
    assert_eq!(
        plan.habits[0].entries,
        vec![Entry::new(d(10), 2), Entry::new(d(10), 3)]
    );
    let mut list = Vec::new();
    plan.apply(&mut list);
    assert_eq!(list[0].1.get(d(10)).value, 3);
}

#[test]
fn unknown_rows_without_notes_are_not_imported() {
    let entries: EntryList = [
        Entry::new(d(0), Entry::UNKNOWN),
        Entry::with_notes(d(1), Entry::UNKNOWN, "note on an unknown day"),
        Entry::new(d(2), Entry::NO),
    ]
    .into_iter()
    .collect();
    let (_dir, path) = crafted_db(&[(habit("u", "A", 0), entries)], "");
    let plan = import_loop_db(&path, &[]).unwrap();
    assert_eq!(
        plan.habits[0].entries,
        vec![
            Entry::new(d(2), Entry::NO),
            Entry::with_notes(d(1), Entry::UNKNOWN, "note on an unknown day"),
        ]
    );
}

/// Review finding: a wild `Repetitions.timestamp` used to become an arbitrary
/// date and make every per-day computation span billions of days. Import now
/// rejects the file (deviation io-5).
#[test]
fn rejects_out_of_range_repetition_timestamps() {
    let mut entries = EntryList::new();
    entries.add(Entry::new(
        LocalDate::from_ymd(2020, 1, 1),
        Entry::YES_MANUAL,
    ));
    let habits = vec![(habit("aa", "Wild", 0), entries)];
    for timestamp in [
        i64::MIN,
        -9_223_372_036_854_000_000,
        253_402_300_800_000,
        i64::MAX,
    ] {
        let (_dir, path) = crafted_db(
            &habits,
            &format!("UPDATE Repetitions SET timestamp = {timestamp};"),
        );
        let err = habits_io::import_loop_db(&path, &[]).unwrap_err();
        assert!(
            matches!(err, habits_io::Error::InvalidTimestamp { timestamp: t, .. } if t == timestamp),
            "{timestamp}: {err:?}"
        );
    }
}
