//! A cheap regression guard for the M4 performance targets (`docs/perf.md`)
//! on the M4 dataset (30 habits × 10 years of daily entries):
//!
//! | Scenario | Target | Guard |
//! |---|---|---|
//! | toggle → new ViewModel | 16 ms | 80 ms |
//! | startup → first ViewModel | 300 ms | 1 500 ms |
//! | detail screen ViewModel | 50 ms | 250 ms |
//!
//! The guard is five times the target, on the median of a few runs, so a
//! loaded machine doesn't make it flaky; T1 runs it in release, where the
//! medians are 5–20× under the targets. Debug builds run about 9× slower,
//! so there the bound is another 4× looser: it still catches an accidental
//! full recompute per day.

mod common;

use std::time::Duration;

use common::perf::{self, stats};

/// How much slower than release a debug build may be.
const DEBUG_FACTOR: u32 = if cfg!(debug_assertions) { 4 } else { 1 };

fn guard(label: &str, target_ms: u64, runs: Vec<Duration>) {
    let s = stats(runs);
    let bound = Duration::from_millis(5 * target_ms) * DEBUG_FACTOR;
    println!("{label}: {s} (target {target_ms} ms, guard {bound:?})");
    assert!(
        s.median < bound,
        "{label}: median {:?} over the guard {bound:?} (target {target_ms} ms)",
        s.median
    );
}

#[test]
fn m4_dataset_meets_the_targets() {
    let store = perf::store();

    guard(
        "startup",
        300,
        (0..3).map(|_| perf::startup(&store)).collect(),
    );

    let mut shell = perf::started(&store);
    let (yes_no, numerical) = perf::toggle_targets(&shell);
    guard(
        "toggle",
        16,
        (0..7)
            .map(|i| perf::toggle(&mut shell, &yes_no[i % yes_no.len()]))
            .collect(),
    );
    guard(
        "number entry",
        16,
        (0..5)
            .map(|i| perf::enter_number(&mut shell, &numerical[i % numerical.len()], i as f64))
            .collect(),
    );
    for uuid in [&yes_no[0], &numerical[0]] {
        guard(
            "detail view",
            50,
            (0..5)
                .map(|_| perf::detail_view(&mut shell, uuid))
                .collect(),
        );
    }
}
