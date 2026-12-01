# Performance (M4)

How fast the core is on a large, realistic dataset, how that is measured, what was fixed, and what is left. Targets come from PLAN §9 (M4) and the M4-T brief.

## Dataset

`crates/domain/tests/dataset/mod.rs` (deterministic, SplitMix64 seed): **30 habits × 10 years of dense daily entries** ending 2026-12-01, 109 590 entries (112 233 replicated changes with notes and habit fields).

- 20 yes/no habits covering every frequency form of the picker: every day; every 2, 3 and 14 days; 1 to 6 times per week; 1, 2, 4 and 12 times per month; 3 times in 5 days and twice in 10. Two are archived.
- 10 numerical habits: daily, weekly and monthly targets, at least and at most, and a 3/7 numerical habit (the picker's kept-numerator quirk).
- Values: yes/no about as often as the frequency asks, plus 3 % skips and 5 % blank days; numerical amounts around the daily share of the target, with skips and blanks. 2 % of days have notes.
- 12 habits have reminders (every day, weekdays, or two days a week); habits are in two categories or none.
- 13 placed widgets: each of the six kinds for a yes/no and a numerical habit, and a stack of ten.

## Method

Everything runs through the public core API with a fake shell (`crates/core/tests/common/`): events go into `update`, every effect is resolved (Store from memory, Time from a simulated clock), then `view()` builds the ViewModel. Wall-clock time per run, median of 10–40 runs, release build (`lto = "thin"`), on the 16-core x86-64 development machine. No criterion: a plain timing harness keeps the dependency tree unchanged.

```sh
nix develop -c cargo bench -p habits-core --bench core      # end to end, sync, store
nix develop -c cargo bench -p habits-core --bench core -- toggle   # one scenario
nix develop -c cargo bench -p habits-domain --bench recompute     # per habit
```

| Scenario | What is timed |
|---|---|
| startup | `App::Start` → the store answers `Load` with the snapshot → `Now` → the first ready `view()` (the backup check that follows is not counted) |
| toggle | a long press on today's checkmark (upstream's default) → `Now` → stamp, apply, recompute, persist, reminders, widgets → `view()` |
| number | "Save" in a numerical habit's popup → the same path → `view()` |
| detail view | `view()` with the habit screen open (the list is built too) |
| widgets | `WidgetEvent::Refresh`: all 13 widget payloads |
| foreground | `AppEvent::Foreground`: refresh, reminder plan, widgets, backup check |
| pull | `ReplicaState::apply_all` of 100 000 changes into an empty replica, and again (all no-ops) |
| store | `DeviceStore::apply_remote` of the whole dataset into a new file, then `DeviceStore::load` of it (public API only) |

## Results

Medians in ms. "Before" is `main` at the start of M4-T (`0bdf338`), "after" is this branch.

| Scenario | Target | Before | After | ARM estimate (3–5×) |
|---|---:|---:|---:|---:|
| toggle → ViewModel | 16 | 48.6 | **2.3** | 7–12 |
| number entry → ViewModel | 16 | 48.9 | **2.5** | 8–13 |
| startup → first ViewModel | 300 | 88.1 | **22.4** | 67–112 |
| detail view, yes/no | 50 | 1.8 | **1.1** | 3–6 |
| detail view, numerical | 50 | 2.8 | **2.1** | 6–11 |
| list view | | 0.14 | 0.14 | |
| reminder plan (`next_fire_times`) | | 47.8 | **0.05** | |
| widget refresh (13) | | 2.8 | **1.3** | |
| foreground | | 50.9 | **5.7–6.9** | |
| `recompute`, all 30 habits | | 13.3 | 14.1–14.7 | |
| `recompute`, one habit | | 0.37–0.72 | same | |
| `ReplicaState::apply_all`, 100k changes | | 22.5 | 23–37 | |
| … the same changes again (no-ops) | | 7.4 | 7–11 | |
| `DeviceStore::apply_remote`, the whole dataset into a new file | | | 186 | |
| `DeviceStore::load` | | 58.2 | 58.6–64 | 175–320 |

Every target is met with room to spare, also at the slow end of the ARM estimate. A cold start is `DeviceStore::load` (on the store worker) plus the core's startup: about 85 ms here, 250–430 ms on a slow phone. The `ReplicaState` and store timings are allocation-bound and swing with machine load (other worktrees were building); the code under them is unchanged.

The T1 guard (`crates/core/tests/perf_guard.rs`) runs startup, toggle, number entry and both detail views on this dataset and fails at five times the target (80 / 1 500 / 250 ms), on the median of a few runs; T1 runs it in release.

## What was slow, and the fixes

1. **The reminder plan recomputed numerical habits per day** (`views::reminders::shows_at`). Whether a numerical reminder shows on a later day depends on that day's period, so the plan ran a full `recompute` (10 years of entries) for each numerical habit with a reminder, for each of the 7 days of the Android plan and again for the 15 days of the iOS plan. Every edit, start, foreground and midnight replans: 48 ms of the 49 ms toggle. `EntryList::numerical_completed_today` now answers `recompute(..).is_completed_on(day)` from that day's period alone; `numerical_completion_test.rs` checks it against the full recompute on 20 000 random cases and the dataset.
2. **Startup recomputed everything twice.** `ready()` rebuilt the cache `set_now` had just built for the same clock. The cache is now emptied with the replica it belongs to and built once.
3. **The target card grouped ten years five times** (`cards::target`, used by the detail screen and the target widget) to read the newest group of each grouping, the period holding today. It now groups only from the start of this year (or this week, if it began last year). `target_card_test.rs` compares it with the previous implementation, verbatim, around every period boundary; the oracle compares it with upstream.

Domain output is unchanged: `nix run .#oracle-diff -- diff --cases 3000 --seed 5 --score-tol 0` reports 0 mismatches after each change.

## Remaining hot spots

- **`recompute`** (0.4–0.7 ms per habit, 14 ms for all) runs on start, at each new day and for every habit a sync touches. Most of it is `BTreeMap` work in `EntryList` (one insert per day, and `get_by_interval` cloning every day's entry with its notes for streaks) and `LocalDate::ymd`, which walks the years from 2000. A dense, day-indexed entry list would cut it several times, but it is the oracle-checked core of the port; not needed for the targets.
- **`DeviceStore::load`** (59 ms, the largest single cost of a cold start) and **a 100k-change pull** (23 ms in `ReplicaState`, plus the store's write and a recompute of every touched habit) are below the core and only happen at start or on a first sync. `ReplicaState` keys entries by `(String, LocalDate)`, cloning the habit uuid per entry.
- **Widget payloads** are rebuilt for every placed widget after every edit, as upstream's `WidgetUpdater` does (1.3 ms for 13 widgets). The history and score charts cover the whole history although a widget shows a few weeks.
- **ViewModel serialisation** across the FFI (bincode) is not measured here: the detail screen of a 10-year habit carries a 520-week history chart. Worth timing on a phone with the real `CoreFfi::view`.
