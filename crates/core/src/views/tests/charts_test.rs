//! Chart shaping. `HistoryChartTest`'s click tests are ported as date
//! mapping (they turn pixels into dates; here the cells carry their dates).
//! Everything else upstream only checks by rendering PNGs, so expectations
//! are derived from the drawing code (file:line cited).

use std::collections::BTreeMap;

use habits_domain::cards::{FrequencyCard, HistorySquare, TargetCard};
use habits_domain::{DayOfWeek, LocalDate, PaletteColor, Score, Streak};

use crate::views::charts::{
    FrequencyCell, NotesDot, SquareState, StreakShade, bar_chart_from_series, frequency_chart,
    history_chart_from_series, ring_fraction, score_chart_from_scores, streak_chart, target_chart,
};

fn ymd(y: i32, m: i32, d: i32) -> LocalDate {
    LocalDate::from_ymd(y, m, d)
}

// ── HistoryChartTest ──

/// `HistoryChartTest`'s series and notes (today = 2015-01-25).
fn history_test_input() -> (Vec<HistorySquare>, Vec<bool>) {
    let raw = [
        2, // today
        2, 1, 2, 1, 2, 1, 2, //
        2, 3, 3, 3, 3, 1, 2, //
        2, 1, 2, 1, 2, 2, 1, //
        1, 1, 1, 1, 2, 2, 2, //
        1, 3, 3, 3, 0, 0, 0, //
        0, 0, 0, 0, 0, 0, 0, //
        0, 0, 0, 1, 1, 1, 1, //
        2, 2, 2, 3, 3, 3, 1, //
        1, 2, 1, 2, 1, 1, 2, //
        1, 2, 1, 1, 1, 1, 2, //
        2, 2, 2, 2, 2, 1, 1, //
        1, 1, 2, 2, 1, 2, 1, //
        1, 1, 1, 1, 2, 2, 2,
    ];
    let series = raw
        .iter()
        .map(|v| match v {
            3 => HistorySquare::Hatched,
            2 => HistorySquare::On,
            1 => HistorySquare::Dimmed,
            _ => HistorySquare::Off,
        })
        .collect();
    let notes = (0..85).map(|i| i % 3 == 0).collect();
    (series, notes)
}

/// `HistoryChartTest.testClick` / `testLongClick`: at 400×200 the chart has
/// 14 columns (25 px squares). Clicks at (20, 46) and (2, 28) hit the top
/// left date, (163, 113) column 6 row 4, (336, 37) today; the header row
/// and the weekday axis hit no date. Short and long presses resolve the same
/// date; what each does is `day_press_actions` (see `show_test.rs`).
#[test]
fn test_click_dates() {
    let (series, notes) = history_test_input();
    let today = ymd(2015, 1, 25);
    let chart = history_chart_from_series(
        &series,
        &notes,
        HistorySquare::Off,
        today,
        DayOfWeek::Sunday,
        14,
    );

    assert_eq!(chart.columns.len(), 14);
    // Click top left date.
    let top_left = &chart.columns[0].cells[0];
    assert_eq!(top_left.day, ymd(2014, 10, 26).days_since_2000());
    // Click date in the middle: col 6, row 4 → offset 6 * 7 + 3.
    let middle = &chart.columns[6].cells[3];
    assert_eq!(middle.day, ymd(2014, 12, 10).days_since_2000());
    // Click today: col 13, row 1.
    let today_cell = &chart.columns[13].cells[0];
    assert_eq!(today_cell.day, today.days_since_2000());
    assert!(today_cell.is_today);
    // Header and right axis: no cells there (headers are column labels,
    // and there is no 15th column). Future days aren't cells either.
    assert_eq!(chart.columns[13].cells.len(), 1);
}

/// `HistoryChart.drawSquare` (HistoryChart.kt:226-292): squares by offset,
/// `defaultSquare` past the series, notes dots coloured by square.
#[test]
fn history_squares_and_notes_dots() {
    let (series, notes) = history_test_input();
    let today = ymd(2015, 1, 25);
    let chart = history_chart_from_series(
        &series,
        &notes,
        HistorySquare::Off,
        today,
        DayOfWeek::Sunday,
        14,
    );
    let cell = |offset: i32| {
        let date = today.minus(offset).days_since_2000();
        chart
            .columns
            .iter()
            .flat_map(|c| &c.cells)
            .find(|c| c.day == date)
            .unwrap()
    };

    // series[0] = ON, notes[0]: a low-contrast dot on ON squares.
    assert_eq!(cell(0).square, SquareState::On);
    assert_eq!(cell(0).notes_dot, Some(NotesDot::LowContrast));
    // series[9] = HATCHED, notes[9]: a habit-colour dot.
    assert_eq!(cell(9).square, SquareState::Hatched);
    assert_eq!(cell(9).notes_dot, Some(NotesDot::HabitColor));
    // series[45] = OFF (2014-12-10), notes[45].
    assert_eq!(cell(45).square, SquareState::Off);
    assert_eq!(cell(45).notes_dot, Some(NotesDot::HabitColor));
    // series[13] = DIMMED, no notes.
    assert_eq!(cell(13).square, SquareState::Dimmed);
    assert_eq!(cell(13).notes_dot, None);
    // The series has 92 days but only 85 notes indicators.
    assert_eq!(cell(90).square, SquareState::On);
    assert_eq!(cell(90).notes_dot, None);
    assert_eq!(cell(90).day_label, "27"); // 2014-10-27

    // A 15th column reaches past the series: the default square.
    let wider = history_chart_from_series(
        &series,
        &notes,
        HistorySquare::Off,
        today,
        DayOfWeek::Sunday,
        15,
    );
    let first = &wider.columns[0].cells;
    assert_eq!(first[0].day, today.minus(98).days_since_2000());
    assert!(first.iter().all(|c| c.square == SquareState::Off));
    assert!(first.iter().all(|c| c.notes_dot.is_none()));
}

/// `HistoryChart.drawHeader` (HistoryChart.kt:197-223): the month name when
/// it changes, else the year when it changes, else nothing. With all 14
/// columns on screen this is exactly upstream's pass.
#[test]
fn history_headers() {
    let (series, notes) = history_test_input();
    let chart = history_chart_from_series(
        &series,
        &notes,
        HistorySquare::Off,
        ymd(2015, 1, 25),
        DayOfWeek::Sunday,
        14,
    );
    let headers: Vec<&str> = chart.columns.iter().map(|c| c.header.as_str()).collect();
    assert_eq!(
        headers,
        [
            "Oct", "Nov", "2014", "", "", "", "Dec", "", "", "", "Jan", "2015", "", ""
        ]
    );
    assert_eq!(
        chart.weekday_labels,
        ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"]
    );
    assert_eq!(
        chart.narrow_weekday_labels,
        ["S", "M", "T", "W", "T", "F", "S"]
    );
}

/// `HistoryChartTest.testDrawWeekDay`: Monday first. The rows start on
/// Monday and the last column ends on today (Sunday).
#[test]
fn test_draw_week_day() {
    let (series, notes) = history_test_input();
    let today = ymd(2015, 1, 25);
    let chart = history_chart_from_series(
        &series,
        &notes,
        HistorySquare::Off,
        today,
        DayOfWeek::Monday,
        14,
    );
    assert_eq!(
        chart.weekday_labels,
        ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"]
    );
    // HistoryChart.kt:113-118: firstWeekdayOffset = 6.
    assert_eq!(
        chart.columns[0].cells[0].day,
        ymd(2014, 10, 20).days_since_2000()
    );
    let last = chart.columns.last().unwrap();
    assert_eq!(last.cells.len(), 7);
    assert_eq!(last.cells[6].day, today.days_since_2000());
}

// ── ScoreChart (ScoreChart.kt:196-261) ──

fn scores(dates: &[LocalDate]) -> Vec<Score> {
    // newest first, like ScoreCardState.scores
    dates
        .iter()
        .rev()
        .enumerate()
        .map(|(i, &date)| Score {
            date,
            value: 0.1 * i as f64,
        })
        .collect()
}

fn labels(chart: &crate::views::charts::ScoreChartViewModel) -> Vec<(&str, &str)> {
    chart
        .points
        .iter()
        .map(|p| (p.label.as_str(), p.year_label.as_str()))
        .collect()
}

#[test]
fn score_footer_daily() {
    let dates: Vec<LocalDate> = (0..6).map(|i| ymd(2014, 12, 29).plus(i)).collect();
    let chart = score_chart_from_scores(&scores(&dates), 1);
    assert_eq!(
        labels(&chart),
        [
            ("Dec", "2014"),
            ("30", ""),
            ("31", ""),
            ("Jan", "2015"),
            ("2", ""),
            ("3", "")
        ]
    );
    assert_eq!(chart.grid_labels, ["100%", "80%", "60%", "40%", "20%"]);
    assert_eq!(chart.points[0].date, "2014-12-29");
    // Oldest first: the newest score (value 0.0) is last.
    assert_eq!(chart.points[5].value, 0.0);
}

/// A year printed on one column can't be printed on the next (`skipYear`),
/// and printing a year resets the month, so "Jan" shows twice.
#[test]
fn score_footer_skip_year_quirk() {
    let dates = [ymd(2014, 12, 28), ymd(2015, 1, 4), ymd(2015, 1, 11)];
    let chart = score_chart_from_scores(&scores(&dates), 7);
    assert_eq!(
        labels(&chart),
        [("Dec", "2014"), ("Jan", ""), ("Jan", "2015")]
    );
}

/// Yearly buckets: no first line, and only even years get a label.
#[test]
fn score_footer_yearly() {
    let dates: Vec<LocalDate> = (2009..=2015).map(|y| ymd(y, 1, 1)).collect();
    let chart = score_chart_from_scores(&scores(&dates), 365);
    assert_eq!(
        labels(&chart),
        [
            ("", ""),
            ("", "2010"),
            ("", ""),
            ("", "2012"),
            ("", ""),
            ("", "2014"),
            ("", "")
        ]
    );
}

// ── BarChart (BarChart.kt:66-180) ──

/// `BarChartTest`'s data: 101 days of axis, 11 values.
#[test]
fn bar_chart_test_data() {
    let today = ymd(2015, 1, 25);
    let axis: Vec<LocalDate> = (0..=100).map(|i| today.minus(i)).collect();
    let series = [
        200.0, 0.0, 150.0, 137.0, 0.0, 0.0, 500.0, 30.0, 100.0, 0.0, 300.0,
    ];
    let chart = bar_chart_from_series(&axis, &series);

    assert_eq!(chart.max_value, 500.0);
    assert_eq!(chart.grid_lines, 5);
    assert_eq!(chart.bars.len(), 101);
    // Oldest first: 2014-10-17.
    let first = &chart.bars[0];
    assert_eq!(
        (
            first.date.as_str(),
            first.label.as_str(),
            first.year_label.as_str()
        ),
        ("2014-10-17", "Oct", "2014")
    );
    assert_eq!(
        (
            chart.bars[1].label.as_str(),
            chart.bars[1].year_label.as_str()
        ),
        ("18", "")
    );
    assert_eq!(chart.bars[15].label, "Nov"); // 2014-11-01
    assert_eq!(
        (
            chart.bars[76].label.as_str(),
            chart.bars[76].year_label.as_str()
        ),
        ("Jan", "2015")
    );
    // Values beyond the series are zero: no bar, no label.
    assert_eq!(chart.bars[50].height, 0.0);
    assert_eq!(chart.bars[50].value_label, "");
    // Today: 200 of 500.
    let today_bar = &chart.bars[100];
    assert_eq!(today_bar.value, 200.0);
    assert_eq!(today_bar.height, 0.4);
    assert_eq!(today_bar.value_label, "200");
    assert_eq!(chart.bars[94].height, 1.0); // 500
    assert_eq!(chart.bars[93].value_label, "30");
    assert_eq!(chart.bars[97].value_label, "137");
    assert_eq!(chart.bars[99].value_label, ""); // 0
}

/// BarChart.kt:66-67: the maximum is at least 1.
#[test]
fn bar_chart_max_is_at_least_one() {
    let axis = [ymd(2015, 1, 25), ymd(2015, 1, 24)];
    let chart = bar_chart_from_series(&axis, &[0.5, 0.0]);
    assert_eq!(chart.max_value, 1.0);
    assert_eq!(chart.bars[1].height, 0.5);
    assert_eq!(chart.bars[1].value_label, "0.5");
}

/// BarChart.kt:142: `axis` is newest first, so `axis[0].daysUntil(axis[1])`
/// is negative and yearly buckets still get month/day labels; only a single
/// bucket is a "large interval" (year only).
#[test]
fn bar_chart_large_interval_quirk() {
    let yearly = [ymd(2015, 1, 1), ymd(2014, 1, 1), ymd(2013, 1, 1)];
    let chart = bar_chart_from_series(&yearly, &[3.0, 200.0, 150.0]);
    let labels: Vec<(&str, &str)> = chart
        .bars
        .iter()
        .map(|b| (b.label.as_str(), b.year_label.as_str()))
        .collect();
    assert_eq!(labels, [("Jan", "2013"), ("1", "2014"), ("1", "2015")]);

    let single = bar_chart_from_series(&[ymd(2015, 1, 1)], &[3.0]);
    assert_eq!(single.bars[0].label, "2015");
    assert_eq!(single.bars[0].year_label, "");
}

// ── StreakChart (StreakChart.kt:148-246) ──

#[test]
fn streak_bars() {
    let streaks = [
        Streak::new(ymd(2015, 1, 20), ymd(2015, 1, 25)), // 6
        Streak::new(ymd(2015, 1, 1), ymd(2015, 1, 10)),  // 10
        Streak::new(ymd(2014, 12, 1), ymd(2014, 12, 8)), // 8
        Streak::new(ymd(2014, 11, 1), ymd(2014, 11, 5)), // 5
        Streak::new(ymd(2014, 10, 1), ymd(2014, 10, 2)), // 2
    ];
    let chart = streak_chart(&streaks);
    let rows: Vec<(i32, i32, StreakShade, bool)> = chart
        .rows
        .iter()
        .map(|r| (r.length, r.length_rank, r.shade, r.light_text))
        .collect();
    assert_eq!(
        rows,
        [
            (6, 2, StreakShade::Light, true),
            (10, 0, StreakShade::Full, true),
            (8, 1, StreakShade::Strong, true),
            (5, 3, StreakShade::Light, true),
            (2, 4, StreakShade::Grey, false),
        ]
    );
    assert_eq!(chart.rows[0].fraction, 0.6);
    assert_eq!(chart.rows[0].start_label, "Jan 20, 2015");
    assert_eq!(chart.rows[0].end_label, "Jan 25, 2015");
    assert_eq!(chart.rows[0].length_label, "6");
    assert!(streak_chart(&[]).rows.is_empty());
}

// ── FrequencyChart (FrequencyChart.kt:96-245) ──

fn frequency_card(frequency: BTreeMap<LocalDate, [i32; 7]>, is_numerical: bool) -> FrequencyCard {
    FrequencyCard {
        color: PaletteColor(8),
        first_weekday: DayOfWeek::Sunday,
        frequency,
        is_numerical,
    }
}

fn cells(column: &crate::views::charts::FrequencyColumn) -> Vec<(f32, i32)> {
    column.cells.iter().map(|c| (c.scale, c.shade)).collect()
}

/// Yes/no: each weekday's count over that weekday's occurrences in the
/// month; the shade is `min(3, round(3 * scale))`.
#[test]
fn frequency_markers_yes_no() {
    // December 2014 starts on a Monday: Mon, Tue, Wed occur 5 times.
    // [sat, sun, mon, tue, wed, thu, fri]
    let mut map = BTreeMap::new();
    map.insert(ymd(2014, 12, 1), [3, 4, 5, 2, 0, 2, 1]);
    let chart = frequency_chart(&frequency_card(map, false), ymd(2015, 1, 25), 3);

    let months: Vec<(&str, &str)> = chart
        .columns
        .iter()
        .map(|c| (c.month_label.as_str(), c.year_label.as_str()))
        .collect();
    assert_eq!(months, [("Nov", ""), ("Dec", ""), ("Jan", "")]);
    assert_eq!(
        chart.weekday_labels,
        ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"]
    );
    // Rows from Sunday.
    assert_eq!(
        cells(&chart.columns[1]),
        [
            (1.0, 3),  // Sun 4/4
            (1.0, 3),  // Mon 5/5
            (0.4, 1),  // Tue 2/5
            (0.0, 0),  // Wed 0/5
            (0.5, 2),  // Thu 2/4: 1.5 rounds up
            (0.25, 1), // Fri 1/4
            (0.75, 2), // Sat 3/4: 2.25
        ]
    );
    // A month without data draws nothing.
    assert!(chart.columns[0].cells.iter().all(|&c| c
        == FrequencyCell {
            scale: 0.0,
            shade: 0
        }));
}

/// Numerical: every value over the largest (at least 1), negatives as 0.
#[test]
fn frequency_markers_numerical() {
    let mut map = BTreeMap::new();
    map.insert(ymd(2014, 12, 1), [0, 4000, 2000, -1, 0, 0, 0]);
    map.insert(ymd(2014, 11, 1), [1000, 0, 0, 0, 0, 0, 0]);
    let chart = frequency_chart(&frequency_card(map, true), ymd(2015, 1, 25), 1);

    // From the oldest month with data to the current one.
    assert_eq!(chart.columns.len(), 3);
    assert_eq!(
        cells(&chart.columns[1]),
        [
            (1.0, 3), // Sun 4000
            (0.5, 2), // Mon 2000
            (0.0, 0), // Tue -1
            (0.0, 0),
            (0.0, 0),
            (0.0, 0),
            (0.0, 0), // Sat 0
        ]
    );
    assert_eq!(
        chart.columns[0].cells[6],
        FrequencyCell {
            scale: 0.25,
            shade: 1
        }
    );
}

/// FrequencyChart.kt:194: the year goes under February only.
#[test]
fn frequency_year_under_february() {
    let chart = frequency_chart(&frequency_card(BTreeMap::new(), false), ymd(2015, 3, 10), 4);
    let months: Vec<(&str, &str)> = chart
        .columns
        .iter()
        .map(|c| (c.month_label.as_str(), c.year_label.as_str()))
        .collect();
    assert_eq!(
        months,
        [("Dec", ""), ("Jan", ""), ("Feb", "2015"), ("Mar", "")]
    );
}

// ── TargetChart (TargetChart.kt:120-164) ──

#[test]
fn target_rows() {
    let card = TargetCard {
        color: PaletteColor(1),
        values: vec![1.5, 3.0, 20.0],
        targets: vec![2.0, 2.0, 0.0],
        intervals: vec![1, 7, 30],
    };
    let chart = target_chart(&card);
    let rows: Vec<(&str, f32, &str, &str)> = chart
        .rows
        .iter()
        .map(|r| {
            (
                r.label.as_str(),
                r.fraction,
                r.completed_label.as_str(),
                r.remaining_label.as_str(),
            )
        })
        .collect();
    assert_eq!(
        rows,
        [
            ("Today", 0.75, "1.5", "0.5"),
            ("Week", 1.0, "3", "-1"),
            ("Month", 1.0, "20", "-20"),
        ]
    );
}

/// RingView.kt:151: the arc is the percentage rounded to 0.01.
#[test]
fn ring_rounds_to_hundredths() {
    assert_eq!(ring_fraction(0.4749), 47.0_f32 * 0.01);
    assert_eq!(ring_fraction(0.4751), 48.0_f32 * 0.01);
    assert_eq!(ring_fraction(0.0), 0.0);
    assert_eq!(ring_fraction(1.0), 1.0);
}
