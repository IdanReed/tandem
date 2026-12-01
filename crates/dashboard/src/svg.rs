//! Server-rendered SVG: the score ring, the history calendar, the frequency
//! punchcard and the streak bars. Each is a port of the upstream view's
//! drawing code (cited per function) onto a fixed grid; colours come from
//! the `--h…` custom properties set by [`crate::theme::Vars`].

use std::fmt::Write;

use habits_domain::LocalDate;
use habits_domain::cards::{FrequencyCard, HistoryCard, HistorySquare, StreakCard};
use habits_domain::time::{count_weekday_occurrences_in_month, weekday_sequence};

use crate::format::{escape, full_date, long_date, short_month, short_weekday};
use crate::theme::{Theme, Vars};

/// Approximate advance of one character of the chart font, in em.
const CHAR_EM: f64 = 0.6;

fn text_width(s: &str, font_px: f64) -> f64 {
    s.chars().count() as f64 * font_px * CHAR_EM
}

/// Upstream `RingView`: an arc from 12 o'clock, clockwise, rounded to
/// `precision` (the list uses 1/16).
pub fn ring(fraction: f64, size: f64, thickness: f64, precision: f64) -> String {
    let steps = (fraction / precision).round();
    let pct = (steps * precision * 100.0).clamp(0.0, 100.0);
    let c = size / 2.0;
    let r = (size - thickness) / 2.0;
    format!(
        concat!(
            r#"<svg class="ring" width="{s}" height="{s}" viewBox="0 0 {s} {s}" aria-hidden="true">"#,
            r#"<circle class="ring-bg" cx="{c}" cy="{c}" r="{r}" stroke-width="{t}"/>"#,
            r#"<circle class="ring-fg" cx="{c}" cy="{c}" r="{r}" stroke-width="{t}" pathLength="100" "#,
            r#"stroke-dasharray="{p} 100" transform="rotate(-90 {c} {c})"/></svg>"#
        ),
        s = size,
        c = c,
        r = r,
        t = thickness,
        p = fmt_num(pct),
    )
}

/// Trims trailing zeros: `12.50` → `12.5`, `3.00` → `3`.
fn fmt_num(v: f64) -> String {
    let s = format!("{v:.2}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" {
        "0".to_owned()
    } else {
        s.to_owned()
    }
}

/// Per-habit colours used by the calendar, for both schemes.
pub fn history_vars(card: &HistoryCard) -> String {
    let dim = |t: &Theme| t.color(card.color).blend_with(t.card, 0.5);
    Vars::new()
        .with("hs-on", |t| t.color(card.color))
        .with("hs-on-t", |t| t.square_text(t.color(card.color)))
        .with("hs-dim", dim)
        .with("hs-dim-t", move |t| t.square_text(dim(t)))
        .with("hs-off", |t| t.low)
        .with("hs-off-t", |t| t.square_text(t.low))
        .with("hs-grey", |t| t.medium)
        .with("hs-grey-t", |t| t.square_text(t.medium))
        .with("hs-card", |t| t.card)
        .finish()
}

/// History calendar geometry. Like the punchcard's, the SVG declares its
/// column width and the width of the label column on its right
/// (`data-col`, `data-fixed`), so `app.js` can show whole columns only.
const CELL: f64 = 20.0;
const SQUARE: f64 = 18.0;
const HISTORY_FONT: f64 = 10.0;
const WEEKDAY_COL: f64 = 34.0;

/// Upstream `HistoryChart.draw` with a fixed square size: one column per
/// week, newest on the right, at least `min_weeks` columns (older days use
/// the card's default square). `notes(date)` gives the note shown in a
/// square's tooltip.
pub fn history(
    card: &HistoryCard,
    min_weeks: usize,
    notes: &dyn Fn(LocalDate) -> String,
) -> String {
    let today = card.today;
    let first_weekday_offset =
        (today.day_of_week().days_since_sunday() - card.first_weekday.days_since_sunday() + 7) % 7;
    // Columns until the top-left square's offset reaches the oldest day.
    let oldest_offset = card.series.len() as i32 - 1;
    let needed = if oldest_offset <= first_weekday_offset {
        1
    } else {
        (oldest_offset - first_weekday_offset + 6) / 7 + 1
    };
    let n_columns = (needed as usize).max(min_weeks) as i32;
    let top_left_offset = (n_columns - 1) * 7 + first_weekday_offset;
    let top_left_date = today.minus(top_left_offset);

    let width = n_columns as f64 * CELL + WEEKDAY_COL;
    let height = 8.0 * CELL;
    let mut s = String::new();
    let _ = write!(
        s,
        r#"<svg class="hist tv" width="{width}" height="{height}" viewBox="0 0 {width} {height}" style="{vars}" data-col="{CELL}" data-fixed="{WEEKDAY_COL}" role="img" aria-label="Calendar">"#,
        vars = history_vars(card),
    );

    // Month / year header (upstream `drawHeader`), with its overflow logic.
    let mut last_month = "";
    let mut last_year = String::new();
    let mut overflow = 0.0_f64;
    s.push_str("\n<g class=\"hist-head\">");
    for column in 0..n_columns {
        let date = top_left_date.plus(7 * column);
        let month = short_month(date);
        let year = date.year().to_string();
        let text = if month != last_month {
            last_month = month;
            month.to_owned()
        } else if year != last_year {
            last_year = year.clone();
            year
        } else {
            String::new()
        };
        if !text.is_empty() {
            let _ = write!(
                s,
                r#"<text x="{}" y="{}">{}</text>"#,
                fmt_num(overflow + column as f64 * CELL),
                fmt_num(CELL / 2.0),
                text
            );
        }
        overflow += text_width(&text, HISTORY_FONT) + 0.1 * CELL;
        overflow = (overflow - CELL).max(0.0);
    }
    s.push_str("</g>\n");

    // Squares (upstream `drawColumn` / `drawSquare`).
    for column in 0..n_columns {
        let top_offset = top_left_offset - 7 * column;
        let top_date = top_left_date.plus(7 * column);
        for row in 0..7 {
            let offset = top_offset - row;
            if offset < 0 {
                break;
            }
            let date = top_date.plus(row);
            let x = column as f64 * CELL;
            let y = (row + 1) as f64 * CELL;
            square(&mut s, card, offset as usize, date, x, y, notes);
        }
    }

    // Weekday names on the right.
    s.push_str("<g class=\"hist-wd\">");
    for row in 0..7 {
        let date = top_left_date.plus(row);
        let _ = write!(
            s,
            r#"<text x="{}" y="{}">{}</text>"#,
            fmt_num(n_columns as f64 * CELL + 3.0),
            fmt_num((row + 1) as f64 * CELL + SQUARE / 2.0),
            short_weekday(date.day_of_week())
        );
    }
    s.push_str("</g>\n</svg>");
    s
}

fn square(
    s: &mut String,
    card: &HistoryCard,
    offset: usize,
    date: LocalDate,
    x: f64,
    y: f64,
    notes: &dyn Fn(LocalDate) -> String,
) {
    let value = card
        .series
        .get(offset)
        .copied()
        .unwrap_or(card.default_square);
    let has_notes = card.notes_indicators.get(offset).copied().unwrap_or(false);
    let (class, label) = match value {
        HistorySquare::On => ("on", "Done"),
        HistorySquare::Off => ("off", "Not done"),
        HistorySquare::Grey => ("grey", "Below target"),
        HistorySquare::Dimmed => ("dim", "Done (auto)"),
        HistorySquare::Hatched => ("hatch", "Skipped"),
    };
    let w = SQUARE;
    let in_series = offset < card.series.len();
    let _ = write!(s, r#"<g class="sq {class}""#);
    if has_notes {
        s.push_str(r#" data-notes="1""#);
    }
    s.push('>');
    if in_series {
        let note = notes(date);
        let _ = write!(s, "<title>{}: {label}", full_date(date));
        if !note.is_empty() {
            let _ = write!(s, "\n{}", escape(&note));
        }
        s.push_str("</title>");
    }
    let _ = write!(
        s,
        r#"<rect x="{}" y="{}" width="{w}" height="{w}" rx="{}"/>"#,
        fmt_num(x),
        fmt_num(y),
        fmt_num(w * 0.15)
    );
    if value == HistorySquare::Hatched {
        s.push_str(r#"<path class="hatch-lines" d=""#);
        let mut k = w / 10.0;
        for _ in 0..5 {
            let _ = write!(
                s,
                "M{} {}L{} {}M{} {}L{} {}",
                fmt_num(x + k),
                fmt_num(y),
                fmt_num(x),
                fmt_num(y + k),
                fmt_num(x + w - k),
                fmt_num(y + w),
                fmt_num(x + w),
                fmt_num(y + w - k)
            );
            k += w / 5.0;
        }
        s.push_str(r#""/>"#);
    }
    let _ = write!(
        s,
        r#"<text x="{}" y="{}">{}</text>"#,
        fmt_num(x + w / 2.0),
        fmt_num(y + w / 2.0),
        date.day()
    );
    if has_notes {
        let _ = write!(
            s,
            r#"<circle class="note" cx="{}" cy="{}" r="{}"/>"#,
            fmt_num(x + w - w / 5.0),
            fmt_num(y + w / 5.0),
            fmt_num((w / 12.0).max(2.0))
        );
    }
    s.push_str("</g>\n");
}

/// Frequency punchcard geometry.
const FQ_COL: f64 = 30.0;
const FQ_ROW: f64 = 22.0;
const FQ_LABEL_COL: f64 = 36.0;

/// The four marker colours (upstream `FrequencyChart.initColors`).
pub fn frequency_vars(card: &FrequencyCard) -> String {
    let p = |t: &Theme| t.color(card.color);
    Vars::new()
        .with("fq0", |t| t.contrast20)
        .with("fq1", move |t| t.contrast20.mix(p(t), 0.66))
        .with("fq2", move |t| t.contrast20.mix(p(t), 0.33))
        .with("fq3", p)
        .finish()
}

fn add_months(d: LocalDate, months: i32) -> LocalDate {
    let (y, m, _) = d.ymd();
    let total = y * 12 + (m - 1) + months;
    LocalDate::from_ymd(total.div_euclid(12), total.rem_euclid(12) + 1, 1)
}

/// Upstream `FrequencyChart`: one column per month (oldest month with data,
/// at least `min_months` back, up to this month), one row per weekday from
/// the first weekday, a circle per cell scaled by how often the habit was
/// done on that weekday.
pub fn frequency(card: &FrequencyCard, today: LocalDate, min_months: i32) -> String {
    let this_month = today.start_of_month();
    let oldest = card.frequency.keys().next().copied().unwrap_or(this_month);
    let (oy, om, _) = oldest.ymd();
    let (ty, tm, _) = this_month.ymd();
    let span = (ty * 12 + tm) - (oy * 12 + om) + 1;
    let n_months = span.max(min_months);
    let first = add_months(this_month, -(n_months - 1));

    // Upstream `getMaxFreq`: at least 1.
    let max_freq = card
        .frequency
        .values()
        .flat_map(|v| v.iter().copied())
        .fold(1, i32::max);

    let grid_w = n_months as f64 * FQ_COL;
    let width = grid_w + FQ_LABEL_COL;
    let height = 7.0 * FQ_ROW + 34.0;
    let mut s = String::new();
    let _ = write!(
        s,
        r#"<svg class="freq tv" width="{width}" height="{height}" viewBox="0 0 {width} {height}" style="{}" data-col="{FQ_COL}" data-fixed="{FQ_LABEL_COL}" role="img" aria-label="Frequency">"#,
        frequency_vars(card)
    );

    // Grid lines and weekday labels (upstream `drawGrid`).
    let weekdays = weekday_sequence(card.first_weekday);
    s.push_str(r#"<g class="freq-grid">"#);
    for row in 0..=7 {
        let y = row as f64 * FQ_ROW + 0.5;
        let _ = write!(s, r#"<line x1="0" y1="{y}" x2="{width}" y2="{y}"/>"#);
    }
    s.push_str("</g>\n<g class=\"freq-wd\">");
    for (row, wd) in weekdays.iter().enumerate() {
        let _ = write!(
            s,
            r#"<text x="{}" y="{}">{}</text>"#,
            fmt_num(grid_w + 6.0),
            fmt_num(row as f64 * FQ_ROW + FQ_ROW / 2.0),
            short_weekday(*wd)
        );
    }
    s.push_str("</g>\n");

    // Columns (upstream `drawColumn` / `drawMarker` / `drawFooter`).
    s.push_str("<g class=\"freq-dots\">\n");
    let mut footer = String::new();
    for i in 0..n_months {
        let month = add_months(first, i);
        let cx = i as f64 * FQ_COL + FQ_COL / 2.0;
        if let Some(values) = card.frequency.get(&month) {
            let occurrences = count_weekday_occurrences_in_month(month);
            for (row, wd) in weekdays.iter().enumerate() {
                let idx = ((wd.days_since_sunday() + 1) % 7) as usize;
                let value = values[idx].max(0);
                let scaling = if card.is_numerical {
                    max_freq
                } else {
                    occurrences[idx]
                };
                let scale = value as f32 / scaling as f32;
                let padding = FQ_ROW * 0.2;
                let max_radius = (FQ_ROW - 2.0 * padding) / 2.0;
                let radius = max_radius * f64::from(scale);
                if radius <= 0.0 {
                    continue;
                }
                let color_index = ((3.0 * scale).round() as i32).clamp(0, 3);
                let _ = write!(
                    s,
                    r#"<circle class="f{color_index}" cx="{}" cy="{}" r="{}"><title>{} {}, {}: {}</title></circle>"#,
                    fmt_num(cx),
                    fmt_num(row as f64 * FQ_ROW + FQ_ROW / 2.0),
                    fmt_num(radius),
                    short_month(month),
                    month.year(),
                    short_weekday(*wd),
                    if card.is_numerical {
                        habits_domain::cards::to_short_string(f64::from(value) / 1000.0)
                    } else {
                        value.to_string()
                    }
                );
            }
            s.push('\n');
        }
        let label_y = 7.0 * FQ_ROW + 14.0;
        let _ = write!(
            footer,
            r#"<text x="{}" y="{}">{}</text>"#,
            fmt_num(cx),
            fmt_num(label_y),
            short_month(month)
        );
        if month.month() == 1 || i == 0 {
            let _ = write!(
                footer,
                r#"<text x="{}" y="{}">{}</text>"#,
                fmt_num(cx),
                fmt_num(label_y + 14.0),
                month.year()
            );
        }
    }
    let _ = write!(s, "</g>\n<g class=\"freq-months\">{footer}</g>\n</svg>");
    s
}

/// Upstream `StreakChart`: the best streaks, newest first, as centred bars
/// whose width is proportional to the longest one, with their start and end
/// dates on either side. Horizontal geometry is in percent of the card width
/// so the labels keep their size on every screen.
pub fn streaks(card: &StreakCard) -> String {
    const ROW: f64 = 26.0;
    const MAX_BAR_PCT: f64 = 46.0;
    const MIN_BAR_PCT: f64 = 9.0;
    let max_len = card
        .best_streaks
        .iter()
        .map(|s| s.length())
        .max()
        .unwrap_or(0);
    if max_len == 0 {
        return String::new();
    }
    let height = card.best_streaks.len() as f64 * ROW;
    let mut s = String::new();
    let _ = write!(
        s,
        r#"<svg class="streaks" width="100%" height="{height}" role="img" aria-label="Best streaks">"#
    );
    for (i, streak) in card.best_streaks.iter().enumerate() {
        let len = streak.length();
        let pct = len as f32 / max_len as f32;
        // Upstream `percentageToColor` / `percentageToTextColor`.
        let level = if pct >= 1.0 {
            "s3"
        } else if pct >= 0.8 {
            "s2"
        } else if pct >= 0.5 {
            "s1"
        } else {
            "s0"
        };
        let bar = (f64::from(pct) * MAX_BAR_PCT).max(MIN_BAR_PCT);
        let left = 50.0 - bar / 2.0;
        let right = 50.0 + bar / 2.0;
        let y = i as f64 * ROW;
        let cy = y + ROW / 2.0;
        let _ = write!(
            s,
            concat!(
                "\n",
                r#"<g class="streak {level}"><title>{len} {days}: {start} – {end}</title>"#,
                r#"<rect x="{left}%" y="{ry}" width="{bar}%" height="{rh}" rx="2"/>"#,
                r#"<text class="len" x="50%" y="{cy}">{len}</text>"#,
                r#"<text class="from" x="{left}%" dx="-8" y="{cy}">{start}</text>"#,
                r#"<text class="to" x="{right}%" dx="8" y="{cy}">{end}</text></g>"#
            ),
            level = level,
            len = len,
            days = if len == 1 { "day" } else { "days" },
            start = long_date(streak.start),
            end = long_date(streak.end),
            left = fmt_num(left),
            right = fmt_num(right),
            bar = fmt_num(bar),
            ry = fmt_num(y + ROW * 0.05),
            rh = fmt_num(ROW * 0.9),
            cy = fmt_num(cy),
        );
    }
    s.push_str("\n</svg>");
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use habits_domain::{DayOfWeek, PaletteColor};

    #[test]
    fn ring_rounds_to_precision() {
        let r = ring(0.7, 16.0, 3.0, 1.0 / 16.0);
        // 0.7 * 16 = 11.2 -> 11 sixteenths = 68.75%.
        assert!(r.contains(r#"stroke-dasharray="68.75 100""#), "{r}");
        assert!(ring(0.0, 16.0, 3.0, 0.01).contains(r#"stroke-dasharray="0 100""#));
    }

    #[test]
    fn history_layout() {
        // Today is a Monday; first weekday Sunday: today is row 1.
        let today = LocalDate::from_ymd(2026, 11, 30);
        let card = HistoryCard {
            color: PaletteColor(15),
            first_weekday: DayOfWeek::Sunday,
            series: vec![
                HistorySquare::On,
                HistorySquare::Hatched,
                HistorySquare::Dimmed,
            ],
            default_square: HistorySquare::Off,
            notes_indicators: vec![true, false, false],
            today,
        };
        let svg = history(&card, 2, &|d| {
            if d == today {
                "a <b>".into()
            } else {
                String::new()
            }
        });
        // Two columns: last week (7 squares) + Sunday and Monday of this week.
        assert_eq!(svg.matches("<rect").count(), 9);
        assert_eq!(svg.matches(r#"class="sq on""#).count(), 1);
        assert_eq!(svg.matches(r#"class="sq hatch""#).count(), 1);
        assert_eq!(svg.matches(r#"class="sq dim""#).count(), 1);
        assert_eq!(svg.matches(r#"class="sq off""#).count(), 6);
        assert_eq!(svg.matches(r#"class="note""#).count(), 1);
        assert!(svg.contains("Mon, Nov 30, 2026: Done\na &lt;b&gt;"));
    }

    #[test]
    fn months_step() {
        let d = LocalDate::from_ymd(2026, 1, 1);
        assert_eq!(add_months(d, -1), LocalDate::from_ymd(2025, 12, 1));
        assert_eq!(add_months(d, 13), LocalDate::from_ymd(2027, 2, 1));
    }
}
