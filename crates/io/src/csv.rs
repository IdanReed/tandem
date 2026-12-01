//! Port of `HabitsCSVExporter` and `HabitList.writeCSV`.
//!
//! The writer is pure: it takes each habit's definition with its already
//! computed entries and scores ([`ComputedHabit`], from
//! `habits_domain::recompute`) plus "today", and never computes anything
//! itself.

use std::collections::HashMap;
use std::io::{Cursor, Write};

use habits_domain::models::PALETTE_SIZE;
use habits_domain::{ComputedHabit, Entry, EntryList, Habit, HabitType, LocalDate, TargetType};
use zip::ZipWriter;
use zip::write::SimpleFileOptions;

use crate::error::{Error, Result};
use crate::java_format::format_fixed;

const DELIMITER: &str = ",";

/// Upstream `csvLine`: joins with `,`, quoting (and doubling `"` in) any
/// field that contains `,`, `"`, `\n` or `\r`; ends with `\n`.
pub fn csv_line<S: AsRef<str>>(fields: &[S]) -> String {
    let mut line = String::new();
    for (i, field) in fields.iter().enumerate() {
        let field = field.as_ref();
        if i > 0 {
            line.push(',');
        }
        if field.contains([',', '"', '\n', '\r']) {
            line.push('"');
            line.push_str(&field.replace('"', "\"\""));
            line.push('"');
        } else {
            line.push_str(field);
        }
    }
    line.push('\n');
    line
}

/// Upstream `Entry.formattedValue`: the five named states, otherwise the raw
/// integer (numerical habits store amounts ×1000, so 2.5 km is `2500`).
pub fn formatted_value(value: i32) -> String {
    match value {
        Entry::YES_MANUAL => "YES_MANUAL".to_string(),
        Entry::YES_AUTO => "YES_AUTO".to_string(),
        Entry::NO => "NO".to_string(),
        Entry::SKIP => "SKIP".to_string(),
        Entry::UNKNOWN => "UNKNOWN".to_string(),
        other => other.to_string(),
    }
}

fn habit_type_name(t: HabitType) -> &'static str {
    match t {
        HabitType::YesNo => "YES_NO",
        HabitType::Numerical => "NUMERICAL",
    }
}

fn target_type_name(t: TargetType) -> &'static str {
    match t {
        TargetType::AtLeast => "AT_LEAST",
        TargetType::AtMost => "AT_MOST",
    }
}

/// Upstream `String.format("%03d", n)`.
fn format_index(n: usize) -> String {
    format!("{n:03}")
}

/// `PaletteColor.toCsvColor`, which upstream indexes into a 20-entry array:
/// an out-of-range colour throws there and fails the export. Imports don't
/// validate colours, so a hand-made `.db` can carry one.
fn csv_color(habit: &Habit) -> Result<&'static str> {
    if (0..PALETTE_SIZE as i32).contains(&habit.color.0) {
        Ok(habit.color.to_csv_color())
    } else {
        Err(Error::InvalidColor {
            habit: habit.name.clone(),
            value: habit.color.0,
        })
    }
}

/// Upstream `HabitList.writeCSV`: `Habits.csv` for `habits` in list order
/// (the "Position" column is the 1-based index in that order, not
/// `Habit::position`).
pub fn write_habits_csv<'a>(habits: impl IntoIterator<Item = &'a Habit>) -> Result<String> {
    let mut sb = csv_line(&[
        "Position",
        "Name",
        "Type",
        "Question",
        "Description",
        "FrequencyNumerator",
        "FrequencyDenominator",
        "Color",
        "Unit",
        "Target Type",
        "Target Value",
        "Archived?",
        "Category",
    ]);
    for (index, habit) in habits.into_iter().enumerate() {
        let numerical = habit.is_numerical();
        let cols = [
            format_index(index + 1),
            habit.name.clone(),
            habit_type_name(habit.habit_type).to_string(),
            habit.question.clone(),
            habit.description.clone(),
            habit.frequency.numerator.to_string(),
            habit.frequency.denominator.to_string(),
            csv_color(habit)?.to_string(),
            if numerical {
                habit.unit.clone()
            } else {
                String::new()
            },
            if numerical {
                target_type_name(habit.target_type).to_string()
            } else {
                String::new()
            },
            if numerical {
                format_fixed(habit.target_value, 1)
            } else {
                String::new()
            },
            habit.archived.to_string(),
            habit.category.clone(),
        ];
        sb.push_str(&csv_line(&cols));
    }
    Ok(sb)
}

/// Upstream `sanitizeFilename`: drops every character outside
/// `[ a-zA-Z0-9._-]`, then keeps the first 100.
pub fn sanitize_filename(name: &str) -> String {
    name.chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, ' ' | '.' | '_' | '-'))
        .take(100)
        .collect()
}

/// Upstream `habitDirName`: `"NNN Name/"`, where NNN is the habit's 1-based
/// index in the full list.
pub fn habit_dir_name(index: usize, habit: &Habit) -> String {
    format!(
        "{} {}/",
        format_index(index + 1),
        sanitize_filename(&habit.name).trim_matches(' ')
    )
}

/// `ScoreList` lookups: missing days score 0.0, as upstream's `ScoreList.get`.
struct Scores(HashMap<LocalDate, f64>);

impl Scores {
    fn new(computed: &ComputedHabit) -> Self {
        Scores(computed.scores.iter().map(|s| (s.date, s.value)).collect())
    }

    fn get(&self, date: LocalDate) -> f64 {
        self.0.get(&date).copied().unwrap_or(0.0)
    }
}

/// Newest-first days of `[from, to]`, like upstream's `getByInterval`.
fn days_newest_first(from: LocalDate, to: LocalDate) -> impl Iterator<Item = LocalDate> {
    (from.0..=to.0).rev().map(LocalDate)
}

fn oldest_known(entries: &EntryList) -> Option<LocalDate> {
    entries.get_known().last().map(|e| e.date)
}

/// Upstream `writeScores`: one row per day from the oldest computed entry
/// (or today) to today, newest first.
fn write_scores(computed: &ComputedHabit, today: LocalDate) -> String {
    let scores = Scores::new(computed);
    let oldest = oldest_known(&computed.computed_entries).unwrap_or(today);
    let mut sb = csv_line(&["Date", "Score"]);
    for date in days_newest_first(oldest, today) {
        sb.push_str(&csv_line(&[
            date.to_csv_string(),
            format_fixed(scores.get(date), 4),
        ]));
    }
    sb
}

/// Upstream `writeEntries`: every stored computed entry, newest first.
fn write_entries(entries: &EntryList) -> String {
    let mut sb = csv_line(&["Date", "Value", "Notes"]);
    for entry in entries.get_known() {
        sb.push_str(&csv_line(&[
            entry.date.to_csv_string(),
            formatted_value(entry.value),
            entry.notes,
        ]));
    }
    sb
}

fn write_multiple_habits_header(selected: &[&(Habit, ComputedHabit)]) -> String {
    let mut fields = vec!["Date"];
    fields.extend(selected.iter().map(|(h, _)| h.name.as_str()));
    fields.push("");
    csv_line(&fields)
}

/// Upstream `getTimeframe()[0]`: the oldest computed entry over the selected
/// habits, starting from day 1 000 000 when none has any.
fn timeframe_oldest(selected: &[&(Habit, ComputedHabit)]) -> LocalDate {
    selected
        .iter()
        .filter_map(|(_, c)| oldest_known(&c.computed_entries))
        .fold(LocalDate(1_000_000), |oldest, d| {
            if d.is_older_than(oldest) { d } else { oldest }
        })
}

/// Upstream `writeMultipleHabitsScores` / `writeMultipleHabitsCheckmarks`: a
/// wide table from today back to the oldest entry of any selected habit,
/// every cell followed by `,`.
fn write_multiple(
    selected: &[&(Habit, ComputedHabit)],
    today: LocalDate,
    mut cell: impl FnMut(usize, LocalDate) -> String,
) -> String {
    let mut sb = write_multiple_habits_header(selected);
    for date in days_newest_first(timeframe_oldest(selected), today) {
        sb.push_str(&date.to_csv_string());
        sb.push_str(DELIMITER);
        for j in 0..selected.len() {
            sb.push_str(&cell(j, date));
            sb.push_str(DELIMITER);
        }
        sb.push('\n');
    }
    sb
}

/// One file of the CSV archive.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CsvFile {
    /// Path inside the zip, e.g. `"001 Meditate/Scores.csv"`.
    pub name: String,
    pub content: String,
}

/// Every file of upstream's CSV export, in the order
/// `HabitsCSVExporter.writeArchive` adds them to the zip.
///
/// - `all_habits`: the whole habit list **in list order** (upstream iterates
///   its sorted `HabitList`; `NNN` in folder names and the "Position" column
///   come from this order), each with its computed data.
/// - `selected`: indices into `all_habits` of the habits to export, in the
///   order their columns appear in the combined files.
/// - `today`: upstream `getToday()`.
///
/// Fails with [`Error::InvalidColor`] when a habit's colour is outside the
/// 20-colour palette (upstream throws there and reports a failed export).
///
/// # Panics
/// If an index in `selected` is out of range.
pub fn csv_export_files(
    all_habits: &[(Habit, ComputedHabit)],
    selected: &[usize],
    today: LocalDate,
) -> Result<Vec<CsvFile>> {
    let mut files = vec![CsvFile {
        name: "Habits.csv".to_string(),
        content: write_habits_csv(all_habits.iter().map(|(h, _)| h))?,
    }];
    let chosen: Vec<&(Habit, ComputedHabit)> = selected.iter().map(|&i| &all_habits[i]).collect();
    for (&index, (habit, computed)) in selected.iter().zip(&chosen) {
        let dir = habit_dir_name(index, habit);
        files.push(CsvFile {
            name: format!("{dir}Scores.csv"),
            content: write_scores(computed, today),
        });
        files.push(CsvFile {
            name: format!("{dir}Checkmarks.csv"),
            content: write_entries(&computed.computed_entries),
        });
    }
    let scores: Vec<Scores> = chosen.iter().map(|(_, c)| Scores::new(c)).collect();
    files.push(CsvFile {
        name: "Scores.csv".to_string(),
        content: write_multiple(&chosen, today, |j, date| {
            format_fixed(scores[j].get(date), 4)
        }),
    });
    files.push(CsvFile {
        name: "Checkmarks.csv".to_string(),
        content: write_multiple(&chosen, today, |j, date| {
            formatted_value(chosen[j].1.computed_entries.get(date).value)
        }),
    });
    Ok(files)
}

/// Upstream `HabitsCSVExporter.writeArchive`: [`csv_export_files`] as a
/// deflated zip, UTF-8 contents, no directory entries.
pub fn write_csv_archive(
    all_habits: &[(Habit, ComputedHabit)],
    selected: &[usize],
    today: LocalDate,
) -> Result<Vec<u8>> {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    for file in csv_export_files(all_habits, selected, today)? {
        zip.start_file(file.name, options)?;
        zip.write_all(file.content.as_bytes())?;
    }
    Ok(zip.finish()?.into_inner())
}

/// Upstream `ExportCSVTask`'s file name: `"Loop Habits CSV YYYY-MM-DD.zip"`.
pub fn csv_archive_file_name(today: LocalDate) -> String {
    format!("Loop Habits CSV {}.zip", today.to_csv_string())
}
