//! Chart ViewModels shared by the detail cards and the widgets.
//!
//! Upstream computes the card data in core presenters (ported in
//! [`habits_domain::cards`]) but shapes it for drawing inside the Android
//! views: which dates get a month or year label, how many columns there are,
//! bar heights relative to the maximum, streak bar widths and shades,
//! punchcard marker sizes. That shaping is here, ported from:
//!
//! - `core/ui/views/HistoryChart.kt` (history card, history widget, editor)
//! - `activities/common/views/ScoreChart.kt`
//! - `core/ui/views/BarChart.kt` + `BarCardView.kt`
//! - `activities/common/views/StreakChart.kt`
//! - `activities/common/views/FrequencyChart.kt`
//! - `activities/common/views/TargetChart.kt` + `TargetCardView.kt`
//! - `activities/common/views/RingView.kt`
//!
//! Every chart lists its columns **left to right, oldest first**; the last
//! column is today's. Upstream draws the newest data at the right edge and
//! scrolls back in time, so shells right-align the columns and scroll left.
//!
//! Labels are computed in one pass from the oldest column, which is what
//! upstream draws when the whole series fits on screen. Upstream reruns the
//! pass from the leftmost *visible* column, so the first visible column of a
//! scrolled chart always shows a month (deviation views-1).

use facet::Facet;
use serde::{Deserialize, Serialize};

use habits_domain::cards::{self, HistorySquare};
use habits_domain::jvm;
use habits_domain::time::{count_weekday_occurrences_in_month, weekday_sequence};
use habits_domain::{Clock, ComputedHabit, DayOfWeek, Entry, Habit, LocalDate, Score, Streak};

use super::{DayPressAction, ViewPrefs, format};

/// History charts get at least this many week columns, so a chart is never
/// narrower than a phone screen (upstream fills the view's width with
/// columns of OFF squares before the first entry).
pub const MIN_HISTORY_COLUMNS: usize = 53;

/// Frequency charts get at least this many month columns (upstream fills the
/// view's width with empty months before the first entry).
pub const MIN_FREQUENCY_COLUMNS: usize = 24;

// ─── History ────────────────────────────────────────────────────────────

/// One day square of a history chart (`HistoryChart.Square`). Colours, as
/// upstream's `drawSquare`:
#[derive(Facet, Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(C)]
pub enum SquareState {
    /// Done: the habit's palette colour.
    On,
    /// Not done: the theme's low-contrast text colour.
    Off,
    /// Numerical, some amount but the target not met: medium-contrast text colour.
    Grey,
    /// Done automatically, or target met without an amount: the habit colour
    /// blended 50% with the card background.
    Dimmed,
    /// Skipped: like `Dimmed`, plus five diagonal background-coloured
    /// strokes in two opposite corners.
    Hatched,
}

impl From<HistorySquare> for SquareState {
    fn from(s: HistorySquare) -> Self {
        match s {
            HistorySquare::On => SquareState::On,
            HistorySquare::Off => SquareState::Off,
            HistorySquare::Grey => SquareState::Grey,
            HistorySquare::Dimmed => SquareState::Dimmed,
            HistorySquare::Hatched => SquareState::Hatched,
        }
    }
}

/// The colour of the notes dot in a square's top-right corner
/// (`HistoryChart.drawSquare`).
#[derive(Facet, Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(C)]
pub enum NotesDot {
    /// On `On` and `Grey` squares: the low-contrast text colour.
    LowContrast,
    /// On every other square: the habit's palette colour.
    HabitColor,
}

/// A calendar grid: one column per week, one row per weekday starting at
/// the first weekday, today in the last column.
#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct HistoryChartViewModel {
    /// Row labels, drawn right of the grid: "Sun", "Mon", … from the first weekday.
    pub weekday_labels: Vec<String>,
    /// The same as one letter ("S", "M", …), which upstream uses when the
    /// chart is under 80 dp wide.
    pub narrow_weekday_labels: Vec<String>,
    /// Oldest week first.
    pub columns: Vec<HistoryColumn>,
}

/// One week of a history chart.
#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct HistoryColumn {
    /// Above the column: a short month name, a year, or "".
    pub header: String,
    /// Up to 7 squares, top to bottom. The last column stops at today
    /// (future days are not drawn).
    pub cells: Vec<HistoryCell>,
}

/// One day of a history chart.
#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct HistoryCell {
    /// The date, as days since 2000-01-01 (send it back in events).
    pub day: i32,
    /// Day of the month, drawn centred in the square.
    pub day_label: String,
    pub square: SquareState,
    /// Set when the day has notes.
    pub notes_dot: Option<NotesDot>,
    pub is_today: bool,
    /// Only in the history editor.
    pub edit: Option<HistoryCellEdit>,
}

/// What the history editor needs to act on a day.
#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct HistoryCellEdit {
    /// The day's computed value: an `Entry` constant (yes/no) or the
    /// amount ×1000 (numerical).
    pub value: i32,
    /// The day's notes (popups prefill them).
    pub notes: String,
    /// The value a toggle writes (`Entry.nextToggleValue`).
    pub toggle_value: i32,
    pub short_press: DayPressAction,
    pub long_press: DayPressAction,
}

/// Number of week columns upstream needs so the oldest of `series_len` days
/// (today first) is on screen.
fn history_columns_needed(series_len: usize, first_weekday_offset: i32) -> usize {
    // `HistoryChart.draw`: the top-left square is
    // `(nColumns - 1) * 7 + firstWeekdayOffset` days before today.
    let oldest_offset = series_len.saturating_sub(1) as i32;
    let mut n = 1;
    while ((n - 1) * 7 + first_weekday_offset) < oldest_offset {
        n += 1;
    }
    n as usize
}

/// `HistoryChart.draw` with `nColumns` columns and no scrolling: the grid
/// for `series` (newest first, `series[k]` is `k` days before `today`) and
/// `notes_indicators` (same indexing). Days beyond the series get
/// `default_square`.
pub fn history_chart_from_series(
    series: &[HistorySquare],
    notes_indicators: &[bool],
    default_square: HistorySquare,
    today: LocalDate,
    first_weekday: DayOfWeek,
    n_columns: usize,
) -> HistoryChartViewModel {
    // HistoryChart.kt:113-118
    let first_weekday_offset =
        (today.day_of_week().days_since_sunday() - first_weekday.days_since_sunday() + 7) % 7;
    let n = n_columns.max(1) as i32;
    let top_left_offset = (n - 1) * 7 + first_weekday_offset;
    let top_left_date = today.minus(top_left_offset);

    let mut last_printed_month = "";
    let mut last_printed_year = String::new();
    let mut columns = Vec::with_capacity(n as usize);
    for column in 0..n {
        let top_offset = top_left_offset - 7 * column;
        let top_date = top_left_date.plus(7 * column);

        // HistoryChart.drawHeader (HistoryChart.kt:197-223)
        let month_text = format::short_month_name(top_date);
        let year_text = top_date.year().to_string();
        let header = if month_text != last_printed_month {
            last_printed_month = month_text;
            month_text.to_owned()
        } else if year_text != last_printed_year {
            last_printed_year = year_text.clone();
            year_text
        } else {
            String::new()
        };

        // HistoryChart.drawColumn / drawSquare (HistoryChart.kt:174-195, 235-236, 286-291)
        let mut cells = Vec::with_capacity(7);
        for row in 0..7 {
            let offset = top_offset - row;
            if offset < 0 {
                break;
            }
            let date = top_date.plus(row);
            let square = series
                .get(offset as usize)
                .copied()
                .unwrap_or(default_square);
            let has_notes = notes_indicators
                .get(offset as usize)
                .copied()
                .unwrap_or(false);
            let notes_dot = has_notes.then_some(match square {
                HistorySquare::On | HistorySquare::Grey => NotesDot::LowContrast,
                _ => NotesDot::HabitColor,
            });
            cells.push(HistoryCell {
                day: date.days_since_2000(),
                day_label: date.day().to_string(),
                square: square.into(),
                notes_dot,
                is_today: offset == 0,
                edit: None,
            });
        }
        columns.push(HistoryColumn { header, cells });
    }

    // Weekday names of the rows (HistoryChart.kt:132-141).
    let rows: Vec<DayOfWeek> = (0..7)
        .map(|row| top_left_date.plus(row).day_of_week())
        .collect();
    HistoryChartViewModel {
        weekday_labels: rows
            .iter()
            .map(|&d| format::short_weekday_name(d).to_owned())
            .collect(),
        narrow_weekday_labels: rows
            .iter()
            .map(|&d| format::narrow_weekday_name(d).to_owned())
            .collect(),
        columns,
    }
}

/// The history chart of a [`cards::HistoryCard`]: enough columns for the
/// whole series, and at least `min_columns`.
pub fn history_chart(card: &cards::HistoryCard, min_columns: usize) -> HistoryChartViewModel {
    let fwo =
        (card.today.day_of_week().days_since_sunday() - card.first_weekday.days_since_sunday() + 7)
            % 7;
    let n = history_columns_needed(card.series.len(), fwo).max(min_columns);
    history_chart_from_series(
        &card.series,
        &card.notes_indicators,
        card.default_square,
        card.today,
        card.first_weekday,
        n,
    )
}

/// What short and long presses on a day do (`HistoryCardPresenter`).
pub fn day_press_actions(
    is_numerical: bool,
    prefs: &ViewPrefs,
) -> (DayPressAction, DayPressAction) {
    if is_numerical {
        (DayPressAction::NumberPopup, DayPressAction::NumberPopup)
    } else if prefs.short_toggle_enabled {
        (DayPressAction::Toggle, DayPressAction::CheckmarkPopup)
    } else {
        (DayPressAction::CheckmarkPopup, DayPressAction::Toggle)
    }
}

/// The history editor's grid (`HistoryEditorDialog` over
/// `HistoryCardPresenter.buildState`): the history chart with each day's
/// computed value, notes, toggle target and press actions.
pub fn history_editor_chart(
    habit: &Habit,
    computed: &ComputedHabit,
    prefs: &ViewPrefs,
    clock: Clock,
    min_columns: usize,
) -> HistoryChartViewModel {
    let card = cards::history(habit, computed, clock);
    let mut chart = history_chart(&card, min_columns);
    let (short_press, long_press) = day_press_actions(habit.is_numerical(), prefs);
    for cell in chart.columns.iter_mut().flat_map(|c| c.cells.iter_mut()) {
        let entry = computed.computed_entries.get(LocalDate::new(cell.day));
        cell.edit = Some(HistoryCellEdit {
            value: entry.value,
            toggle_value: Entry::next_toggle_value(
                entry.value,
                prefs.skip_enabled,
                prefs.question_marks_enabled,
            ),
            notes: entry.notes,
            short_press,
            long_press,
        });
    }
    chart
}

// ─── Score ──────────────────────────────────────────────────────────────

/// The score line chart (`ScoreChart`).
#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct ScoreChartViewModel {
    /// Labels of the 5 horizontal grid lines, top to bottom (the line chart
    /// spans 100% at the top to 0% at the bottom): "100%" … "20%".
    pub grid_labels: Vec<String>,
    /// One point per bucket, oldest first. Consecutive points are joined by
    /// a line, and each has a round marker.
    pub points: Vec<ScorePoint>,
    /// The twelve short month names, January first. Not drawn: the widest
    /// sizes the columns (upstream's `maxMonthWidth`), so shells measure
    /// these rather than names of their own.
    pub month_names: Vec<String>,
}

/// One bucket of the score chart.
#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct ScorePoint {
    /// The bucket's first day, `YYYY-MM-DD`.
    pub date: String,
    /// Average score in the bucket, `0..=1`: the point's height.
    pub value: f64,
    /// First footer line: a short month name or a day of the month ("" for
    /// yearly buckets).
    pub label: String,
    /// Second footer line: a year, or "".
    pub year_label: String,
}

/// `ScoreChart` over `scores` (newest first, as `ScoreCardState.scores`).
pub fn score_chart_from_scores(scores: &[Score], bucket_size: i32) -> ScoreChartViewModel {
    // ScoreChart.drawFooter (ScoreChart.kt:196-236), run left to right.
    let mut previous_year_text = String::new();
    let mut previous_month_text = String::new();
    let mut skip_year = 0;
    let points = scores
        .iter()
        .rev()
        .map(|score| {
            let date = score.date;
            let year_text = date.year().to_string();
            let month_text = format::short_month_name(date);
            let day_text = date.day().to_string();
            let mut should_print_year = true;
            if year_text == previous_year_text {
                should_print_year = false;
            }
            if bucket_size >= 365 && date.year() % 2 != 0 {
                should_print_year = false;
            }
            if skip_year > 0 {
                skip_year -= 1;
                should_print_year = false;
            }
            let year_label = if should_print_year {
                previous_year_text = year_text.clone();
                previous_month_text.clear();
                skip_year = 1;
                year_text
            } else {
                String::new()
            };
            let label = if bucket_size < 365 {
                if month_text != previous_month_text {
                    previous_month_text = month_text.to_owned();
                    month_text.to_owned()
                } else {
                    day_text
                }
            } else {
                String::new()
            };
            ScorePoint {
                date: format::iso_date(date),
                value: score.value,
                label,
                year_label,
            }
        })
        .collect();
    // ScoreChart.drawGrid (ScoreChart.kt:238-261): 5 rows.
    let n_rows = 5;
    let grid_labels = (0..n_rows)
        .map(|i| format!("{}%", 100 - i * 100 / n_rows))
        .collect();
    ScoreChartViewModel {
        grid_labels,
        points,
        month_names: format::short_month_names(),
    }
}

/// The score chart of a [`cards::ScoreCard`].
pub fn score_chart(card: &cards::ScoreCard) -> ScoreChartViewModel {
    score_chart_from_scores(&card.scores, card.bucket_size)
}

// ─── Bar ────────────────────────────────────────────────────────────────

/// The bar chart (`core/ui/views/BarChart.kt`): one bar per bucket.
#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct BarChartViewModel {
    /// `max(largest value, 1)`: the value of a full-height bar.
    pub max_value: f64,
    /// Number of horizontal grid lines, evenly spaced, top one at full
    /// height (upstream `nGridlines - 1`).
    pub grid_lines: i32,
    /// Oldest bucket first.
    pub bars: Vec<BarColumn>,
}

/// One bucket of the bar chart.
#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct BarColumn {
    /// The bucket's first day, `YYYY-MM-DD`.
    pub date: String,
    /// Done in the bucket: the amount for numerical habits, the number of
    /// YES_MANUAL days for yes/no habits.
    pub value: f64,
    /// `value / max_value`, `0..=1`; 0 draws no bar.
    pub height: f64,
    /// Drawn above the bar (`toShortString`); "" when there is no bar.
    pub value_label: String,
    /// First axis line: a short month name, a day of the month or a year.
    pub label: String,
    /// Second axis line: a year, or "".
    pub year_label: String,
}

/// `BarChart.draw` for one series. `axis` and `values` are newest first,
/// as `BarCardView` builds them from `BarCardState.entries`.
pub fn bar_chart_from_series(axis: &[LocalDate], values: &[f64]) -> BarChartViewModel {
    // BarChart.kt:66-67: max over the whole series, at least 1.
    let max_value = values.iter().copied().fold(1.0, jvm::max);
    // BarChart.kt:142: `axis` is newest first, so `axis[0].daysUntil(axis[1])`
    // is negative and only a single-bucket axis counts as a large interval.
    let is_large_interval = axis.len() < 2 || axis[0].days_until(axis[1]) > 300;

    let n = axis.len().max(values.len());
    let mut prev_month = -1;
    let mut prev_year = -1;
    let mut bars = Vec::with_capacity(n);
    for data_column in (0..n).rev() {
        let value = values.get(data_column).copied().unwrap_or(0.0);
        // BarChart.kt:86: no bar and no label for zero.
        let (height, value_label) = if value <= 0.0 {
            (0.0, String::new())
        } else {
            (value / max_value, format::to_short_string(value))
        };
        // BarChart.kt:133-180 (drawAxis), left to right.
        let (date, label, year_label) = match axis.get(data_column) {
            None => (String::new(), String::new(), String::new()),
            Some(&date) => {
                let (year, month, day) = date.ymd();
                let (label, year_label) = if is_large_interval {
                    (year.to_string(), String::new())
                } else {
                    let label = if month != prev_month {
                        format::short_month_name(date).to_owned()
                    } else {
                        day.to_string()
                    };
                    let year_label = if year != prev_year {
                        year.to_string()
                    } else {
                        String::new()
                    };
                    (label, year_label)
                };
                prev_month = month;
                prev_year = year;
                (format::iso_date(date), label, year_label)
            }
        };
        bars.push(BarColumn {
            date,
            value,
            height,
            value_label,
            label,
            year_label,
        });
    }
    BarChartViewModel {
        max_value,
        grid_lines: 5,
        bars,
    }
}

/// The bar chart of a [`cards::BarCard`] (`BarCardView.setState`).
pub fn bar_chart(card: &cards::BarCard) -> BarChartViewModel {
    let axis: Vec<LocalDate> = card.entries.iter().map(|e| e.date).collect();
    let values: Vec<f64> = card
        .entries
        .iter()
        .map(|e| f64::from(e.value) / 1000.0)
        .collect();
    bar_chart_from_series(&axis, &values)
}

// ─── Streaks ────────────────────────────────────────────────────────────

/// A streak bar's fill (`StreakChart.percentageToColor`).
#[derive(Facet, Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(C)]
pub enum StreakShade {
    /// Under half the longest: the theme's low-contrast colour (`contrast20`).
    Grey,
    /// Half the longest or more: the habit colour at alpha 96/255.
    Light,
    /// 80% of the longest or more: the habit colour at alpha 192/255.
    Strong,
    /// The longest: the habit colour.
    Full,
}

/// The best-streaks chart (`StreakChart`): one centred bar per streak.
#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct StreakChartViewModel {
    /// Newest streak first, top to bottom.
    pub rows: Vec<StreakRow>,
}

/// One streak bar.
#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct StreakRow {
    /// Length in days.
    pub length: i32,
    /// 0 for the longest streak, 1 for the next, … A view with room for
    /// only `k` rows shows the rows with `length_rank < k`, in list order
    /// (upstream asks for that many best streaks).
    pub length_rank: i32,
    /// Drawn centred on the bar.
    pub length_label: String,
    /// Drawn left of the bar, e.g. "Jan 15, 2015" (hidden by upstream when
    /// the labels would leave the bars less than a quarter of the width).
    pub start_label: String,
    /// Drawn right of the bar.
    pub end_label: String,
    /// `length / longest`, `0..=1`: the bar's share of the width left after
    /// the labels. Upstream widens a bar to at least its label plus 1 em.
    pub fraction: f32,
    pub shade: StreakShade,
    /// Whether the length label uses the light text colour (`contrast0`,
    /// on bars from half the longest) instead of `contrast60`.
    pub light_text: bool,
}

/// `StreakChart` over `streaks` (as `habit.streaks.getBest(n)`: newest first).
pub fn streak_chart(streaks: &[Streak]) -> StreakChartViewModel {
    // StreakChart.updateMaxMinLengths / drawRow (StreakChart.kt:148-158, 221-246)
    let max_length = streaks.iter().map(|s| s.length()).max().unwrap_or(0);
    let mut by_length: Vec<Streak> = streaks.to_vec();
    by_length.sort_by(|a, b| b.compare_longer(*a));
    let rows = streaks
        .iter()
        .map(|&s| {
            let fraction = s.length() as f32 / max_length as f32;
            let shade = if fraction >= 1.0 {
                StreakShade::Full
            } else if fraction >= 0.8 {
                StreakShade::Strong
            } else if fraction >= 0.5 {
                StreakShade::Light
            } else {
                StreakShade::Grey
            };
            let length_rank = by_length.iter().position(|&o| o == s).unwrap_or(0) as i32;
            StreakRow {
                length: s.length(),
                length_rank,
                length_label: s.length().to_string(),
                start_label: format::long_date(s.start),
                end_label: format::long_date(s.end),
                fraction,
                shade,
                light_text: fraction >= 0.5,
            }
        })
        .collect();
    StreakChartViewModel { rows }
}

// ─── Frequency ──────────────────────────────────────────────────────────

/// The weekday punchcard (`FrequencyChart`): one column per month, one row
/// per weekday, a circle per cell sized by how often the habit was done.
#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct FrequencyChartViewModel {
    /// Row labels, drawn right of the grid: "Sun", "Mon", … from the first weekday.
    pub weekday_labels: Vec<String>,
    /// Oldest month first; the last is the current month.
    pub columns: Vec<FrequencyColumn>,
    /// The twelve short month names, January first. Not drawn: the widest
    /// sizes the columns (upstream measures every month's name).
    pub month_names: Vec<String>,
}

/// One month of the punchcard.
#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct FrequencyColumn {
    /// Footer: short month name.
    pub month_label: String,
    /// Below the month: the year under every February, else "".
    pub year_label: String,
    /// 7 cells, top to bottom (same rows as `weekday_labels`).
    pub cells: Vec<FrequencyCell>,
}

/// One weekday of one month.
#[derive(Facet, Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
pub struct FrequencyCell {
    /// Circle radius as a fraction of the largest (`0..=1`); 0 draws nothing.
    pub scale: f32,
    /// Circle colour, `0..=3`: 0 the grid colour (`contrast20`), 3 the habit
    /// colour, 1 and 2 mixes of the two (66% and 33% grid colour).
    pub shade: i32,
}

/// Kotlin `Float.roundToInt()` (`Math.round(float)`): half up.
fn round_half_up(x: f32) -> i32 {
    (f64::from(x) + 0.5).floor() as i32
}

/// The first day of the month `months` after `month_start`'s.
fn step_month(month_start: LocalDate, months: i32) -> LocalDate {
    let (y, m, _) = month_start.ymd();
    let index = y * 12 + (m - 1) + months;
    LocalDate::from_ymd(index.div_euclid(12), index.rem_euclid(12) + 1, 1)
}

/// `FrequencyChart.onDraw` over a [`cards::FrequencyCard`]: the months from
/// the oldest one with data (and at least `min_columns`) to `today`'s.
pub fn frequency_chart(
    card: &cards::FrequencyCard,
    today: LocalDate,
    min_columns: usize,
) -> FrequencyChartViewModel {
    let current = today.start_of_month();
    let (cy, cm, _) = current.ymd();
    let months_back = card
        .frequency
        .keys()
        .next()
        .filter(|oldest| oldest.is_older_than(current))
        .map_or(0, |oldest| {
            let (oy, om, _) = oldest.ymd();
            ((cy - oy) * 12 + (cm - om)) as usize
        });
    let n = (months_back + 1).max(min_columns);

    // FrequencyChart.getMaxFreq: at least 1.
    let max_freq = card
        .frequency
        .values()
        .flat_map(|v| v.iter().copied())
        .fold(1, i32::max);
    let rows = weekday_sequence(card.first_weekday);

    let columns = (0..n)
        .map(|i| {
            let month = step_month(current, i as i32 - (n as i32 - 1));
            let values = card.frequency.get(&month);
            let weekdays_in_month = count_weekday_occurrences_in_month(month);
            // FrequencyChart.drawColumn / drawMarker (FrequencyChart.kt:168-184, 231-245)
            let cells = rows
                .iter()
                .map(|weekday| {
                    let index = ((weekday.days_since_sunday() + 1) % 7) as usize;
                    let Some(values) = values else {
                        return FrequencyCell {
                            scale: 0.0,
                            shade: 0,
                        };
                    };
                    let value = values[index].max(0);
                    let scaling_factor = if card.is_numerical {
                        max_freq
                    } else {
                        weekdays_in_month[index]
                    };
                    let scale = 1.0_f32 / scaling_factor as f32 * value as f32;
                    FrequencyCell {
                        scale,
                        shade: round_half_up(3.0 * scale).min(3),
                    }
                })
                .collect();
            // FrequencyChart.drawFooter (FrequencyChart.kt:186-202)
            FrequencyColumn {
                month_label: format::short_month_name(month).to_owned(),
                year_label: if month.month() == 2 {
                    month.year().to_string()
                } else {
                    String::new()
                },
                cells,
            }
        })
        .collect();

    FrequencyChartViewModel {
        weekday_labels: format::short_weekday_names(card.first_weekday),
        columns,
        month_names: format::short_month_names(),
    }
}

// ─── Target ─────────────────────────────────────────────────────────────

/// The target progress bars (`TargetChart`), one row per period.
#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct TargetChartViewModel {
    pub rows: Vec<TargetRow>,
}

/// One period's progress bar.
#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct TargetRow {
    /// Left of the bar: "Today", "Week", "Month", "Quarter" or "Year".
    pub label: String,
    /// Done so far in the period.
    pub value: f64,
    /// The period's target.
    pub target: f64,
    /// The filled part of the bar, `0..=1` (1 when the target is 0).
    /// Upstream widens a non-empty fill to at least twice the corner radius.
    pub fraction: f32,
    /// Centred on the filled part, if it fits (`contrast0` text).
    pub completed_label: String,
    /// Centred on the empty part, if it fits (`contrast60` text).
    pub remaining_label: String,
}

/// `TargetChart` over a [`cards::TargetCard`].
pub fn target_chart(card: &cards::TargetCard) -> TargetChartViewModel {
    // TargetChart.drawRow (TargetChart.kt:120-144)
    let rows = card
        .values
        .iter()
        .zip(&card.targets)
        .zip(&card.intervals)
        .map(|((&value, &target), &interval)| {
            let fraction = if target > 0.0 {
                (value / target) as f32
            } else {
                1.0
            };
            TargetRow {
                label: format::interval_label(interval).to_owned(),
                value,
                target,
                fraction: fraction.min(1.0),
                completed_label: format::to_short_string(value),
                remaining_label: format::to_short_string(target - value),
            }
        })
        .collect();
    TargetChartViewModel { rows }
}

// ─── Ring ───────────────────────────────────────────────────────────────

/// `RingView`'s drawn fraction: `percentage` rounded to its 0.01 precision
/// (`RingView.kt:151`).
pub fn ring_fraction(percentage: f32) -> f32 {
    let precision = 0.01_f32;
    round_half_up(percentage / precision) as f32 * precision
}
