//! `recompute` on the M4 dataset (30 habits × 10 years of daily entries),
//! per habit and for all of them, plus the detail screen's card data
//! (`cards::show_habit`). Results: `docs/perf.md`.
//!
//! ```sh
//! nix develop -c cargo bench -p habits-domain --bench recompute
//! ```

#[path = "../tests/dataset/mod.rs"]
mod dataset;

use std::time::{Duration, Instant};

use habits_domain::cards::{self, CardPreferences};
use habits_domain::{Clock, DayOfWeek, EntryList, LocalDate, recompute};

fn median(mut runs: Vec<Duration>) -> Duration {
    runs.sort();
    runs[runs.len() / 2]
}

fn time(runs: usize, mut f: impl FnMut()) -> Duration {
    median(
        (0..runs)
            .map(|_| {
                let t = Instant::now();
                f();
                t.elapsed()
            })
            .collect(),
    )
}

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1e3
}

fn main() {
    let today = LocalDate::from_ymd(2026, 12, 1);
    let clock = Clock::new(today, DayOfWeek::Sunday);
    let habits: Vec<_> = dataset::habits(today)
        .into_iter()
        .map(|(h, e)| (h, e.into_iter().collect::<EntryList>()))
        .collect();
    println!(
        "{:<20} {:>9} {:>12} {:>12}",
        "habit", "freq", "recompute", "show_habit"
    );
    for (habit, entries) in &habits {
        let computed = recompute(habit, entries, clock);
        let r = time(20, || {
            std::hint::black_box(recompute(habit, entries, clock));
        });
        let c = time(20, || {
            std::hint::black_box(cards::show_habit(
                habit,
                entries,
                &computed,
                clock,
                CardPreferences::default(),
            ));
        });
        let kind = if habit.is_numerical() { "#" } else { "" };
        println!(
            "{:<20} {:>9} {:>9.3} ms {:>9.3} ms",
            habit.name,
            format!(
                "{kind}{}/{}",
                habit.frequency.numerator, habit.frequency.denominator
            ),
            ms(r),
            ms(c)
        );
    }
    let all = time(10, || {
        for (habit, entries) in &habits {
            std::hint::black_box(recompute(habit, entries, clock));
        }
    });
    println!("all {} habits: recompute {:.3} ms", habits.len(), ms(all));
}
