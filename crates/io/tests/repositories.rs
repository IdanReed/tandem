//! The row-level parts of upstream `HabitRepositoryTest` and
//! `EntryRepositoryTest` that the `.db` import/export use: inserting rows
//! into a fresh v26 database and reading them back the way
//! `LoopDBImporter` does. (Update/delete/execSQL belong to device storage.)

use habits_domain::{Entry, LocalDate};
use habits_io::habit_data::{HabitData, insert_entry, insert_habit, load_entries, load_habits};
use habits_io::migrations::open_empty_in_memory;
use rusqlite::Connection;

fn insert_test_habit(db: &Connection) -> i64 {
    db.execute(
        "insert into Habits(name, freq_num, freq_den, color, position, archived, type)
         values ('Test', 1, 1, 0, 0, 0, 0)",
        [],
    )
    .unwrap();
    db.last_insert_rowid()
}

// ---- HabitRepositoryTest ------------------------------------------------------

#[test]
fn habit_repository_insert_and_find_all() {
    let db = open_empty_in_memory().unwrap();
    assert_eq!(load_habits(&db).unwrap().len(), 0);
    let data = HabitData {
        name: "Wake up early".into(),
        description: "Before 6am".into(),
        question: "Did you wake up early?".into(),
        color: 3,
        uuid: Some("abc-123".into()),
        ..HabitData::default()
    };
    let id = insert_habit(&db, &data).unwrap();
    assert!(id > 0);
    let all = load_habits(&db).unwrap();
    assert_eq!(all.len(), 1);
    assert_eq!(all[0].name, "Wake up early");
    assert_eq!(all[0].question, "Did you wake up early?");
    assert_eq!(all[0].uuid.as_deref(), Some("abc-123"));
    assert_eq!(all[0].id, Some(id));
}

#[test]
fn habit_repository_nullable_fields() {
    let db = open_empty_in_memory().unwrap();
    let data = HabitData {
        name: "No reminder".into(),
        ..HabitData::default()
    };
    insert_habit(&db, &data).unwrap();
    let loaded = load_habits(&db).unwrap();
    assert_eq!(loaded.len(), 1);
    assert_eq!(loaded[0].reminder_hour, None);
    assert_eq!(loaded[0].reminder_min, None);
    assert_eq!(loaded[0].reminder_days, 0);
    assert_eq!(loaded[0].uuid, None);
}

#[test]
fn habit_repository_find_all_ordered_by_position() {
    let db = open_empty_in_memory().unwrap();
    for (name, position) in [("Third", 2), ("First", 0), ("Second", 1)] {
        insert_habit(
            &db,
            &HabitData {
                name: name.into(),
                position,
                ..HabitData::default()
            },
        )
        .unwrap();
    }
    let names: Vec<String> = load_habits(&db)
        .unwrap()
        .into_iter()
        .map(|h| h.name)
        .collect();
    assert_eq!(names, ["First", "Second", "Third"]);
}

#[test]
fn habit_repository_all_fields_survive_round_trip() {
    let db = open_empty_in_memory().unwrap();
    let mut original = HabitData {
        id: None,
        name: "Meditate".into(),
        description: "10 minutes of mindfulness".into(),
        question: "Did you meditate today?".into(),
        freq_num: 3,
        freq_den: 7,
        color: 5,
        position: 42,
        reminder_hour: Some(7),
        reminder_min: Some(30),
        reminder_days: 127,
        highlight: 0,
        archived: 1,
        habit_type: 1,
        target_value: 10.0,
        target_type: 1,
        unit: "minutes".into(),
        uuid: Some("550e8400-e29b-41d4-a716-446655440000".into()),
        category: "Health".into(),
    };
    original.id = Some(insert_habit(&db, &original).unwrap());
    let loaded = load_habits(&db).unwrap();
    assert_eq!(loaded, vec![original]);
}

#[test]
fn habit_repository_insert_with_id() {
    let db = open_empty_in_memory().unwrap();
    let data = HabitData {
        id: Some(40),
        name: "Explicit".into(),
        ..HabitData::default()
    };
    assert_eq!(insert_habit(&db, &data).unwrap(), 40);
    assert_eq!(load_habits(&db).unwrap()[0].id, Some(40));
}

// ---- EntryRepositoryTest ------------------------------------------------------

#[test]
fn entry_repository_insert_and_find_all() {
    let db = open_empty_in_memory().unwrap();
    let habit_id = insert_test_habit(&db);
    assert_eq!(load_entries(&db, habit_id).unwrap().len(), 0);
    let day = LocalDate::from_ymd(2023, 11, 14);
    insert_entry(&db, habit_id, &Entry::new(day, 2)).unwrap();
    insert_entry(&db, habit_id, &Entry::with_notes(day.plus(1), 2, "good")).unwrap();
    insert_entry(&db, habit_id, &Entry::new(day.plus(2), 1)).unwrap();
    let all = load_entries(&db, habit_id).unwrap();
    assert_eq!(all.len(), 3);
    assert_eq!(all[0].date, day.plus(2));
    assert_eq!(all[1].date, day.plus(1));
    assert_eq!(all[2].date, day);
    assert_eq!(all[1].notes, "good");
}

#[test]
fn entry_repository_isolation_between_habits() {
    let db = open_empty_in_memory().unwrap();
    let habit_a = insert_test_habit(&db);
    let habit_b = insert_test_habit(&db);
    insert_entry(&db, habit_a, &Entry::new(LocalDate(1), 2)).unwrap();
    insert_entry(&db, habit_b, &Entry::new(LocalDate(2), 1)).unwrap();
    assert_eq!(load_entries(&db, habit_a).unwrap().len(), 1);
    assert_eq!(load_entries(&db, habit_b).unwrap().len(), 1);
    assert_eq!(load_entries(&db, 9999).unwrap().len(), 0);
}

#[test]
fn entry_repository_all_fields_survive_round_trip() {
    let db = open_empty_in_memory().unwrap();
    let habit_id = insert_test_habit(&db);
    let original = Entry::with_notes(LocalDate::from_ymd(2023, 11, 14), 2, "Felt great today");
    insert_entry(&db, habit_id, &original).unwrap();
    let (timestamp, stored_habit): (i64, i64) = db
        .query_row("select timestamp, habit from Repetitions", [], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })
        .unwrap();
    assert_eq!(timestamp, 1_699_920_000_000);
    assert_eq!(stored_habit, habit_id);
    assert_eq!(load_entries(&db, habit_id).unwrap(), vec![original]);
}

#[test]
fn entry_repository_rejects_unknown_habits() {
    // Migration 22 turns foreign keys on, as upstream's connection has them.
    let db = open_empty_in_memory().unwrap();
    assert!(insert_entry(&db, 12345, &Entry::new(LocalDate(0), 2)).is_err());
}
