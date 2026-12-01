//! Loop `.db` export: the file layout upstream writes, and round trips
//! through our importer.

mod common;

use common::{count, fixture, open_fixture_db, schema};
use habits_domain::{
    Entry, EntryList, Frequency, Habit, HabitType, LocalDate, PaletteColor, Reminder, TargetType,
    WeekdayList,
};
use habits_io::migrations::{DATABASE_VERSION, get_version, migrate_to, open_empty_in_memory};
use habits_io::{
    HabitChange, build_loop_db, can_handle_loop_db, export_loop_db, import_loop_db, read_loop_db,
};
use rusqlite::Connection;

fn d(y: i32, m: i32, day: i32) -> LocalDate {
    LocalDate::from_ymd(y, m, day)
}

/// A list covering every column and entry kind, positions 0..n.
fn sample_habits() -> Vec<(Habit, EntryList)> {
    let mut meditate = Habit::new("0123456789abcdef0123456789abcdef");
    meditate.name = "Meditate".into();
    meditate.question = "Did you meditate this morning?".into();
    meditate.description = "Ten minutes, \"eyes closed\",\nevery day".into();
    meditate.color = PaletteColor(3);
    meditate.position = 0;
    meditate.reminder = Some(Reminder {
        hour: 7,
        minute: 45,
        days: WeekdayList::from_packed(0b0111110),
    });
    let meditate_entries: EntryList = [
        Entry::new(d(2016, 2, 28), Entry::YES_MANUAL),
        Entry::new(d(2016, 2, 29), Entry::YES_AUTO),
        Entry::with_notes(d(2016, 3, 1), Entry::NO, "Sick, \"really\""),
        Entry::new(d(2016, 3, 2), Entry::SKIP),
        Entry::with_notes(d(2016, 3, 3), Entry::UNKNOWN, "a note on an unknown day"),
        Entry::new(d(1999, 12, 31), Entry::YES_MANUAL),
    ]
    .into_iter()
    .collect();

    let mut run = Habit::new("run-uuid");
    run.name = "Run 🏃 ünïcode".into();
    run.question = "How many km?".into();
    run.habit_type = HabitType::Numerical;
    run.target_type = TargetType::AtMost;
    run.target_value = 12.75;
    run.unit = "km".into();
    run.frequency = Frequency::new(2, 7);
    run.color = PaletteColor(19);
    run.category = "Health, Wellness".into();
    run.position = 1;
    let run_entries: EntryList = [
        Entry::new(d(2024, 2, 29), 12_500),
        Entry::new(d(2024, 3, 1), 0),
        Entry::with_notes(d(2024, 3, 2), 999_000, "long one"),
    ]
    .into_iter()
    .collect();

    let mut archived = Habit::new("archived");
    archived.name = "Old habit".into();
    archived.archived = true;
    archived.frequency = Frequency::new(1, 3);
    archived.color = PaletteColor(0);
    archived.position = 2;
    archived.reminder = Some(Reminder {
        hour: 23,
        minute: 59,
        days: WeekdayList::from_packed(0),
    });

    vec![
        (meditate, meditate_entries),
        (run, run_entries),
        (archived, EntryList::new()),
    ]
}

fn round_trip(habits: &[(Habit, EntryList)]) -> Vec<(Habit, EntryList)> {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("backup.db");
    export_loop_db(&path, habits).unwrap();
    let mut imported = Vec::new();
    import_loop_db(&path, &imported)
        .unwrap()
        .apply(&mut imported);
    imported
}

#[test]
fn round_trip_into_an_empty_list_is_identical() {
    let habits = sample_habits();
    assert_eq!(round_trip(&habits), habits);
}

#[test]
fn round_trip_into_the_same_list_is_a_no_op() {
    let habits = sample_habits();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("backup.db");
    export_loop_db(&path, &habits).unwrap();
    let plan = import_loop_db(&path, &habits).unwrap();
    assert_eq!(plan.habits.len(), habits.len());
    for (step, (habit, _)) in plan.habits.iter().zip(&habits) {
        assert_eq!(step.change, HabitChange::Update(habit.clone()));
        assert!(step.entries.is_empty());
    }
    let mut list = habits.clone();
    plan.apply(&mut list);
    assert_eq!(list, habits);
}

#[test]
fn round_trip_of_an_upstream_file() {
    for rel in ["loop.db", "databases/021.db", "databases/022.db"] {
        let mut first = Vec::new();
        import_loop_db(&fixture(rel), &first)
            .unwrap()
            .apply(&mut first);
        assert!(!first.is_empty());
        assert_eq!(round_trip(&first), first, "{rel}");
    }
}

#[test]
fn import_assigns_list_positions_in_file_order() {
    // Upstream's HabitList.add overwrites positions on create, so gaps close
    // up while the relative order (by position) is kept.
    let mut habits = sample_habits();
    habits[0].0.position = 10;
    habits[1].0.position = 3;
    habits[2].0.position = 7;
    let imported = round_trip(&habits);
    let order: Vec<(&str, i32)> = imported
        .iter()
        .map(|(h, _)| (h.name.as_str(), h.position))
        .collect();
    assert_eq!(
        order,
        [("Run 🏃 ünïcode", 0), ("Old habit", 1), ("Meditate", 2)]
    );
}

#[test]
fn unknown_placeholders_are_written_but_not_reimported() {
    let mut habits = sample_habits();
    habits[2].1.add(Entry::new(d(2020, 1, 1), Entry::UNKNOWN));
    let conn = build_loop_db(&habits).unwrap();
    assert_eq!(
        count(&conn, "select count(*) from Repetitions where value = -1"),
        2
    );
    let imported = round_trip(&habits);
    assert!(imported[2].1.is_empty());
    assert_eq!(
        imported[2].1.get(d(2020, 1, 1)),
        habits[2].1.get(d(2020, 1, 1))
    );
}

#[test]
fn exported_file_is_a_v26_loop_database() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("Loop Habits Backup.db");
    export_loop_db(&path, &sample_habits()).unwrap();
    assert!(can_handle_loop_db(&path));

    let conn = Connection::open(&path).unwrap();
    assert_eq!(get_version(&conn).unwrap(), DATABASE_VERSION);
    let ok: String = conn
        .query_row("pragma integrity_check", [], |r| r.get(0))
        .unwrap();
    assert_eq!(ok, "ok");
    let fk_violations = conn
        .prepare("pragma foreign_key_check")
        .unwrap()
        .query_map([], |_| Ok(()))
        .unwrap()
        .count();
    assert_eq!(fk_violations, 0);
    let journal: String = conn
        .query_row("pragma journal_mode", [], |r| r.get(0))
        .unwrap();
    assert_eq!(journal, "delete");

    // Same schema as a fresh upstream install, and as a database the upstream
    // app created (022.db) once migrated.
    let fresh = open_empty_in_memory().unwrap();
    assert_eq!(schema(&conn), schema(&fresh));
    let upstream = open_fixture_db("databases/022.db");
    migrate_to(&upstream, DATABASE_VERSION).unwrap();
    assert_eq!(schema(&conn), schema(&upstream));

    assert_eq!(count(&conn, "select count(*) from Events"), 0);
    assert_eq!(
        count(
            &conn,
            "select seq from sqlite_sequence where name = 'Habits'"
        ),
        3
    );
}

#[test]
fn exported_rows_match_upstream_repositories() {
    let conn = build_loop_db(&sample_habits()).unwrap();
    type Row = (
        i64,
        String,
        String,
        String,
        i32,
        i32,
        i32,
        i32,
        Option<i32>,
        Option<i32>,
        i32,
        i32,
        i32,
        i32,
        f64,
        i32,
        String,
        String,
        String,
    );
    let rows: Vec<Row> = conn
        .prepare(
            "select id, name, description, question, freq_num, freq_den, color, position, \
             reminder_hour, reminder_min, reminder_days, highlight, archived, type, \
             target_value, target_type, unit, uuid, category from Habits order by id",
        )
        .unwrap()
        .query_map([], |r| {
            Ok((
                r.get(0)?,
                r.get(1)?,
                r.get(2)?,
                r.get(3)?,
                r.get(4)?,
                r.get(5)?,
                r.get(6)?,
                r.get(7)?,
                r.get(8)?,
                r.get(9)?,
                r.get(10)?,
                r.get(11)?,
                r.get(12)?,
                r.get(13)?,
                r.get(14)?,
                r.get(15)?,
                r.get(16)?,
                r.get(17)?,
                r.get(18)?,
            ))
        })
        .unwrap()
        .map(Result::unwrap)
        .collect();
    assert_eq!(rows.len(), 3);
    let run = &rows[1];
    assert_eq!(run.0, 2);
    assert_eq!((run.4, run.5), (2, 7));
    assert_eq!(run.6, 19);
    // No reminder: hour/min NULL, days 0 (SQLiteHabitList.copyFrom).
    assert_eq!((run.8, run.9, run.10), (None, None, 0));
    assert_eq!(run.11, 0, "highlight is always 0");
    assert_eq!((run.13, run.14, run.15), (1, 12.75, 1));
    assert_eq!(run.16, "km");
    assert_eq!(run.17, "run-uuid");
    assert_eq!(run.18, "Health, Wellness");
    let meditate = &rows[0];
    assert_eq!(
        (meditate.8, meditate.9, meditate.10),
        (Some(7), Some(45), 0b0111110)
    );
    assert_eq!(meditate.12, 0);
    assert_eq!(rows[2].12, 1, "archived");
    assert_eq!((rows[2].8, rows[2].9, rows[2].10), (Some(23), Some(59), 0));

    // Repetitions: UTC-midnight millisecond timestamps, raw values, notes.
    let reps: Vec<(i64, i64, i32, Option<String>)> = conn
        .prepare("select habit, timestamp, value, notes from Repetitions where habit = 2 order by timestamp")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    assert_eq!(
        reps,
        vec![
            (2, 1_709_164_800_000, 12_500, Some(String::new())),
            (2, 1_709_251_200_000, 0, Some(String::new())),
            (2, 1_709_337_600_000, 999_000, Some("long one".into())),
        ]
    );
}

#[test]
fn export_replaces_an_existing_file_atomically() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("backup.db");
    std::fs::write(&path, b"not a database").unwrap();
    export_loop_db(&path, &sample_habits()).unwrap();
    assert!(can_handle_loop_db(&path));
    let names: Vec<_> = std::fs::read_dir(dir.path())
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    assert_eq!(names, ["backup.db"]);

    export_loop_db(&path, &[]).unwrap();
    assert!(read_loop_db(&path).unwrap().is_empty());
}

#[test]
fn export_to_a_missing_directory_fails_cleanly() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("missing").join("backup.db");
    assert!(export_loop_db(&path, &sample_habits()).is_err());
    assert!(!path.exists());
}
