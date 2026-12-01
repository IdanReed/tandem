//! The M4 performance scenarios (`docs/perf.md`), shared by the core bench
//! (`benches/core.rs`) and the T1 regression guard (`tests/perf_guard.rs`).
//!
//! Each scenario runs the core end to end through the fake shell: events in,
//! effects resolved, then `view()`. Times are wall-clock per run.

use std::time::{Duration, Instant};

use habits_core::event::{AppEvent, DialogEvent, Event, ListEvent, WidgetEvent};
use habits_core::prefs::{WidgetConfig, keys};
use habits_core::views::widgets::WidgetKind;
use habits_domain::{Entry, Habit, HabitType, LocalDate};

use super::dataset;
use super::tz::{HOUR, Zone};
use super::{FakeStore, Shell};

/// The dataset's "today": 2026-12-01, at 10:00 in Chicago.
pub fn today() -> LocalDate {
    LocalDate::from_ymd(2026, 12, 1)
}

pub fn zone() -> Zone {
    Zone::Chicago
}

pub fn now_ms() -> i64 {
    zone().instant(today(), 10, 0)
}

/// The placed widgets: every kind for a yes/no and a numerical habit, plus
/// a stack of ten habits.
pub fn widgets(habits: &[(Habit, Vec<Entry>)]) -> Vec<WidgetConfig> {
    let yes_no = habits
        .iter()
        .find(|(h, _)| h.habit_type == HabitType::YesNo && !h.archived)
        .map(|(h, _)| h.uuid.clone())
        .expect("a yes/no habit");
    let numerical = habits
        .iter()
        .find(|(h, _)| h.habit_type == HabitType::Numerical)
        .map(|(h, _)| h.uuid.clone())
        .expect("a numerical habit");
    let kinds = [
        WidgetKind::Checkmark,
        WidgetKind::Frequency,
        WidgetKind::Score,
        WidgetKind::History,
        WidgetKind::Streaks,
        WidgetKind::Target,
    ];
    let mut out = Vec::new();
    for (i, kind) in kinds.into_iter().enumerate() {
        for (j, uuid) in [&yes_no, &numerical].into_iter().enumerate() {
            out.push(WidgetConfig {
                widget_id: (i * 2 + j) as i32,
                kind,
                habits: vec![uuid.clone()],
            });
        }
    }
    out.push(WidgetConfig {
        widget_id: 100,
        kind: WidgetKind::Checkmark,
        habits: habits
            .iter()
            .take(10)
            .map(|(h, _)| h.uuid.clone())
            .collect(),
    });
    out
}

/// A store holding the dataset, its widgets and a non-first launch.
pub fn store() -> FakeStore {
    let habits = dataset::habits(today());
    let mut shell = Shell::new(zone(), now_ms())
        .with_habits(&habits)
        .not_first_run()
        .with_pref(
            keys::WIDGETS,
            &serde_json::to_string(&widgets(&habits)).expect("widgets serialize"),
        );
    shell
        .store
        .prefs
        .insert(keys::MIDNIGHT_DELAY.to_owned(), "false".to_owned());
    shell.store
}

fn shell(store: &FakeStore) -> Shell {
    let mut shell = Shell::new(zone(), now_ms());
    shell.store = store.clone();
    shell.keep_schedules = false;
    shell.keep_store_log = false;
    shell
}

/// A started core on the dataset, with every follow-up settled.
pub fn started(store: &FakeStore) -> Shell {
    shell(store).start()
}

fn elapsed(f: impl FnOnce()) -> Duration {
    let t = Instant::now();
    f();
    t.elapsed()
}

/// From `App::Start` (the store answering with the loaded snapshot) to the
/// first ready ViewModel.
pub fn startup(store: &FakeStore) -> Duration {
    let mut shell = shell(store);
    let pref_keys: Vec<String> = keys::ALL.iter().map(|k| (*k).to_owned()).collect();
    shell.store.preloaded = Some(shell.store.snapshot(&pref_keys));
    let platform = shell.platform.clone();
    elapsed(|| {
        shell.send_until_ready(Event::App(AppEvent::Start { platform }));
        assert!(!std::hint::black_box(shell.view()).loading);
    })
}

/// The yes/no and numerical habits of the dataset that are on the list.
pub fn toggle_targets(shell: &Shell) -> (Vec<String>, Vec<String>) {
    let rows = shell.habit_rows();
    let yes_no = rows
        .iter()
        .filter(|r| !r.is_numerical)
        .map(|r| r.uuid.clone())
        .collect();
    let numerical = rows
        .iter()
        .filter(|r| r.is_numerical)
        .map(|r| r.uuid.clone())
        .collect();
    (yes_no, numerical)
}

/// Toggling today's checkmark of a yes/no habit (a long press, upstream's
/// default), to the new ViewModel.
pub fn toggle(shell: &mut Shell, uuid: &str) -> Duration {
    let date = shell.today().0;
    let before = shell.store.outbox.len();
    let d = elapsed(|| {
        shell.send(Event::List(ListEvent::CellLongPressed {
            uuid: uuid.to_owned(),
            date,
            x: 0.0,
            y: 0.0,
        }));
        std::hint::black_box(shell.view());
    });
    assert!(shell.store.outbox.len() > before, "the toggle was saved");
    d
}

/// Saving a number for today in a numerical habit's popup, to the new
/// ViewModel (the tap that opens the popup is not timed).
pub fn enter_number(shell: &mut Shell, uuid: &str, value: f64) -> Duration {
    let date = shell.today().0;
    shell.send(Event::List(ListEvent::CellTapped {
        uuid: uuid.to_owned(),
        date,
        x: 0.0,
        y: 0.0,
    }));
    assert!(shell.model.dialog.is_some(), "the number popup opened");
    elapsed(|| {
        shell.send(Event::Dialog(DialogEvent::NumberSaved {
            text: value.to_string(),
            notes: String::new(),
        }));
        std::hint::black_box(shell.view());
    })
}

/// The whole ViewModel with `uuid`'s detail screen open.
pub fn detail_view(shell: &mut Shell, uuid: &str) -> Duration {
    if shell.view().detail.as_ref().map(|d| d.uuid.as_str()) != Some(uuid) {
        shell.send(Event::App(AppEvent::Back));
        shell.send(Event::List(ListEvent::HabitClicked {
            uuid: uuid.to_owned(),
        }));
    }
    elapsed(|| {
        let view = std::hint::black_box(shell.view());
        assert!(view.detail.is_some());
    })
}

/// The whole ViewModel on the list screen.
pub fn list_view(shell: &Shell) -> Duration {
    elapsed(|| {
        std::hint::black_box(shell.view());
    })
}

/// `WidgetEvent::Refresh`: every placed widget's payload.
pub fn widget_refresh(shell: &mut Shell) -> Duration {
    let before = shell.widget_updates;
    let d = elapsed(|| shell.send(Event::Widget(WidgetEvent::Refresh)));
    assert_eq!(shell.widget_updates, before + 1);
    d
}

/// The app coming back to the front an hour later (refresh, reminders,
/// widgets, backup check).
pub fn foreground(shell: &mut Shell) -> Duration {
    shell.now_ms += HOUR / 60;
    elapsed(|| shell.send(Event::App(AppEvent::Foreground)))
}

/// Summary of repeated runs.
#[derive(Clone, Copy, Debug)]
pub struct Stats {
    pub min: Duration,
    pub median: Duration,
    pub max: Duration,
    pub runs: usize,
}

pub fn stats(mut runs: Vec<Duration>) -> Stats {
    runs.sort();
    Stats {
        min: runs[0],
        median: runs[runs.len() / 2],
        max: runs[runs.len() - 1],
        runs: runs.len(),
    }
}

impl std::fmt::Display for Stats {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let ms = |d: Duration| d.as_secs_f64() * 1e3;
        write!(
            f,
            "median {:>8.3} ms  min {:>8.3} ms  max {:>8.3} ms  ({} runs)",
            ms(self.median),
            ms(self.min),
            ms(self.max),
            self.runs
        )
    }
}
