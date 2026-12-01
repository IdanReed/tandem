//! CSV export (upstream `HabitsCSVExporter`, `HabitList.writeCSV`) checked
//! with hand-built computed data. The end-to-end golden test that also runs
//! `habits_domain::recompute` lives in `csv_golden.rs`.

mod common;

use std::io::{Cursor, Read};

use common::csv_fixture::{
    ARCHIVE_FILES, expected_file, exporter_test_habits, parse_csv_line, parse_date, parse_value,
    today,
};
use habits_domain::{
    ComputedHabit, Entry, EntryList, Frequency, Habit, HabitType, LocalDate, PaletteColor, Score,
    TargetType,
};
use habits_io::csv::{csv_line, formatted_value, habit_dir_name, sanitize_filename};
use habits_io::{
    CsvFile, csv_archive_file_name, csv_export_files, write_csv_archive, write_habits_csv,
};

/// The computed data upstream had when it wrote `csv_export/`, read back from
/// the per-habit files: `Checkmarks.csv` lists every computed entry and
/// `Scores.csv` every score from the oldest entry to today (the combined files
/// only add days that score 0 and are UNKNOWN).
fn computed_from_fixture(dir: &str) -> ComputedHabit {
    let checkmarks = expected_file(&format!("{dir}Checkmarks.csv"));
    let computed_entries: EntryList = checkmarks
        .lines()
        .skip(1)
        .map(|line| {
            let f = parse_csv_line(line);
            Entry::with_notes(parse_date(&f[0]), parse_value(&f[1]), f[2].clone())
        })
        .collect();
    let scores_file = expected_file(&format!("{dir}Scores.csv"));
    let scores = scores_file
        .lines()
        .skip(1)
        .map(|line| {
            let f = parse_csv_line(line);
            Score {
                date: parse_date(&f[0]),
                value: f[1].parse().unwrap(),
            }
        })
        .collect();
    ComputedHabit {
        computed_entries,
        scores,
        streaks: Vec::new(),
    }
}

fn fixture_habits() -> Vec<(Habit, ComputedHabit)> {
    exporter_test_habits()
        .into_iter()
        .enumerate()
        .map(|(i, (habit, _))| {
            let computed = computed_from_fixture(&habit_dir_name(i, &habit));
            (habit, computed)
        })
        .collect()
}

fn computed(entries: &[Entry], scores: &[(LocalDate, f64)]) -> ComputedHabit {
    ComputedHabit {
        computed_entries: entries.iter().cloned().collect(),
        scores: scores
            .iter()
            .map(|&(date, value)| Score { date, value })
            .collect(),
        streaks: Vec::new(),
    }
}

fn named(name: &str) -> Habit {
    let mut h = Habit::new(name.to_lowercase());
    h.name = name.to_string();
    h
}

fn file<'a>(files: &'a [CsvFile], name: &str) -> &'a str {
    &files
        .iter()
        .find(|f| f.name == name)
        .unwrap_or_else(|| panic!("{name} missing"))
        .content
}

// ---- The upstream fixture, without recompute ---------------------------------

/// `HabitsCSVExporterTest.testExportCSV`'s files, byte for byte, given the
/// computed data upstream had.
#[test]
fn writer_reproduces_upstream_csv_export() {
    let habits = fixture_habits();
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
fn archive_holds_the_same_files() {
    let habits = fixture_habits();
    let selected: Vec<usize> = (0..habits.len()).collect();
    let bytes = write_csv_archive(&habits, &selected, today()).unwrap();
    assert!(!bytes.is_empty());
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    assert_eq!(zip.len(), ARCHIVE_FILES.len());
    for (i, name) in ARCHIVE_FILES.iter().enumerate() {
        let mut entry = zip.by_index(i).unwrap();
        assert_eq!(entry.name().unwrap(), *name);
        assert_eq!(entry.compression(), zip::CompressionMethod::Deflated);
        let mut content = String::new();
        entry.read_to_string(&mut content).unwrap();
        assert_eq!(content, expected_file(name), "{name}");
    }
}

// ---- Habits.csv ---------------------------------------------------------------

/// Upstream `HabitListTest.testWriteCSV`. All three habits have position 0
/// there, so the list's secondary order (name) puts Run second; the writer
/// takes that list order as given.
#[test]
fn habit_list_test_write_csv() {
    let mut h1 = named("Meditate");
    h1.question = "Did you meditate this morning?".into();
    h1.description = "this is a test description".into();
    h1.frequency = Frequency::DAILY;
    h1.color = PaletteColor(3);

    let mut h2 = named("Wake up early");
    h2.question = "Did you wake up before 6am?".into();
    h2.description = String::new();
    h2.frequency = Frequency::new(2, 3);
    h2.color = PaletteColor(5);

    // HabitFixtures.createNumericalHabit
    let mut h3 = named("Run");
    h3.habit_type = HabitType::Numerical;
    h3.question = "How many miles did you run today?".into();
    h3.unit = "miles".into();
    h3.target_type = TargetType::AtLeast;
    h3.target_value = 2.0;
    h3.color = PaletteColor(1);

    let expected = "Position,Name,Type,Question,Description,FrequencyNumerator,FrequencyDenominator,Color,Unit,Target Type,Target Value,Archived?,Category\n\
        001,Meditate,YES_NO,Did you meditate this morning?,this is a test description,1,1,#FF8F00,,,,false,\n\
        002,Run,NUMERICAL,How many miles did you run today?,,1,1,#E64A19,miles,AT_LEAST,2.0,false,\n\
        003,Wake up early,YES_NO,Did you wake up before 6am?,,2,3,#AFB42B,,,,false,\n";
    assert_eq!(write_habits_csv([&h1, &h3, &h2]).unwrap(), expected);
}

#[test]
fn habits_csv_numerical_and_archived_columns() {
    let mut run = named("Run");
    run.question = "How many miles did you run today?".into();
    run.habit_type = HabitType::Numerical;
    run.unit = "miles".into();
    run.target_type = TargetType::AtMost;
    run.target_value = 2.25;
    run.color = PaletteColor(1);
    run.frequency = Frequency::new(3, 7);
    run.archived = true;
    run.description = "line one\nline two".into();

    let mut boolean = named("Yes/no");
    boolean.unit = "ignored".into();
    boolean.target_value = 5.0;
    boolean.target_type = TargetType::AtMost;
    boolean.color = PaletteColor(19);
    boolean.category = "Say \"hi\"".into();

    assert_eq!(
        write_habits_csv([&run, &boolean]).unwrap(),
        "Position,Name,Type,Question,Description,FrequencyNumerator,FrequencyDenominator,Color,Unit,Target Type,Target Value,Archived?,Category\n\
         001,Run,NUMERICAL,How many miles did you run today?,\"line one\nline two\",3,7,#E64A19,miles,AT_MOST,2.3,true,\n\
         002,Yes/no,YES_NO,,,1,1,#aaaaaa,,,,false,\"Say \"\"hi\"\"\"\n"
    );
}

#[test]
fn habits_csv_lists_the_whole_list_even_when_one_is_selected() {
    let habits = vec![
        (named("A"), ComputedHabit::default()),
        (named("B"), ComputedHabit::default()),
    ];
    let files = csv_export_files(&habits, &[1], today()).unwrap();
    assert_eq!(
        file(&files, "Habits.csv"),
        "Position,Name,Type,Question,Description,FrequencyNumerator,FrequencyDenominator,Color,Unit,Target Type,Target Value,Archived?,Category\n\
         001,A,YES_NO,,,1,1,#00897B,,,,false,\n\
         002,B,YES_NO,,,1,1,#00897B,,,,false,\n"
    );
}

// ---- Per-habit files --------------------------------------------------------

/// Values are formatted without looking at the habit type, so a numerical
/// habit's 0 prints as `NO` (and 1, 2, 3 would print as `YES_AUTO`,
/// `YES_MANUAL`, `SKIP`), as upstream's `Entry.formattedValue` does.
#[test]
fn checkmarks_use_raw_values_and_quote_notes() {
    let t = today();
    let mut run = named("Run");
    run.habit_type = HabitType::Numerical;
    let data = computed(
        &[
            Entry::with_notes(t, 2_500, "Felt \"great\", fast"),
            Entry::new(t.minus(1), 0),
            Entry::with_notes(t.minus(2), Entry::SKIP, "rest\r\nday"),
            Entry::new(t.minus(3), Entry::UNKNOWN),
            Entry::new(t.minus(4), 1_234_567),
        ],
        &[],
    );
    let files = csv_export_files(&[(run, data)], &[0], t).unwrap();
    assert_eq!(
        file(&files, "001 Run/Checkmarks.csv"),
        "Date,Value,Notes\n\
         2015-01-25,2500,\"Felt \"\"great\"\", fast\"\n\
         2015-01-24,NO,\n\
         2015-01-23,SKIP,\"rest\r\nday\"\n\
         2015-01-22,UNKNOWN,\n\
         2015-01-21,1234567,\n"
    );
    assert_eq!(
        file(&files, "Checkmarks.csv"),
        "Date,Run,\n\
         2015-01-25,2500,\n\
         2015-01-24,NO,\n\
         2015-01-23,SKIP,\n\
         2015-01-22,UNKNOWN,\n\
         2015-01-21,1234567,\n"
    );
}

#[test]
fn scores_span_oldest_entry_to_today_with_missing_days_at_zero() {
    let t = today();
    let data = computed(
        &[Entry::new(t.minus(3), Entry::YES_MANUAL)],
        &[
            // Scores beyond today (upstream computes to today + 30) are not
            // exported.
            (t.plus(1), 0.9),
            (t, 0.125),
            (t.minus(1), 0.99995),
            (t.minus(3), 0.00005),
            // Older than the oldest entry: not exported.
            (t.minus(4), 0.5),
        ],
    );
    let files = csv_export_files(&[(named("A"), data)], &[0], t).unwrap();
    assert_eq!(
        file(&files, "001 A/Scores.csv"),
        "Date,Score\n\
         2015-01-25,0.1250\n\
         2015-01-24,1.0000\n\
         2015-01-23,0.0000\n\
         2015-01-22,0.0001\n"
    );
    assert_eq!(
        file(&files, "Scores.csv"),
        "Date,A,\n\
         2015-01-25,0.1250,\n\
         2015-01-24,1.0000,\n\
         2015-01-23,0.0000,\n\
         2015-01-22,0.0001,\n"
    );
}

#[test]
fn habit_without_entries_scores_only_today() {
    let t = today();
    let data = computed(&[], &[(t, 0.0), (t.minus(1), 0.7)]);
    let files = csv_export_files(&[(named("Empty"), data)], &[0], t).unwrap();
    assert_eq!(
        file(&files, "001 Empty/Checkmarks.csv"),
        "Date,Value,Notes\n"
    );
    assert_eq!(
        file(&files, "001 Empty/Scores.csv"),
        "Date,Score\n2015-01-25,0.0000\n"
    );
    // No selected habit has entries: the wide tables are header-only.
    assert_eq!(file(&files, "Scores.csv"), "Date,Empty,\n");
    assert_eq!(file(&files, "Checkmarks.csv"), "Date,Empty,\n");
}

#[test]
fn entries_only_after_today_export_no_score_rows() {
    let t = today();
    let data = computed(&[Entry::new(t.plus(2), Entry::YES_MANUAL)], &[(t, 0.3)]);
    let files = csv_export_files(&[(named("Future"), data)], &[0], t).unwrap();
    assert_eq!(
        file(&files, "001 Future/Checkmarks.csv"),
        "Date,Value,Notes\n2015-01-27,YES_MANUAL,\n"
    );
    assert_eq!(file(&files, "001 Future/Scores.csv"), "Date,Score\n");
    assert_eq!(file(&files, "Scores.csv"), "Date,Future,\n");
}

// ---- Selection and naming ---------------------------------------------------

#[test]
fn selection_order_drives_columns_and_list_index_drives_folders() {
    let t = today();
    let a = computed(&[Entry::new(t.minus(2), Entry::YES_MANUAL)], &[(t, 0.1)]);
    let c = computed(&[Entry::new(t, Entry::NO)], &[(t, 0.3)]);
    let habits = vec![
        (named("A"), a),
        (named("B"), ComputedHabit::default()),
        (named("C"), c),
    ];
    let files = csv_export_files(&habits, &[2, 0], t).unwrap();
    let names: Vec<&str> = files.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "Habits.csv",
            "003 C/Scores.csv",
            "003 C/Checkmarks.csv",
            "001 A/Scores.csv",
            "001 A/Checkmarks.csv",
            "Scores.csv",
            "Checkmarks.csv",
        ]
    );
    assert_eq!(
        file(&files, "Checkmarks.csv"),
        "Date,C,A,\n\
         2015-01-25,NO,UNKNOWN,\n\
         2015-01-24,UNKNOWN,UNKNOWN,\n\
         2015-01-23,UNKNOWN,YES_MANUAL,\n"
    );
    assert_eq!(
        file(&files, "Scores.csv"),
        "Date,C,A,\n\
         2015-01-25,0.3000,0.1000,\n\
         2015-01-24,0.0000,0.0000,\n\
         2015-01-23,0.0000,0.0000,\n"
    );
}

#[test]
fn nothing_selected() {
    let habits = vec![(named("A"), ComputedHabit::default())];
    let files = csv_export_files(&habits, &[], today()).unwrap();
    let names: Vec<&str> = files.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(names, ["Habits.csv", "Scores.csv", "Checkmarks.csv"]);
    assert_eq!(file(&files, "Scores.csv"), "Date,\n");
    assert_eq!(file(&files, "Checkmarks.csv"), "Date,\n");
}

#[test]
fn folder_names_are_sanitised() {
    assert_eq!(sanitize_filename("Foo, Bar"), "Foo Bar");
    assert_eq!(sanitize_filename("Café/Run: 5k! "), "CafRun 5k ");
    assert_eq!(sanitize_filename("a.b_c-d"), "a.b_c-d");
    assert_eq!(sanitize_filename("日本語 🏃"), " ");
    let long = "x".repeat(150);
    assert_eq!(sanitize_filename(&long).len(), 100);

    assert_eq!(
        habit_dir_name(0, &named("Café/Run: 5k! ")),
        "001 CafRun 5k/"
    );
    assert_eq!(habit_dir_name(41, &named("  padded  ")), "042 padded/");
    assert_eq!(habit_dir_name(0, &named("日本語")), "001 /");
    assert_eq!(habit_dir_name(999, &named("x")), "1000 x/");
    // Trimmed after the 100-character cut.
    let name = format!("{} tail", "y".repeat(99));
    assert_eq!(
        habit_dir_name(0, &named(&name)),
        format!("001 {}/", "y".repeat(99))
    );
}

#[test]
fn header_names_are_quoted_like_any_field() {
    let files = csv_export_files(
        &[(named("Foo, Bar"), ComputedHabit::default())],
        &[0],
        today(),
    )
    .unwrap();
    assert_eq!(file(&files, "Scores.csv"), "Date,\"Foo, Bar\",\n");
}

/// Upstream's `toCsvColor` indexes a 20-entry array, so an out-of-range
/// colour (possible after importing a hand-made `.db`) fails the export.
#[test]
fn colour_outside_the_palette_fails_the_export() {
    let mut odd = named("Odd");
    odd.color = PaletteColor(20);
    let habits = vec![(odd, ComputedHabit::default())];
    assert!(matches!(
        csv_export_files(&habits, &[0], today()),
        Err(habits_io::Error::InvalidColor { value: 20, .. })
    ));
    assert!(write_csv_archive(&habits, &[0], today()).is_err());
    let mut negative = named("Negative");
    negative.color = PaletteColor(-1);
    assert!(write_habits_csv([&negative]).is_err());
}

// ---- Helpers ----------------------------------------------------------------

#[test]
fn csv_line_quoting() {
    assert_eq!(csv_line(&["a", "b"]), "a,b\n");
    assert_eq!(csv_line(&["", ""]), ",\n");
    assert_eq!(csv_line(&["a,b"]), "\"a,b\"\n");
    assert_eq!(csv_line(&["say \"x\""]), "\"say \"\"x\"\"\"\n");
    assert_eq!(csv_line(&["l1\nl2"]), "\"l1\nl2\"\n");
    assert_eq!(csv_line(&["cr\r"]), "\"cr\r\"\n");
    assert_eq!(csv_line(&["semi;colon", "tab\t"]), "semi;colon,tab\t\n");
    let empty: [&str; 0] = [];
    assert_eq!(csv_line(&empty), "\n");
}

#[test]
fn formatted_values() {
    assert_eq!(formatted_value(Entry::YES_MANUAL), "YES_MANUAL");
    assert_eq!(formatted_value(Entry::YES_AUTO), "YES_AUTO");
    assert_eq!(formatted_value(Entry::NO), "NO");
    assert_eq!(formatted_value(Entry::SKIP), "SKIP");
    assert_eq!(formatted_value(Entry::UNKNOWN), "UNKNOWN");
    assert_eq!(formatted_value(999), "999");
    assert_eq!(formatted_value(-5), "-5");
}

#[test]
fn archive_file_name() {
    assert_eq!(
        csv_archive_file_name(today()),
        "Loop Habits CSV 2015-01-25.zip"
    );
}
