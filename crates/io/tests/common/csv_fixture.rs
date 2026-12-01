//! The habits of upstream `HabitsCSVExporterTest`, and readers for the
//! `fixtures/upstream/csv_export/` files it was checked against.
#![allow(dead_code)]

use habits_domain::{Entry, Frequency, Habit, LocalDate, PaletteColor};

use super::fixture;

/// `HabitsCSVExporterTest` runs with `setToday(LocalDate(2015, 1, 25))`.
pub fn today() -> LocalDate {
    LocalDate::from_ymd(2015, 1, 25)
}

/// The test's habits, in upstream's list order (no category first, then by
/// position; `HabitList.add` numbered them 0..5 in insertion order), with
/// their original entries.
pub fn exporter_test_habits() -> Vec<(Habit, Vec<Entry>)> {
    let today = today();

    let mut meditate = Habit::new("meditate");
    meditate.name = "Meditate".into();
    meditate.question = "Did you meditate this morning?".into();
    meditate.color = PaletteColor(3);
    meditate.frequency = Frequency::DAILY;
    meditate.position = 0;

    // HabitFixtures.createShortHabit
    let mut short = Habit::new("short");
    short.name = "Wake up early".into();
    short.question = "Did you wake up before 6am?".into();
    short.frequency = Frequency::new(2, 3);
    short.position = 1;
    let checks = [
        true, false, false, true, true, true, false, false, true, true,
    ];
    let notes = [
        "",
        "Sick",
        "Forgot to do it, really",
        "",
        "",
        "",
        "\"Vacation\"",
        "",
        "",
        "",
    ];
    let short_entries = (0..10)
        .map(|i| {
            let value = if checks[i] {
                Entry::YES_MANUAL
            } else {
                Entry::NO
            };
            Entry::with_notes(today.minus(i as i32), value, notes[i])
        })
        .collect();

    let mut reading = Habit::new("reading");
    reading.name = "Reading".into();
    reading.question = "Did you read today?".into();
    reading.color = PaletteColor(6);
    reading.position = 2;
    reading.category = "Books".into();

    let mut stretch = Habit::new("stretch");
    stretch.name = "Stretch".into();
    stretch.question = "Did you stretch today?".into();
    stretch.color = PaletteColor(10);
    stretch.position = 3;
    stretch.category = "Health, Wellness".into();

    let mut comma_name = Habit::new("comma");
    comma_name.name = "Foo, Bar".into();
    comma_name.question = "Did you do foo bar?".into();
    comma_name.color = PaletteColor(12);
    comma_name.position = 4;

    let mut non_daily = Habit::new("nondaily");
    non_daily.name = "Night run".into();
    non_daily.question = "Did you run at night?".into();
    non_daily.frequency = Frequency::new(1, 3);
    non_daily.color = PaletteColor(14);
    non_daily.position = 5;

    vec![
        (meditate, vec![]),
        (short, short_entries),
        (comma_name, vec![Entry::new(today, Entry::YES_MANUAL)]),
        (
            non_daily,
            [4, 9, 10]
                .iter()
                .map(|&n| Entry::new(today.minus(n), Entry::YES_MANUAL))
                .collect(),
        ),
        (reading, vec![]),
        (stretch, vec![]),
    ]
}

/// The files `HabitsCSVExporterTest.testExportCSV` checks, in the order
/// `HabitsCSVExporter.writeArchive` writes them.
pub const ARCHIVE_FILES: [&str; 15] = [
    "Habits.csv",
    "001 Meditate/Scores.csv",
    "001 Meditate/Checkmarks.csv",
    "002 Wake up early/Scores.csv",
    "002 Wake up early/Checkmarks.csv",
    "003 Foo Bar/Scores.csv",
    "003 Foo Bar/Checkmarks.csv",
    "004 Night run/Scores.csv",
    "004 Night run/Checkmarks.csv",
    "005 Reading/Scores.csv",
    "005 Reading/Checkmarks.csv",
    "006 Stretch/Scores.csv",
    "006 Stretch/Checkmarks.csv",
    "Scores.csv",
    "Checkmarks.csv",
];

/// A fixture file exactly as upstream's exporter wrote it. The committed
/// fixtures lack the final `\n` every `csvLine` and table row ends with
/// (upstream's test compares `content.trimEnd().lines()`), so it is added
/// back here and the comparison can stay byte for byte.
pub fn expected_file(name: &str) -> String {
    let path = fixture(&format!("csv_export/{name}"));
    let content = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path:?}: {e}"));
    assert!(!content.ends_with('\n'), "{name}: fixture changed shape");
    content + "\n"
}

/// Upstream `parseCsvLine`.
pub fn parse_csv_line(line: &str) -> Vec<String> {
    let chars: Vec<char> = line.chars().collect();
    let mut result = Vec::new();
    let mut sb = String::new();
    let mut in_quotes = false;
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if in_quotes {
            if c == '"' {
                if chars.get(i + 1) == Some(&'"') {
                    sb.push('"');
                    i += 1;
                } else {
                    in_quotes = false;
                }
            } else {
                sb.push(c);
            }
        } else {
            match c {
                ',' => result.push(std::mem::take(&mut sb)),
                '"' => in_quotes = true,
                _ => sb.push(c),
            }
        }
        i += 1;
    }
    result.push(sb);
    result
}

pub fn parse_date(s: &str) -> LocalDate {
    let parts: Vec<i32> = s.split('-').map(|p| p.parse().unwrap()).collect();
    LocalDate::from_ymd(parts[0], parts[1], parts[2])
}

pub fn parse_value(s: &str) -> i32 {
    match s {
        "YES_MANUAL" => Entry::YES_MANUAL,
        "YES_AUTO" => Entry::YES_AUTO,
        "NO" => Entry::NO,
        "SKIP" => Entry::SKIP,
        "UNKNOWN" => Entry::UNKNOWN,
        other => other.parse().unwrap(),
    }
}
