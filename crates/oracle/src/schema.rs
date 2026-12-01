//! Request and response types of the oracle harness (`tools/oracle-kotlin`).
//!
//! These mirror the Kotlin JSON exactly: field names are upstream's (`Habit`,
//! `Entry`, `Streak`, card states), every struct denies unknown fields, and the
//! corpus tests round-trip real harness output through them. See `docs/oracle.md`.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// Must equal `SCHEMA_VERSION` in `tools/oracle-kotlin/.../Main.kt`.
pub const SCHEMA_VERSION: u32 = 1;

/// Upstream `LocalDate.daysSince2000` (2000-01-01 is day 0).
pub type Day = i32;

/// Upstream `Entry` value constants. Numerical habits store `value * 1000`.
pub mod value {
    pub const SKIP: i32 = 3;
    pub const YES_MANUAL: i32 = 2;
    pub const YES_AUTO: i32 = 1;
    pub const NO: i32 = 0;
    pub const UNKNOWN: i32 = -1;
}

// --- requests --------------------------------------------------------------

/// Harness operation; also the key under which a response carries its payload.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Op {
    Info,
    Compute,
    CsvExport,
    DbExport,
    DbImport,
    DbDump,
}

impl Op {
    pub fn as_str(self) -> &'static str {
        match self {
            Op::Info => "info",
            Op::Compute => "compute",
            Op::CsvExport => "csvExport",
            Op::DbExport => "dbExport",
            Op::DbImport => "dbImport",
            Op::DbDump => "dbDump",
        }
    }
}

/// The deterministic input of every computation: a fixed "today", a first
/// weekday, and the habits with their original (user-entered) entries.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Scenario {
    /// `LocalDate.daysSince2000` of today, midnight delay already applied.
    pub today: Day,
    /// Upstream `pref_first_weekday`: 1 = Sunday, 2 = Monday, ..., 7 = Saturday.
    pub first_weekday: u8,
    pub habits: Vec<Habit>,
}

impl Scenario {
    pub fn request(&self, op: Op, id: impl Into<String>) -> Request {
        Request {
            id: Some(id.into()),
            op,
            today: Some(self.today),
            first_weekday: Some(self.first_weekday),
            habits: self.habits.clone(),
            path: None,
        }
    }
}

/// One harness request line.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Request {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    pub op: Op,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub today: Option<Day>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_weekday: Option<u8>,
    /// compute/csvExport/dbExport: the habits. dbImport: habits already in the app
    /// database before the import (merge target, matched by uuid).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub habits: Vec<Habit>,
    /// dbExport: output file. dbImport/dbDump: input file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
}

impl Request {
    pub fn info() -> Self {
        Request {
            id: Some("info".into()),
            op: Op::Info,
            today: None,
            first_weekday: None,
            habits: Vec::new(),
            path: None,
        }
    }

    pub fn with_path(mut self, path: impl Into<String>) -> Self {
        self.path = Some(path.into());
        self
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum HabitType {
    #[default]
    YesNo,
    Numerical,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum NumericalHabitType {
    #[default]
    AtLeast,
    AtMost,
}

fn default_color() -> i32 {
    8
}

fn one() -> i32 {
    1
}

/// Upstream `Habit` fields (frequency flattened as in `HabitData`: freqNum/freqDen).
/// Missing fields take upstream's `Habit()` defaults, as the harness does; the
/// uuid is required (upstream would draw a random one).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Habit {
    /// Only present in dbImport results (the app database row id).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<i64>,
    pub uuid: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub question: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub category: String,
    /// `PaletteColor.paletteIndex`, 0..=19.
    #[serde(default = "default_color")]
    pub color: i32,
    #[serde(rename = "type", default)]
    pub habit_type: HabitType,
    #[serde(default = "one")]
    pub freq_num: i32,
    #[serde(default = "one")]
    pub freq_den: i32,
    #[serde(default)]
    pub target_type: NumericalHabitType,
    #[serde(default)]
    pub target_value: f64,
    #[serde(default)]
    pub unit: String,
    #[serde(default)]
    pub archived: bool,
    #[serde(default)]
    pub position: i32,
    #[serde(default)]
    pub reminder: Option<Reminder>,
    /// Requests: applied in order (a later entry for the same day replaces an
    /// earlier one). dbImport results: `originalEntries.getKnown()`, newest first.
    #[serde(default)]
    pub original_entries: Vec<Entry>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Reminder {
    pub hour: i32,
    pub minute: i32,
    /// `WeekdayList.toInteger()`: bit 0 = Saturday, bit 1 = Sunday, ..., bit 6 = Friday.
    pub days: i32,
}

/// An original entry as the user entered it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Entry {
    pub day: Day,
    pub value: i32,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub notes: String,
}

// --- responses -------------------------------------------------------------

/// One harness response line. Exactly one payload field (named after `op`) is
/// present when `ok`; `error` is present otherwise.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Response {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    pub op: Op,
    pub ok: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub info: Option<Info>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub compute: Option<ComputeResult>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub csv_export: Option<CsvExportResult>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub db_export: Option<DbExportResult>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub db_import: Option<DbImportResult>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub db_dump: Option<DbDump>,
}

impl Response {
    /// Fails with the harness error text unless the response is `ok`.
    pub fn into_ok(self) -> anyhow::Result<Self> {
        if self.ok {
            Ok(self)
        } else {
            anyhow::bail!(
                "harness {} failed: {}",
                self.op.as_str(),
                self.error.as_deref().unwrap_or("(no error text)")
            )
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Info {
    pub schema_version: u32,
    pub java_version: String,
    pub kotlin_version: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ComputeResult {
    /// Same order as `Scenario::habits`.
    pub habits: Vec<HabitResult>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct HabitResult {
    pub uuid: String,
    /// `Habit.frequency` after upstream's normalisation (num == den becomes 1/1).
    pub frequency: Frequency,
    pub is_completed_today: bool,
    pub is_entered_today: bool,
    /// `computedEntries.getKnown()`: newest first.
    pub computed_entries: Vec<ComputedEntry>,
    pub scores: Scores,
    /// Every streak, in `StreakList` order after `recompute` (newest first).
    pub streaks: Vec<Streak>,
    /// `streaks.getBest(10)` (as `StreakCartPresenter` shows them): newest first.
    pub best_streaks: Vec<Streak>,
    pub overview: Overview,
    /// One `ScoreCardState` per `ScoreCardPresenter.BUCKET_SIZES` (1, 7, 31, 92, 365).
    pub score_card: Vec<ScoreCardBucket>,
    /// One `BarCardState` per bucket the UI offers: numerical 1, 7, 31, 92, 365;
    /// yes/no 7, 31, 92, 365.
    pub bar_card: Vec<BarCardBucket>,
    /// `FrequencyCardState.frequency`, sorted by month (oldest first).
    pub frequency_card: Vec<FrequencyMonth>,
    pub target_card: TargetCard,
    pub history_card: HistoryCard,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Frequency {
    pub numerator: i32,
    pub denominator: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ComputedEntry {
    pub day: Day,
    pub value: i32,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub notes: String,
    pub completed: bool,
}

/// The whole `ScoreList` upstream computed: one score per day in `from..=to`
/// (`to` is today + 30). `values` is newest first, like `getByInterval`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Scores {
    pub from: Day,
    pub to: Day,
    pub values: Vec<f64>,
}

impl Scores {
    /// Upstream `ScoreList.get`: 0.0 outside the computed range.
    pub fn get(&self, day: Day) -> f64 {
        if day < self.from || day > self.to {
            return 0.0;
        }
        self.values
            .get((self.to - day) as usize)
            .copied()
            .unwrap_or(0.0)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Streak {
    pub start: Day,
    pub end: Day,
    pub length: i32,
}

/// `OverviewCardState`. Upstream computes these as `Float` (f32).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Overview {
    pub score_today: f32,
    pub score_month_diff: f32,
    pub score_year_diff: f32,
    pub total_count: i64,
}

/// `ScoreCardState.scores` for one bucket size, column-wise: `(days[i],
/// values[i])` is upstream's `Score(date, value)`; newest bucket first, `days[i]`
/// is the truncated bucket start, `values[i]` the average of its daily scores.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ScoreCardBucket {
    pub bucket_size: i32,
    pub days: Vec<Day>,
    pub values: Vec<f64>,
}

/// `BarCardState.entries` (`groupedSum` output) for one bucket size,
/// column-wise like [`ScoreCardBucket`]; newest bucket first, gaps left out.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BarCardBucket {
    pub bucket_size: i32,
    pub days: Vec<Day>,
    pub values: Vec<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FrequencyMonth {
    /// First day of the month.
    pub day: Day,
    /// Index 0 = Saturday, 1 = Sunday, ..., 6 = Friday.
    pub counts: [i64; 7],
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TargetCard {
    pub values: Vec<f64>,
    pub targets: Vec<f64>,
    pub intervals: Vec<i32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum DayOfWeek {
    Sunday,
    Monday,
    Tuesday,
    Wednesday,
    Thursday,
    Friday,
    Saturday,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Square {
    On,
    Off,
    Grey,
    Dimmed,
    Hatched,
}

/// `HistoryCardState`; `series` and `notesIndicators` run newest first from today
/// back to the oldest computed entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct HistoryCard {
    pub today: Day,
    pub first_weekday: DayOfWeek,
    pub default_square: Square,
    pub series: Vec<Square>,
    pub notes_indicators: Vec<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CsvExportResult {
    /// Zip entries in archive order.
    pub files: Vec<CsvFile>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CsvFile {
    pub name: String,
    pub content: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DbExportResult {
    pub path: String,
    pub dump: DbDump,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DbImportResult {
    /// `PRAGMA user_version` of the imported file before migration.
    pub source_version: i64,
    /// `LoopDBImporter.canHandle`; nothing is imported when false.
    pub can_handle: bool,
    /// Every habit in the app database afterwards, in `HabitList` order.
    pub habits: Vec<Habit>,
}

/// Raw rows of every table (except `sqlite_*`), ordered by rowid.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DbDump {
    pub user_version: i64,
    pub tables: BTreeMap<String, Vec<BTreeMap<String, serde_json::Value>>>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scores_get_matches_upstream_out_of_range_rule() {
        let s = Scores {
            from: 10,
            to: 12,
            values: vec![0.3, 0.2, 0.1],
        };
        assert_eq!(s.get(12), 0.3);
        assert_eq!(s.get(10), 0.1);
        assert_eq!(s.get(9), 0.0);
        assert_eq!(s.get(13), 0.0);
    }

    #[test]
    fn op_names_match_serde() {
        for op in [
            Op::Info,
            Op::Compute,
            Op::CsvExport,
            Op::DbExport,
            Op::DbImport,
            Op::DbDump,
        ] {
            assert_eq!(
                serde_json::to_value(op).unwrap(),
                serde_json::Value::String(op.as_str().into())
            );
        }
    }

    #[test]
    fn response_rejects_unknown_fields() {
        let line = r#"{"op":"info","ok":true,"bogus":1}"#;
        assert!(serde_json::from_str::<Response>(line).is_err());
    }
}
