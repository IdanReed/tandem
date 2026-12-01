# Status ledger

The orchestrator keeps this file up to date. It's the resume point after compaction or a crash.

## Current milestone: M0 Foundations & spikes

| Track | Owner | Branch/worktree | State | Notes |
|---|---|---|---|---|
| S1 flake + workspace | orchestrator | main | done | T1 green: rust-clippy, rust-fmt, rust-tests, nix-fmt, nix-statix, nix-deadnix |
| S2 Crux+BoltFFI → Android | agent | worktree | in progress | |
| S3 iOS on Linux | agent | worktree | in progress | needs user `xtool setup` (Apple ID) for SDK steps |
| S4 oracle harness | agent | worktree | in progress | |
| M1 domain contract | orchestrator | main | next | |

## Blocked on user
- Arm the deadman watchdog (the auto-mode classifier blocked the assistant from doing it).

## Log
- 2026-11-30: plan approved; repo initialised; flake skeleton; T1 green.
