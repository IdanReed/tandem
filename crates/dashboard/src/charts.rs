//! Data for the two uPlot charts (score and bar), serialised into the page.
//! The browser only draws: values come straight from the domain cards and
//! the axis labels are computed here, following upstream's footer logic.

use habits_domain::LocalDate;
use habits_domain::cards::{BarCard, ScoreCard, to_short_string};
use serde::Serialize;

use crate::format::short_month;

/// At most this many buckets are sent (newest kept), so the scrollable
/// canvas stays within browser limits at one column per bucket.
pub const MAX_SCORE_BUCKETS: usize = 240;
pub const MAX_BAR_BUCKETS: usize = 300;

/// Score chart: one column per bucket, oldest first.
#[derive(Debug, Serialize)]
pub struct ScoreChartData {
    /// Two-line axis labels per column (upstream `ScoreChart.drawFooter`).
    pub labels: Vec<[String; 2]>,
    /// Average score per bucket, `0.0..=1.0`, as in `ScoreCard::scores`.
    pub values: Vec<f64>,
    pub bucket: i32,
}

/// Bar chart: one column per bucket with entries, oldest first.
#[derive(Debug, Serialize)]
pub struct BarChartData {
    /// Two-line axis labels per column (upstream `BarChart.drawAxis`).
    pub labels: Vec<[String; 2]>,
    /// Grouped sums ×1000, as in `BarCard::entries`.
    pub values: Vec<i32>,
    /// Bar captions: upstream `(value / 1000).toShortString()`.
    pub texts: Vec<String>,
    pub bucket: i32,
}

pub fn score_data(card: &ScoreCard) -> ScoreChartData {
    let newest: Vec<_> = card.scores.iter().take(MAX_SCORE_BUCKETS).collect();
    let dates: Vec<LocalDate> = newest.iter().rev().map(|s| s.date).collect();
    ScoreChartData {
        labels: score_labels(&dates, card.bucket_size),
        values: newest.iter().rev().map(|s| s.value).collect(),
        bucket: card.bucket_size,
    }
}

pub fn bar_data(card: &BarCard) -> BarChartData {
    let newest: Vec<_> = card.entries.iter().take(MAX_BAR_BUCKETS).collect();
    let dates: Vec<LocalDate> = newest.iter().rev().map(|e| e.date).collect();
    BarChartData {
        labels: bar_labels(&dates, card.bucket_size),
        values: newest.iter().rev().map(|e| e.value).collect(),
        texts: newest
            .iter()
            .rev()
            .map(|e| to_short_string(f64::from(e.value) / 1000.0))
            .collect(),
        bucket: card.bucket_size,
    }
}

/// Upstream `ScoreChart.drawFooter`, left (oldest) to right: the month name
/// when it changes, else the day; the year below when it changes, skipping
/// the column after a printed year (and odd years for yearly buckets).
pub fn score_labels(dates: &[LocalDate], bucket_size: i32) -> Vec<[String; 2]> {
    let mut previous_year = String::new();
    let mut previous_month = "";
    let mut skip_year = 0;
    dates
        .iter()
        .map(|&date| {
            let year = date.year().to_string();
            let month = short_month(date);
            let mut print_year = year != previous_year;
            if bucket_size >= 365 && date.year() % 2 != 0 {
                print_year = false;
            }
            if skip_year > 0 {
                skip_year -= 1;
                print_year = false;
            }
            let mut line2 = String::new();
            if print_year {
                previous_year = year.clone();
                previous_month = "";
                line2 = year;
                skip_year = 1;
            }
            let mut line1 = String::new();
            if bucket_size < 365 {
                if month != previous_month {
                    previous_month = month;
                    line1 = month.to_owned();
                } else {
                    line1 = date.day().to_string();
                }
            }
            [line1, line2]
        })
        .collect()
}

/// Upstream `BarChart.drawAxis`, left (oldest) to right: yearly buckets show
/// the year; others show the month name when it changes, else the day, and
/// the year below when it changes.
///
/// Upstream decides "yearly" with `axis[0].daysUntil(axis[1]) > 300` on a
/// newest-first axis, which is never true; we use the bucket size, which is
/// what that check intends (see docs/dashboard.md).
pub fn bar_labels(dates: &[LocalDate], bucket_size: i32) -> Vec<[String; 2]> {
    let large = bucket_size >= 365;
    let mut prev_month = -1;
    let mut prev_year = -1;
    dates
        .iter()
        .map(|&date| {
            let (y, m, d) = date.ymd();
            let labels = if large {
                [y.to_string(), String::new()]
            } else {
                let line1 = if m != prev_month {
                    short_month(date).to_owned()
                } else {
                    d.to_string()
                };
                let line2 = if y != prev_year {
                    y.to_string()
                } else {
                    String::new()
                };
                [line1, line2]
            };
            prev_month = m;
            prev_year = y;
            labels
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(y: i32, m: i32, day: i32) -> LocalDate {
        LocalDate::from_ymd(y, m, day)
    }

    #[test]
    fn score_footer_weeks() {
        let dates = [
            d(2020, 12, 27),
            d(2021, 1, 3),
            d(2021, 1, 10),
            d(2021, 1, 17),
        ];
        let l = score_labels(&dates, 7);
        assert_eq!(l[0], ["Dec".to_owned(), "2020".to_owned()]);
        // The column after a printed year never prints one.
        assert_eq!(l[1], ["Jan".to_owned(), String::new()]);
        // Printing a year resets the month, so it is printed again.
        assert_eq!(l[2], ["Jan".to_owned(), "2021".to_owned()]);
        assert_eq!(l[3], ["17".to_owned(), String::new()]);
    }

    #[test]
    fn score_footer_years() {
        let dates = [d(2023, 1, 1), d(2024, 1, 1), d(2025, 1, 1), d(2026, 1, 1)];
        let l = score_labels(&dates, 365);
        let years: Vec<_> = l.iter().map(|x| x[1].as_str()).collect();
        assert_eq!(years, ["", "2024", "", "2026"]);
        assert!(l.iter().all(|x| x[0].is_empty()));
    }

    #[test]
    fn bar_axis() {
        let dates = [d(2025, 12, 1), d(2026, 1, 1), d(2026, 2, 1)];
        let l = bar_labels(&dates, 31);
        assert_eq!(l[0], ["Dec".to_owned(), "2025".to_owned()]);
        assert_eq!(l[1], ["Jan".to_owned(), "2026".to_owned()]);
        assert_eq!(l[2], ["Feb".to_owned(), String::new()]);
        let weeks = bar_labels(&[d(2026, 1, 4), d(2026, 1, 11)], 7);
        assert_eq!(weeks[1], ["11".to_owned(), String::new()]);
        let years = bar_labels(&[d(2025, 1, 1), d(2026, 1, 1)], 365);
        assert_eq!(years[1], ["2026".to_owned(), String::new()]);
    }
}
