//! Comparison rules (docs/oracle.md):
//! - computed entries, completion, streaks, card integers, CSV text and .db
//!   content: exact;
//! - f64 scores (`scores.values`, score-card averages): |Δ| <= `score_tol`
//!   (default 1e-12; 0 demands bit-exactness);
//! - the overview card's f32 values: equal, or 1 f32 ulp apart when
//!   `score_tol > 0` (an f64 difference within tolerance can flip f32 rounding).
//!
//! Reports keep the first [`MAX_KEPT`] differences in traversal order (the first
//! one is the earliest difference in the response) and annotate days as dates.

use std::fmt;

use serde::Serialize;
use serde_json::Value;

use crate::dates;
use crate::schema::{ComputeResult, CsvExportResult, DbImportResult};

pub const MAX_KEPT: usize = 20;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tolerance {
    pub score: f64,
}

impl Default for Tolerance {
    fn default() -> Self {
        Tolerance { score: 1e-12 }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Mismatch {
    pub path: String,
    pub expected: String,
    pub actual: String,
    pub note: Option<String>,
}

impl fmt::Display for Mismatch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.path)?;
        if let Some(note) = &self.note {
            write!(f, " ({note})")?;
        }
        write!(f, ": expected {}, got {}", self.expected, self.actual)
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Report {
    /// The first [`MAX_KEPT`] mismatches.
    pub mismatches: Vec<Mismatch>,
    /// All mismatches, kept or not.
    pub total: usize,
}

impl Report {
    pub fn is_empty(&self) -> bool {
        self.total == 0
    }

    fn push(&mut self, m: Mismatch) {
        self.total += 1;
        if self.mismatches.len() < MAX_KEPT {
            self.mismatches.push(m);
        }
    }

    pub fn first(&self) -> Option<&Mismatch> {
        self.mismatches.first()
    }
}

impl fmt::Display for Report {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.is_empty() {
            return write!(f, "no differences");
        }
        writeln!(
            f,
            "{} difference(s); first {}:",
            self.total,
            self.mismatches.len()
        )?;
        for m in &self.mismatches {
            writeln!(f, "  {m}")?;
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq)]
enum Seg {
    Key(String),
    Index(usize),
}

fn render_path(root: &str, path: &[Seg]) -> String {
    let mut s = root.to_string();
    for seg in path {
        match seg {
            Seg::Key(k) => {
                s.push('.');
                s.push_str(k);
            }
            Seg::Index(i) => s.push_str(&format!("[{i}]")),
        }
    }
    s
}

#[derive(Debug, Clone, Copy)]
enum NumRule {
    Exact,
    F64(f64),
    F32(f64),
}

fn key(seg: &Seg) -> Option<&str> {
    match seg {
        Seg::Key(k) => Some(k),
        Seg::Index(_) => None,
    }
}

fn compute_rule(path: &[Seg], tol: Tolerance) -> NumRule {
    let keys: Vec<Option<&str>> = path.iter().map(key).collect();
    match keys.as_slice() {
        [.., Some("scores"), Some("values"), None] => NumRule::F64(tol.score),
        [.., Some("scoreCard"), None, Some("values"), None] => NumRule::F64(tol.score),
        [.., Some("overview"), Some(k)] if k.starts_with("score") => NumRule::F32(tol.score),
        _ => NumRule::Exact,
    }
}

fn numbers_match(e: &Value, a: &Value, rule: NumRule) -> bool {
    if e == a {
        return true;
    }
    let (Some(x), Some(y)) = (e.as_f64(), a.as_f64()) else {
        return false;
    };
    match rule {
        NumRule::Exact => false,
        NumRule::F64(tol) => (x - y).abs() <= tol,
        NumRule::F32(tol) => {
            if tol == 0.0 {
                return false;
            }
            let (x, y) = (x as f32, y as f32);
            x == y || x.next_up() == y || x.next_down() == y
        }
    }
}

/// Object keys are visited root cause first (entries, then what is derived from
/// them), so the first reported difference is the most telling one. Other keys
/// follow alphabetically.
const KEY_ORDER: &[&str] = &[
    "uuid",
    "frequency",
    "computedEntries",
    "isCompletedToday",
    "isEnteredToday",
    "streaks",
    "bestStreaks",
    "scores",
    "overview",
    "scoreCard",
    "barCard",
    "frequencyCard",
    "targetCard",
    "historyCard",
    "day",
];

fn walk(
    path: &mut Vec<Seg>,
    e: &Value,
    a: &Value,
    rule: &dyn Fn(&[Seg]) -> NumRule,
    on_diff: &mut dyn FnMut(&[Seg], String, String),
) {
    match (e, a) {
        (Value::Object(eo), Value::Object(ao)) => {
            let mut keys: Vec<&String> = eo
                .keys()
                .chain(ao.keys().filter(|k| !eo.contains_key(*k)))
                .collect();
            keys.sort_by_key(|k| {
                (
                    KEY_ORDER
                        .iter()
                        .position(|o| o == k)
                        .unwrap_or(KEY_ORDER.len()),
                    *k,
                )
            });
            for k in keys {
                path.push(Seg::Key(k.clone()));
                match (eo.get(k), ao.get(k)) {
                    (Some(ev), Some(av)) => walk(path, ev, av, rule, on_diff),
                    (Some(ev), None) => on_diff(path, short(ev), "(missing)".into()),
                    (None, Some(av)) => on_diff(path, "(missing)".into(), short(av)),
                    (None, None) => {}
                }
                path.pop();
            }
        }
        (Value::Array(ea), Value::Array(aa)) => {
            for (i, (ev, av)) in ea.iter().zip(aa).enumerate() {
                path.push(Seg::Index(i));
                walk(path, ev, av, rule, on_diff);
                path.pop();
            }
            if ea.len() != aa.len() {
                on_diff(
                    path,
                    format!("length {}", ea.len()),
                    format!("length {}", aa.len()),
                );
            }
        }
        (Value::Number(_), Value::Number(_)) => {
            if !numbers_match(e, a, rule(path)) {
                let delta = match (e.as_f64(), a.as_f64()) {
                    (Some(x), Some(y)) if e.is_f64() || a.is_f64() => format!(" (Δ={:e})", y - x),
                    _ => String::new(),
                };
                on_diff(path, e.to_string(), format!("{a}{delta}"));
            }
        }
        _ => {
            if e != a {
                on_diff(path, short(e), short(a));
            }
        }
    }
}

fn short(v: &Value) -> String {
    let s = v.to_string();
    if s.chars().count() > 120 {
        format!("{}…", s.chars().take(120).collect::<String>())
    } else {
        s
    }
}

fn get<'v>(root: &'v Value, path: &[Seg]) -> Option<&'v Value> {
    path.iter().try_fold(root, |v, seg| match seg {
        Seg::Key(k) => v.get(k),
        Seg::Index(i) => v.get(i),
    })
}

fn entry_value_name(v: i64) -> Option<&'static str> {
    Some(match v {
        3 => "SKIP",
        2 => "YES_MANUAL",
        1 => "YES_AUTO",
        0 => "NO",
        -1 => "UNKNOWN",
        _ => return None,
    })
}

fn day_note(day: i64) -> String {
    format!("day {day} = {}", dates::format(day as i32))
}

/// Context for a mismatch inside a compute result: the calendar day it is about.
fn annotate_compute(expected: &Value, path: &[Seg]) -> Option<String> {
    let keys: Vec<Option<&str>> = path.iter().map(key).collect();
    // scores.values[i] is day `to - i`; historyCard series[i] is day `today - i`.
    if let ([.., Some("scores"), Some("values"), None], Some(Seg::Index(i))) =
        (keys.as_slice(), path.last())
    {
        let to = get(expected, &path[..path.len() - 2])?
            .get("to")?
            .as_i64()?;
        return Some(day_note(to - *i as i64));
    }
    if let (
        [
            ..,
            Some("historyCard"),
            Some("series" | "notesIndicators"),
            None,
        ],
        Some(Seg::Index(i)),
    ) = (keys.as_slice(), path.last())
    {
        let today = get(expected, &path[..path.len() - 2])?
            .get("today")?
            .as_i64()?;
        return Some(day_note(today - *i as i64));
    }
    // Card buckets are column-wise: values[i] belongs to days[i].
    if let (
        [
            ..,
            Some("scoreCard" | "barCard"),
            None,
            Some("values"),
            None,
        ],
        Some(Seg::Index(i)),
    ) = (keys.as_slice(), path.last())
    {
        let day = get(expected, &path[..path.len() - 2])?
            .get("days")?
            .get(*i)?
            .as_i64()?;
        return Some(day_note(day));
    }
    // Any element with a `day` field (entries, months).
    for cut in (1..=path.len()).rev() {
        if let Some(day) = get(expected, &path[..cut])
            .and_then(|v| v.get("day"))
            .and_then(Value::as_i64)
        {
            let mut note = day_note(day);
            if keys.contains(&Some("computedEntries")) && keys.last() == Some(&Some("value")) {
                let names =
                    |v: Option<&Value>| v.and_then(Value::as_i64).and_then(entry_value_name);
                if let Some(name) = names(get(expected, path)) {
                    note.push_str(&format!(", expected {name}"));
                }
            }
            return Some(note);
        }
    }
    None
}

fn compare_json<T: Serialize>(
    root: &str,
    expected: &T,
    actual: &T,
    rule: &dyn Fn(&[Seg]) -> NumRule,
    annotate: &dyn Fn(&Value, &[Seg]) -> Option<String>,
) -> Report {
    let e = serde_json::to_value(expected).expect("schema types serialize");
    let a = serde_json::to_value(actual).expect("schema types serialize");
    let mut report = Report::default();
    walk(&mut Vec::new(), &e, &a, rule, &mut |path, exp, act| {
        report.push(Mismatch {
            path: render_path(root, path),
            expected: exp,
            actual: act,
            note: annotate(&e, path),
        });
    });
    report
}

pub fn compare_compute(expected: &ComputeResult, actual: &ComputeResult, tol: Tolerance) -> Report {
    compare_json(
        "compute",
        expected,
        actual,
        &|p| compute_rule(p, tol),
        &annotate_compute,
    )
}

pub fn compare_db_import(expected: &DbImportResult, actual: &DbImportResult) -> Report {
    compare_json(
        "dbImport",
        expected,
        actual,
        &|_| NumRule::Exact,
        &|_, _| None,
    )
}

/// File names and order must match; contents are compared line by line and the
/// first differing line of each file is reported.
pub fn compare_csv(expected: &CsvExportResult, actual: &CsvExportResult) -> Report {
    let mut report = Report::default();
    let names = |r: &CsvExportResult| r.files.iter().map(|f| f.name.clone()).collect::<Vec<_>>();
    if names(expected) != names(actual) {
        report.push(Mismatch {
            path: "csvExport.files[*].name".into(),
            expected: format!("{:?}", names(expected)),
            actual: format!("{:?}", names(actual)),
            note: None,
        });
    }
    for (i, ef) in expected.files.iter().enumerate() {
        let Some(af) = actual.files.iter().find(|f| f.name == ef.name) else {
            continue;
        };
        if ef.content == af.content {
            continue;
        }
        let (el, al): (Vec<&str>, Vec<&str>) = (
            ef.content.split('\n').collect(),
            af.content.split('\n').collect(),
        );
        let line = el
            .iter()
            .zip(&al)
            .position(|(x, y)| x != y)
            .unwrap_or(el.len().min(al.len()));
        report.push(Mismatch {
            path: format!("csvExport.files[{i}] {:?} line {}", ef.name, line + 1),
            expected: format!("{:?}", el.get(line).copied().unwrap_or("(end of file)")),
            actual: format!("{:?}", al.get(line).copied().unwrap_or("(end of file)")),
            note: Some(format!("{} vs {} lines", el.len(), al.len())),
        });
    }
    report
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::*;

    fn habit_result() -> HabitResult {
        HabitResult {
            uuid: "u".into(),
            frequency: Frequency {
                numerator: 1,
                denominator: 1,
            },
            is_completed_today: true,
            is_entered_today: true,
            computed_entries: vec![
                ComputedEntry {
                    day: 5503,
                    value: 2,
                    notes: String::new(),
                    completed: true,
                },
                ComputedEntry {
                    day: 5502,
                    value: 1,
                    notes: String::new(),
                    completed: true,
                },
            ],
            scores: Scores {
                from: 5502,
                to: 5533,
                values: vec![0.5; 32],
            },
            streaks: vec![Streak {
                start: 5502,
                end: 5503,
                length: 2,
            }],
            best_streaks: vec![Streak {
                start: 5502,
                end: 5503,
                length: 2,
            }],
            overview: Overview {
                score_today: 0.5,
                score_month_diff: 0.5,
                score_year_diff: 0.5,
                total_count: 1,
            },
            score_card: vec![ScoreCardBucket {
                bucket_size: 7,
                days: vec![5503, 5496],
                values: vec![0.5, 0.25],
            }],
            bar_card: vec![],
            frequency_card: vec![],
            target_card: TargetCard {
                values: vec![1.0],
                targets: vec![0.0],
                intervals: vec![1],
            },
            history_card: HistoryCard {
                today: 5503,
                first_weekday: DayOfWeek::Sunday,
                default_square: Square::Off,
                series: vec![Square::On, Square::Dimmed],
                notes_indicators: vec![false, false],
            },
        }
    }

    fn result(h: HabitResult) -> ComputeResult {
        ComputeResult { habits: vec![h] }
    }

    #[test]
    fn identical_results_match() {
        let r = result(habit_result());
        assert!(compare_compute(&r, &r, Tolerance::default()).is_empty());
    }

    #[test]
    fn scores_use_the_tolerance_and_name_the_day() {
        let e = result(habit_result());
        let mut h = habit_result();
        h.scores.values[3] += 5e-13;
        assert!(compare_compute(&e, &result(h.clone()), Tolerance::default()).is_empty());
        let report = compare_compute(&e, &result(h.clone()), Tolerance { score: 0.0 });
        assert_eq!(report.total, 1);
        let m = report.first().unwrap();
        assert_eq!(m.path, "compute.habits[0].scores.values[3]");
        assert_eq!(m.note.as_deref(), Some("day 5530 = 2015-02-21"));
        h.scores.values[3] += 1e-9;
        assert_eq!(
            compare_compute(&e, &result(h), Tolerance::default()).total,
            1
        );
    }

    #[test]
    fn entries_are_exact_and_annotated() {
        let e = result(habit_result());
        let mut h = habit_result();
        h.computed_entries[1].value = 0;
        let report = compare_compute(&e, &result(h), Tolerance::default());
        let m = report.first().unwrap();
        assert_eq!(m.path, "compute.habits[0].computedEntries[1].value");
        assert_eq!(
            m.note.as_deref(),
            Some("day 5502 = 2015-01-24, expected YES_AUTO")
        );
        assert_eq!((m.expected.as_str(), m.actual.as_str()), ("1", "0"));
    }

    #[test]
    fn score_card_values_use_the_tolerance_and_their_column_day() {
        let e = result(habit_result());
        let mut h = habit_result();
        h.score_card[0].values[1] += 5e-13;
        assert!(compare_compute(&e, &result(h.clone()), Tolerance::default()).is_empty());
        h.score_card[0].values[1] += 1e-6;
        let report = compare_compute(&e, &result(h), Tolerance::default());
        let m = report.first().unwrap();
        assert_eq!(m.path, "compute.habits[0].scoreCard[0].values[1]");
        assert_eq!(m.note.as_deref(), Some("day 5496 = 2015-01-18"));
        let mut h = habit_result();
        h.score_card[0].days[1] = 5497;
        assert_eq!(
            compare_compute(&e, &result(h), Tolerance::default()).total,
            1,
            "days are exact"
        );
    }

    #[test]
    fn overview_allows_one_f32_ulp_only_with_tolerance() {
        let e = result(habit_result());
        let mut h = habit_result();
        h.overview.score_today = 0.5f32.next_up();
        assert!(compare_compute(&e, &result(h.clone()), Tolerance::default()).is_empty());
        assert_eq!(
            compare_compute(&e, &result(h), Tolerance { score: 0.0 }).total,
            1
        );
    }

    #[test]
    fn length_differences_are_reported_after_elements() {
        let e = result(habit_result());
        let mut h = habit_result();
        h.streaks.push(Streak {
            start: 5490,
            end: 5490,
            length: 1,
        });
        h.history_card.series[1] = Square::Off;
        let report = compare_compute(&e, &result(h), Tolerance::default());
        assert_eq!(report.total, 2);
        assert_eq!(report.mismatches[0].path, "compute.habits[0].streaks");
        assert_eq!(
            report.mismatches[1].path,
            "compute.habits[0].historyCard.series[1]"
        );
        assert_eq!(
            report.mismatches[1].note.as_deref(),
            Some("day 5502 = 2015-01-24")
        );
    }

    #[test]
    fn csv_reports_first_differing_line() {
        let file = |c: &str| CsvFile {
            name: "Scores.csv".into(),
            content: c.into(),
        };
        let e = CsvExportResult {
            files: vec![file("Date,Score\n2015-01-25,0.5000\n")],
        };
        let a = CsvExportResult {
            files: vec![file("Date,Score\n2015-01-25,0.5001\n")],
        };
        let report = compare_csv(&e, &a);
        assert_eq!(report.total, 1);
        assert_eq!(
            report.first().unwrap().path,
            "csvExport.files[0] \"Scores.csv\" line 2"
        );
        assert!(compare_csv(&e, &e).is_empty());
    }
}
