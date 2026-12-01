# Status ledger

The orchestrator keeps this file up to date. It's the resume point after compaction or a crash.

## Current milestone: M0 Foundations & spikes

| Track | Owner | Branch/worktree | State | Notes |
|---|---|---|---|---|
| S1 flake + workspace | orchestrator | main | done | T1 green: rust-clippy, rust-fmt, rust-tests, nix-fmt, nix-statix, nix-deadnix |
| S2 Crux+BoltFFI → Android | agent | worktree | in progress | |
| S3 iOS on Linux | agent | worktree | in progress | needs user `xtool setup` (Apple ID) for SDK steps |
| S4 oracle harness | agent | worktree | in progress | |
| M1 domain contract | orchestrator | main | done | f383fb8: time, models, EntryList container, recompute signature |
| M1 A-algo (crates/domain) | agent | worktree | in progress | started early: does not depend on spikes |
| M1 A-io (crates/io) | agent | merged d43b28f | done | 92 tests; 15/15 csv_export files byte-identical from fixture data. Held: crates/io/tests/pending/csv_golden.rs (not compiled; move to tests/ after A-algo) |

## Blocked on user
- Arm the deadman watchdog (the auto-mode classifier blocked the assistant from doing it).

## Log
- 2026-11-30: A-io merged (T1: 100/100 tests). Contract gaps relayed to A-algo: score lookup defaulting to 0.0, list-order helper.
- 2026-11-30: M1 started in parallel with M0 spikes (domain has no dependency on Crux/iOS). Store schema moved to M2-B2.
- 2026-11-30: plan approved; repo initialised; flake skeleton; T1 green.
