# Status ledger

The orchestrator keeps this file up to date. It's the resume point after compaction or a crash.

## Current milestone: M0 Foundations & spikes

| Track | Owner | Branch/worktree | State | Notes |
|---|---|---|---|---|
| S1 flake + workspace | orchestrator | main | done | T1 green: rust-clippy, rust-fmt, rust-tests, nix-fmt, nix-statix, nix-deadnix |
| S2 Crux+BoltFFI → Android | agent | worktree | in progress | |
| S3 iOS on Linux | agent | merged | done (partial: SDK-gated) | Swift↔Rust on Linux 7/7; ios-build wired, SKIPs until SDK; boltffi pack apple needs macOS → generate swift + hand-built xcframework |
| S4 oracle harness | agent | worktree | in progress | |
| M1 domain contract | orchestrator | main | done | f383fb8: time, models, EntryList container, recompute signature |
| M1 A-algo (crates/domain) | agent | worktree | in progress | started early: does not depend on spikes |
| M1 A-io (crates/io) | agent | merged d43b28f | done | 92 tests; 15/15 csv_export files byte-identical from fixture data. Held: crates/io/tests/pending/csv_golden.rs (not compiled; move to tests/ after A-algo) |

## Blocked on user
- iOS SDK: download Xcode_27.1.xip (free Apple ID), then `nix run .#ios-sdk-setup -- ~/Downloads/Xcode_27.1.xip`. Until then, iOS is compiled only through Swift-on-Linux tests.
- Arm the deadman watchdog (the auto-mode classifier blocked the assistant from doing it).

## Log
- 2026-11-30: S3 merged; T2 (`nix run .#verify`) green on main. PLAN §7/§11 updated (Xcode 27.1 + ios-sdk-setup; iloader; VPN conflict confirmed).
- 2026-11-30: A-io merged (T1: 100/100 tests). Contract gaps relayed to A-algo: score lookup defaulting to 0.0, list-order helper.
- 2026-11-30: M1 started in parallel with M0 spikes (domain has no dependency on Crux/iOS). Store schema moved to M2-B2.
- 2026-11-30: plan approved; repo initialised; flake skeleton; T1 green.
