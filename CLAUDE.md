# uhabits-clone

A 1:1 Loop Habit Tracker clone: a Rust/Crux core, Compose and SwiftUI shells, and an axum sync server with a read-only dashboard, built with Nix. **PLAN.md is the source of truth for scope, decisions and milestones. Read it first.** Progress lives in `docs/status.md`, so read that next when resuming.

## Working rules
- This session is the **orchestrator**. It plans, writes contracts and briefs, merges and runs gates. Feature work goes to subagents in their own git worktrees, with disjoint path ownership (PLAN.md §8).
- **Behavioural reference:** upstream `~/local/projects/uhabits` @ `82c1ff28`. When in doubt, upstream's behaviour wins, quirks included. Every intentional divergence goes in `docs/deviations.md`.
- **The core owns behaviour, and shells only render ViewModels and perform effects.** Don't put logic in Swift or Kotlin.
- **Verification tiers** (PLAN.md §6):
  - T0 `cargo nextest`
  - T1 `nix flake check`
  - T2 `nix run .#verify`
  - T3 `nix run .#verify-e2e`
  - T4 `nix run .#oracle-diff`
  - T5 `nix run .#parity-shots`
  - "Done" means the stated tier is green, reported with the command and pass counts.
- **Tests:**
  - Never weaken, skip or delete a test to get green.
  - Ported upstream tests change only with a deviations entry.
  - Screenshot goldens update only together with a viewed diff.
- **Versions:** Crux and BoltFFI are pinned exactly (see `docs/decisions.md`). Upgrade only as a dedicated task.
- **Nix first:** every tool comes from the flake and devshells; there are no global installs. If a tool is missing, add it to the flake.
- **Needs explicit user approval:** git push, anything in `~/local/projects/server/BasicBastardSelfhosted`, publishing images or releases, and anything that deploys.
- **Commits:** conventional commits, with no AI attribution trailers.
- **Agents commit after each logical step,** not only at the end. Usage limits can stop every agent mid-task, and a worktree holding uncommitted work can be lost.
  - To resume a stopped agent, send it a message by its id.
  - If its worktree is gone, start a new agent from the same brief.
