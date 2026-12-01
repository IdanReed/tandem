//! [`Implementation`] for `habits-domain` (+ `habits-io`): maps a [`Scenario`]
//! onto the domain types, runs the port, and maps the results back onto the
//! harness schema. Everything here is plumbing; behaviour lives in the crates
//! under test.
//!
//! Each method mirrors how the harness drives upstream (docs/oracle.md):
//! - compute: `recompute` + the `cards` presenters, habits in scenario order;
//! - csvExport: every habit, in upstream's `HabitList` order (category, then
//!   position, then name), all selected;
//! - dbExport: habits added in position order (`SQLiteHabitList.add`
//!   renumbers positions to 0..n);
//! - dbImport: the scenario's habits form the app database (added like
//!   dbExport, so their row ids are 1..n), then `LoopDBImporter`'s merge; the
//!   result lists every habit in `HabitList` order with its row id.

use std::path::Path;

use anyhow::{Context, Result, anyhow};
use habits_domain::cards;
use habits_domain::list::{Order, display_order};
use habits_domain::{
    Clock, ComputedHabit, DayOfWeek as DomainDayOfWeek, Entry as DomainEntry, EntryList,
    Frequency as DomainFrequency, Habit as DomainHabit, HabitType as DomainHabitType, LocalDate,
    PaletteColor, Reminder as DomainReminder, TargetType, WeekdayList, recompute,
};

use crate::implementation::Implementation;
use crate::schema::{
    BarCardBucket, ComputeResult, ComputedEntry, CsvExportResult, CsvFile, DayOfWeek,
    DbImportResult, Entry, Frequency, FrequencyMonth, Habit, HabitResult, HabitType, HistoryCard,
    NumericalHabitType, Overview, Reminder, Scenario, ScoreCardBucket, Scores, Square, Streak,
    TargetCard,
};

/// `habits-domain` and `habits-io`, as M1 built them.
#[derive(Debug, Default, Clone, Copy)]
pub struct Domain;

fn clock(s: &Scenario) -> Result<Clock> {
    let first_weekday = DomainDayOfWeek::from_calendar_int(i32::from(s.first_weekday))
        .ok_or_else(|| anyhow!("firstWeekday {} is not 1..=7", s.first_weekday))?;
    Ok(Clock::new(LocalDate::new(s.today), first_weekday))
}

fn to_domain(h: &Habit) -> DomainHabit {
    let mut d = DomainHabit::new(h.uuid.clone());
    d.name = h.name.clone();
    d.question = h.question.clone();
    d.description = h.description.clone();
    d.category = h.category.clone();
    d.color = PaletteColor(h.color);
    d.frequency = DomainFrequency::new(h.freq_num, h.freq_den);
    d.habit_type = match h.habit_type {
        HabitType::YesNo => DomainHabitType::YesNo,
        HabitType::Numerical => DomainHabitType::Numerical,
    };
    d.target_type = match h.target_type {
        NumericalHabitType::AtLeast => TargetType::AtLeast,
        NumericalHabitType::AtMost => TargetType::AtMost,
    };
    d.target_value = h.target_value;
    d.unit = h.unit.clone();
    d.archived = h.archived;
    d.position = h.position;
    d.reminder = h.reminder.map(|r| DomainReminder {
        hour: r.hour,
        minute: r.minute,
        days: WeekdayList::from_packed(r.days),
    });
    d
}

/// Original entries, applied in order (a later entry replaces an earlier one
/// on the same day, like `EntryList.add`).
fn original_entries(h: &Habit) -> EntryList {
    let mut list = EntryList::new();
    for e in &h.original_entries {
        list.add(DomainEntry::with_notes(
            LocalDate::new(e.day),
            e.value,
            e.notes.clone(),
        ));
    }
    list
}

fn from_domain(h: &DomainHabit, id: i64, entries: &EntryList) -> Habit {
    Habit {
        id: Some(id),
        uuid: h.uuid.clone(),
        name: h.name.clone(),
        question: h.question.clone(),
        description: h.description.clone(),
        category: h.category.clone(),
        color: h.color.0,
        habit_type: match h.habit_type {
            DomainHabitType::YesNo => HabitType::YesNo,
            DomainHabitType::Numerical => HabitType::Numerical,
        },
        freq_num: h.frequency.numerator,
        freq_den: h.frequency.denominator,
        target_type: match h.target_type {
            TargetType::AtLeast => NumericalHabitType::AtLeast,
            TargetType::AtMost => NumericalHabitType::AtMost,
        },
        target_value: h.target_value,
        unit: h.unit.clone(),
        archived: h.archived,
        position: h.position,
        reminder: h.reminder.map(|r| Reminder {
            hour: r.hour,
            minute: r.minute,
            days: r.days.to_packed(),
        }),
        original_entries: entries
            .get_known()
            .into_iter()
            .map(|e| Entry {
                day: e.date.days_since_2000(),
                value: e.value,
                notes: e.notes,
            })
            .collect(),
    }
}

fn day_of_week(d: DomainDayOfWeek) -> DayOfWeek {
    match d {
        DomainDayOfWeek::Sunday => DayOfWeek::Sunday,
        DomainDayOfWeek::Monday => DayOfWeek::Monday,
        DomainDayOfWeek::Tuesday => DayOfWeek::Tuesday,
        DomainDayOfWeek::Wednesday => DayOfWeek::Wednesday,
        DomainDayOfWeek::Thursday => DayOfWeek::Thursday,
        DomainDayOfWeek::Friday => DayOfWeek::Friday,
        DomainDayOfWeek::Saturday => DayOfWeek::Saturday,
    }
}

fn square(s: cards::HistorySquare) -> Square {
    match s {
        cards::HistorySquare::On => Square::On,
        cards::HistorySquare::Off => Square::Off,
        cards::HistorySquare::Grey => Square::Grey,
        cards::HistorySquare::Dimmed => Square::Dimmed,
        cards::HistorySquare::Hatched => Square::Hatched,
    }
}

fn streak(s: habits_domain::Streak) -> Streak {
    Streak {
        start: s.start.days_since_2000(),
        end: s.end.days_since_2000(),
        length: s.length(),
    }
}

fn habit_result(spec: &Habit, clock: Clock) -> Result<HabitResult> {
    let habit = to_domain(spec);
    let entries = original_entries(spec);
    let computed = recompute(&habit, &entries, clock);
    let today = clock.today;

    let (first, last) = (computed.scores.first(), computed.scores.last());
    let (to, from) = first
        .zip(last)
        .map(|(newest, oldest)| (newest.date, oldest.date))
        .context("recompute produced no scores")?;

    let overview = cards::overview(&habit, &entries, &computed, today);
    let score_card = (0..cards::SCORE_BUCKET_SIZES.len())
        .map(|pos| {
            let card = cards::score(&habit, &computed, clock, pos);
            ScoreCardBucket {
                bucket_size: card.bucket_size,
                days: card
                    .scores
                    .iter()
                    .map(|s| s.date.days_since_2000())
                    .collect(),
                values: card.scores.iter().map(|s| s.value).collect(),
            }
        })
        .collect();
    let bar_positions = if habit.is_numerical() {
        cards::BAR_NUMERICAL_BUCKET_SIZES.len()
    } else {
        cards::BAR_BOOL_BUCKET_SIZES.len()
    };
    let bar_card = (0..bar_positions)
        .map(|pos| {
            let card = cards::bar(&habit, &computed, clock, pos, pos);
            BarCardBucket {
                bucket_size: card.bucket_size,
                days: card
                    .entries
                    .iter()
                    .map(|e| e.date.days_since_2000())
                    .collect(),
                values: card.entries.iter().map(|e| i64::from(e.value)).collect(),
            }
        })
        .collect();
    let frequency_card = cards::frequency(&habit, &entries, clock.first_weekday)
        .frequency
        .into_iter()
        .map(|(month, counts)| FrequencyMonth {
            day: month.days_since_2000(),
            counts: counts.map(i64::from),
        })
        .collect();
    let target = cards::target(&habit, &computed, clock);
    let history = cards::history(&habit, &computed, clock);

    Ok(HabitResult {
        uuid: habit.uuid.clone(),
        frequency: Frequency {
            numerator: habit.frequency.numerator,
            denominator: habit.frequency.denominator,
        },
        is_completed_today: computed.is_completed_today(clock),
        is_entered_today: computed.is_entered_today(clock),
        computed_entries: computed
            .computed_entries
            .get_known()
            .into_iter()
            .map(|e| ComputedEntry {
                day: e.date.days_since_2000(),
                value: e.value,
                notes: e.notes,
                completed: e.completed,
            })
            .collect(),
        scores: Scores {
            from: from.days_since_2000(),
            to: to.days_since_2000(),
            values: computed.scores.iter().map(|s| s.value).collect(),
        },
        streaks: computed.streaks.iter().copied().map(streak).collect(),
        best_streaks: cards::streaks(&habit, &computed)
            .best_streaks
            .into_iter()
            .map(streak)
            .collect(),
        overview: Overview {
            score_today: overview.score_today,
            score_month_diff: overview.score_month_diff,
            score_year_diff: overview.score_year_diff,
            total_count: overview.total_count,
        },
        score_card,
        bar_card,
        frequency_card,
        target_card: TargetCard {
            values: target.values,
            targets: target.targets,
            intervals: target.intervals,
        },
        history_card: HistoryCard {
            today: history.today.days_since_2000(),
            first_weekday: day_of_week(history.first_weekday),
            default_square: square(history.default_square),
            series: history.series.into_iter().map(square).collect(),
            notes_indicators: history.notes_indicators,
        },
    })
}

/// The scenario's habits as the app database holds them after
/// `SQLiteHabitList.add` in position order: positions renumbered 0..n, row id
/// = index + 1.
fn app_database(s: &Scenario) -> Vec<(DomainHabit, EntryList)> {
    let mut specs: Vec<&Habit> = s.habits.iter().collect();
    specs.sort_by_key(|h| h.position);
    specs
        .into_iter()
        .enumerate()
        .map(|(i, spec)| {
            let mut habit = to_domain(spec);
            habit.position = i as i32;
            (habit, original_entries(spec))
        })
        .collect()
}

/// `PRAGMA user_version`: big-endian u32 at offset 60 of the SQLite header.
fn user_version(path: &Path) -> Result<i64> {
    let bytes = std::fs::read(path).with_context(|| format!("reading {}", path.display()))?;
    let field = bytes
        .get(60..64)
        .context("file too short for an SQLite header")?;
    Ok(i64::from(u32::from_be_bytes([
        field[0], field[1], field[2], field[3],
    ])))
}

impl Implementation for Domain {
    fn name(&self) -> &str {
        "habits-domain"
    }

    fn compute(&self, scenario: &Scenario) -> Result<ComputeResult> {
        let clock = clock(scenario)?;
        let habits = scenario
            .habits
            .iter()
            .map(|h| habit_result(h, clock))
            .collect::<Result<_>>()?;
        Ok(ComputeResult { habits })
    }

    fn csv_export(&self, scenario: &Scenario) -> Result<CsvExportResult> {
        let clock = clock(scenario)?;
        let items: Vec<(DomainHabit, ComputedHabit)> = scenario
            .habits
            .iter()
            .map(|spec| {
                let habit = to_domain(spec);
                let computed = recompute(&habit, &original_entries(spec), clock);
                (habit, computed)
            })
            .collect();
        let order = display_order(&items, Order::ByPosition, Order::ByNameAsc, clock.today);
        let list: Vec<(DomainHabit, ComputedHabit)> =
            order.into_iter().map(|i| items[i].clone()).collect();
        let selected: Vec<usize> = (0..list.len()).collect();
        let files = habits_io::csv_export_files(&list, &selected, clock.today)?;
        Ok(CsvExportResult {
            files: files
                .into_iter()
                .map(|f| CsvFile {
                    name: f.name,
                    content: f.content,
                })
                .collect(),
        })
    }

    fn db_export(&self, scenario: &Scenario, path: &Path) -> Result<()> {
        habits_io::export_loop_db(path, &app_database(scenario))?;
        Ok(())
    }

    fn db_import(&self, existing: &Scenario, path: &Path) -> Result<DbImportResult> {
        let clock = clock(existing)?;
        let source_version = user_version(path)?;
        let can_handle = habits_io::can_handle_loop_db(path);
        let mut habits = app_database(existing);
        if can_handle {
            habits_io::import_loop_db(path, &habits)?.apply(&mut habits);
        }
        let items: Vec<(DomainHabit, ComputedHabit)> = habits
            .iter()
            .map(|(h, _)| (h.clone(), ComputedHabit::default()))
            .collect();
        let order = display_order(&items, Order::ByPosition, Order::ByNameAsc, clock.today);
        Ok(DbImportResult {
            source_version,
            can_handle,
            habits: order
                .into_iter()
                .map(|i| from_domain(&habits[i].0, i as i64 + 1, &habits[i].1))
                .collect(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn computes_every_generated_habit() {
        for i in 0..20 {
            let s = crate::strategy::generate(11, i);
            let r = Domain.compute(&s).unwrap();
            assert_eq!(r.habits.len(), s.habits.len());
            for h in &r.habits {
                assert_eq!(h.scores.to, s.today + 30);
                assert_eq!(
                    h.scores.values.len() as i32,
                    h.scores.to - h.scores.from + 1
                );
            }
        }
    }

    #[test]
    fn db_round_trip_through_habits_io() {
        let s = crate::strategy::generate(11, 3);
        let path = std::env::temp_dir().join(format!("oracle-domain-{}.db", std::process::id()));
        Domain.db_export(&s, &path).unwrap();
        let empty = Scenario {
            habits: Vec::new(),
            ..s.clone()
        };
        let imported = Domain.db_import(&empty, &path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(imported.source_version, 26);
        assert!(imported.can_handle);
        assert_eq!(imported.habits.len(), s.habits.len());
        for h in &imported.habits {
            let spec = s.habits.iter().find(|x| x.uuid == h.uuid).unwrap();
            assert_eq!(h.name, spec.name);
            assert_eq!(h.position, spec.position);
        }
    }
}
