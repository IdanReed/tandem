//! Timings of the core on the M4 dataset (30 habits × 10 years of daily
//! entries), end to end through a fake shell. Method and results:
//! `docs/perf.md`.
//!
//! ```sh
//! nix develop -c cargo bench -p habits-core --bench core
//! ```
//!
//! A plain timing harness (no criterion): each scenario runs a fixed number
//! of times and prints the median, min and max.

#[path = "../tests/common/mod.rs"]
mod common;

use std::time::{Duration, Instant};

use common::perf::{self, Stats, stats};
use common::{FakeStore, dataset};
use habits_core::views::ViewPrefs;
use habits_core::views::reminders::{ReminderHabit, next_fire_times};
use habits_core::views::show::build_show_habit;
use habits_core::views::widgets::{WidgetHabit, WidgetKind, build_widget};
use habits_domain::{Clock, DayOfWeek};
use habits_store::DeviceStore;
use habits_sync::{Hlc, ReplicaState};

fn report(label: &str, s: Stats) {
    println!("{label:<44} {s}");
}

fn repeat(n: usize, mut f: impl FnMut() -> Duration) -> Stats {
    stats((0..n).map(|_| f()).collect())
}

fn time(f: impl FnOnce()) -> Duration {
    let t = Instant::now();
    f();
    t.elapsed()
}

fn main() {
    let filter = std::env::args().skip(1).find(|a| !a.starts_with('-'));
    let on = |name: &str| filter.as_deref().is_none_or(|f| name.contains(f));

    let today = perf::today();
    let habits = dataset::habits(today);
    println!(
        "dataset: {} habits, {} entries, today {}",
        habits.len(),
        dataset::entry_count(&habits),
        today.to_csv_string()
    );
    let store: FakeStore = perf::store();

    if on("startup") {
        report(
            "startup: Start → first ViewModel",
            repeat(10, || perf::startup(&store)),
        );
    }

    let mut shell = perf::started(&store);
    let (yes_no, numerical) = perf::toggle_targets(&shell);

    if on("toggle") {
        let mut i = 0;
        report(
            "toggle: tap → new ViewModel (yes/no)",
            repeat(40, || {
                i += 1;
                perf::toggle(&mut shell, &yes_no[i % yes_no.len()])
            }),
        );
        let mut i = 0;
        report(
            "number: save → new ViewModel (numerical)",
            repeat(20, || {
                i += 1;
                perf::enter_number(&mut shell, &numerical[i % numerical.len()], i as f64)
            }),
        );
    }
    if on("view") {
        report("view: list screen", repeat(40, || perf::list_view(&shell)));
    }
    if on("detail") {
        for (label, uuid) in [("yes/no", &yes_no[0]), ("numerical", &numerical[0])] {
            report(
                &format!("view: detail screen open ({label})"),
                repeat(20, || perf::detail_view(&mut shell, uuid)),
            );
        }
        let model = &shell.model;
        let clock = model.cache.clock.expect("ready");
        let prefs = ViewPrefs::default();
        for (label, uuid) in [("yes/no", &yes_no[0]), ("numerical", &numerical[0])] {
            let habit = model.cache.habit(uuid).expect("habit");
            let data = model.cache.data(uuid).expect("data");
            report(
                &format!("build_show_habit ({label})"),
                repeat(20, || {
                    time(|| {
                        std::hint::black_box(build_show_habit(
                            habit,
                            &data.computed,
                            &data.entries,
                            &prefs,
                            clock,
                        ));
                    })
                }),
            );
        }
    }
    if on("reminders") {
        let model = &shell.model;
        let clock = model.cache.clock.expect("ready");
        let now = model.now_local().expect("now");
        let prefs = model.view_prefs();
        let habits: Vec<ReminderHabit<'_>> = model
            .cache
            .habits
            .iter()
            .filter_map(|h| {
                let data = model.cache.data(&h.uuid)?;
                Some(ReminderHabit {
                    habit: h,
                    original_entries: &data.entries,
                    computed: &data.computed,
                    snoozed_until: None,
                })
            })
            .collect();
        report(
            "reminders: next_fire_times (7 days + iOS plan)",
            repeat(10, || {
                time(|| {
                    drop(std::hint::black_box(next_fire_times(
                        &habits, now, 7, clock, &prefs,
                    )))
                })
            }),
        );
    }
    if on("widgets") {
        report(
            "widgets: refresh all 13",
            repeat(20, || perf::widget_refresh(&mut shell)),
        );
        let model = &shell.model;
        let clock = model.cache.clock.expect("ready");
        let prefs = model.view_prefs();
        let widget = |uuid: &String| {
            let data = model.cache.data(uuid).expect("data");
            WidgetHabit {
                habit: model.cache.habit(uuid).expect("habit"),
                original_entries: &data.entries,
                computed: &data.computed,
            }
        };
        for kind in [
            WidgetKind::Checkmark,
            WidgetKind::Frequency,
            WidgetKind::Score,
            WidgetKind::History,
            WidgetKind::Streaks,
            WidgetKind::Target,
        ] {
            for (label, uuid) in [("yes/no", &yes_no[0]), ("numerical", &numerical[0])] {
                let habits = [widget(uuid)];
                report(
                    &format!("build_widget {kind:?} ({label})"),
                    repeat(20, || {
                        time(|| {
                            drop(std::hint::black_box(build_widget(
                                kind, &habits, &prefs, clock,
                            )))
                        })
                    }),
                );
            }
        }
    }
    if on("foreground") {
        report(
            "foreground: refresh, reminders, widgets",
            repeat(10, || perf::foreground(&mut shell)),
        );
    }

    // Sync and storage, below the core.
    let state = store.state.clone();
    let changes = state.to_changes();
    if on("pull") {
        let pull: Vec<_> = changes.iter().take(100_000).cloned().collect();
        report(
            &format!("ReplicaState::apply_all ({} changes, empty)", pull.len()),
            repeat(10, || {
                time(|| {
                    let mut s = ReplicaState::new();
                    std::hint::black_box(s.apply_all(&pull));
                })
            }),
        );
        let mut full = state.clone();
        report(
            &format!("ReplicaState::apply_all ({} changes, no-op)", pull.len()),
            repeat(10, || {
                time(|| drop(std::hint::black_box(full.apply_all(&pull))))
            }),
        );
    }
    if on("store") {
        let dir = std::env::temp_dir().join(format!("habits-bench-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("temp dir");
        let last = Hlc {
            node: 1,
            ..state.max_hlc()
        };
        let mut run = 0;
        report(
            &format!(
                "DeviceStore::apply_remote ({} changes, new file)",
                changes.len()
            ),
            repeat(3, || {
                run += 1;
                let path = dir.join(format!("pull-{run}.db"));
                let mut db = DeviceStore::open(&path).expect("open");
                time(|| db.apply_remote(&changes, 1, last).expect("write"))
            }),
        );
        let path = dir.join("pull-1.db");
        let db = DeviceStore::open(&path).expect("reopen");
        report(
            &format!("DeviceStore::load ({} changes on disk)", changes.len()),
            repeat(10, || {
                time(|| drop(std::hint::black_box(db.load().expect("load"))))
            }),
        );
        drop(db);
        let _ = std::fs::remove_dir_all(&dir);
    }
    if on("recompute") {
        let clock = Clock::new(today, DayOfWeek::Sunday);
        let all: Vec<_> = habits
            .iter()
            .map(|(h, e)| {
                (
                    h.clone(),
                    e.iter().cloned().collect::<habits_domain::EntryList>(),
                )
            })
            .collect();
        report(
            "recompute: all 30 habits",
            repeat(10, || {
                time(|| {
                    for (h, e) in &all {
                        std::hint::black_box(habits_domain::recompute(h, e, clock));
                    }
                })
            }),
        );
    }
}
