//! Port of upstream `HabitsCSVExporterTest.testExportCSV`, end to end: the
//! test's habits go through `habits_domain::recompute` and the CSV writer,
//! and every file must equal `fixtures/upstream/csv_export/` byte for byte
//! (plus the final newline the committed fixtures lack; see
//! `common::csv_fixture::expected_file`).
//!
//! Needs the real `recompute` from the M1 algorithm track.

mod common;

use std::io::{Cursor, Read};

use common::csv_fixture::{ARCHIVE_FILES, expected_file, exporter_test_habits, today};
use habits_domain::{Clock, DayOfWeek, EntryList, recompute};
use habits_io::{csv_export_files, write_csv_archive};

fn computed_habits() -> Vec<(habits_domain::Habit, habits_domain::ComputedHabit)> {
    let clock = Clock {
        today: today(),
        first_weekday: DayOfWeek::Sunday,
    };
    exporter_test_habits()
        .into_iter()
        .map(|(habit, entries)| {
            let original: EntryList = entries.into_iter().collect();
            let computed = recompute(&habit, &original, clock);
            (habit, computed)
        })
        .collect()
}

#[test]
fn export_csv_matches_upstream_files() {
    let habits = computed_habits();
    let selected: Vec<usize> = (0..habits.len()).collect();
    let files = csv_export_files(&habits, &selected, today()).unwrap();
    let names: Vec<&str> = files.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(names, ARCHIVE_FILES);
    for f in &files {
        assert_eq!(
            f.content,
            expected_file(&f.name),
            "content mismatch for {}",
            f.name
        );
    }
}

#[test]
fn export_csv_archive_matches_upstream_files() {
    let habits = computed_habits();
    let selected: Vec<usize> = (0..habits.len()).collect();
    let bytes = write_csv_archive(&habits, &selected, today()).unwrap();
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    assert_eq!(zip.len(), ARCHIVE_FILES.len());
    for name in ARCHIVE_FILES {
        let mut entry = zip.by_name(name).unwrap();
        let mut content = Vec::new();
        entry.read_to_end(&mut content).unwrap();
        assert_eq!(
            content,
            expected_file(name).into_bytes(),
            "content mismatch for {name}"
        );
    }
}
