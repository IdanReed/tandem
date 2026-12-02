# uhabits-clone: Plan

Status: approved scope, not started. Written 2026-11-30.
Upstream reference: `isoron/uhabits` @ `82c1ff28` (2026-10-21, "Implement habit categories"), local clone at `~/local/projects/uhabits`.

## 0. Goal

A Loop Habit Tracker clone that matches upstream 1:1 in behaviour, for two people. Idan uses Android and his partner uses an iPhone, so both apps are daily drivers. The parts:

- A shared Rust core (Crux) behind native shells: Jetpack Compose on Android, SwiftUI on iOS.
- Offline-first sync to a Rust server running as a container on the homeserver.
- A read-only web dashboard on the server that shows both users' history and charts.
- Nix for everything that can be declarative.

**Not in scope:** Tasker/Locale plugin; HabitBull, Rewire and Tickmate importers; translations (English only, with string keys laid out so the upstream GPL strings can be ported later); App Store or TestFlight; a paid Apple developer account; habit sharing or private habits on the dashboard.

**Beyond upstream:** OIDC login, sync and its status UI, and the web dashboard.

## 1. Decisions

| Area | Choice | Why |
|---|---|---|
| Mobile core | **Crux `=0.20.x`** (latest release, 2026-08-07). Command API, facet-based typegen, **BoltFFI** pinned to an exact version and packaged in our flake (it isn't in nixpkgs). | Crux breaks on every minor release, and 0.21, which is still unreleased, removes serde-reflection typegen. Using facet now keeps the 0.21 upgrade small. Upgrades happen only as their own task. |
| Domain logic | **`habits-domain`**: a pure Rust crate with **no Crux dependency**. It holds models, computed entries, scores, streaks, chart data, CSV and Loop-.db IO, HLC and merge. | Both the mobile core and the server use it, so the dashboard numbers are the app numbers by construction. It's also the target of the upstream oracle. |
| Device storage | **SQLite via `rusqlite` (bundled), on the Rust side.** The core issues a custom `Store` effect, and Rust handles it through Crux `EffectRouter` instead of the shells. | One storage implementation, testable on Linux, shared with the server. Room/GRDB would mean writing it twice. |
| Sync | Offline-first. **LWW registers per field (habits) and per entry**, HLC timestamps, tombstones, and a server change-sequence cursor. See §3. | The data is small and conflicts are rare and harmless. It stays plain SQLite at both ends, so the dashboard queries it directly. CRDT blobs (automerge/loro) would be opaque to the dashboard. |
| Server | **axum 0.8 + rusqlite**, a single binary with a `healthcheck` subcommand. Nix `dockerTools` image. | Same pattern as `ratio-manager`, which already runs on the homeserver. |
| Web UI | **Read-only, server-rendered**: askama templates + htmx, **uPlot vendored** for time series, server-side SVG for the history grid, frequency punchcard and streak bars. No wasm. | One binary, easy Nix build, no CDN (BBS rule). The cards mirror uhabits' detail screen. |
| Auth | **Authentik native OIDC.** Mobile is a public client using Auth Code + PKCE with a custom-scheme redirect and `offline_access` refresh tokens. The server validates JWTs against the issuer's JWKS, and identity is `sub`. The web side uses Caddy forward-auth (`import protected`) and shows both users. | Matches BBS `docs/deploy.md` "Add an OIDC client" and the Immich mobile-redirect precedent. |
| Nix | One flake: **crane** for Rust, a pinned toolchain via rust-overlay with Android and iOS targets, **androidenv** (unfree, license accepted in the flake) with NDK and emulator, and **xtool** from nixpkgs. Gradle runs from the devshell, with deps fetched at build time; hermetic Gradle (`gradle.fetchDeps`) is a later nicety. | The NixOS aapt2 gotcha is handled with `android.aapt2FromMavenOverride`. |
| Android | Compose + Material 3, **Glance** widgets, `AlarmManager` exact reminders, WorkManager sync, AppAuth-Android. minSdk 28. | |
| iOS | SwiftUI, iOS 17+, **`ObservableObject` instead of `@Observable`** (xtool has macro issues, #197), WidgetKit, `UNUserNotificationCenter`, `ASWebAuthenticationSession`, `BGAppRefreshTask`. A **SwiftPM layout** so xtool builds it on Linux now and Xcode (via XcodeGen) can build it later. | See §7. |
| Distribution | Android: a signed release APK on Forgejo/GitHub releases (Obtainium can track it). iOS: an **unsigned .ipa signed and installed by SideStore** with a free Apple ID. | No $99/yr account (see §7). |
| License | **GPL-3.0-or-later.** | We port upstream algorithms, tests, fixtures and later strings, so the result is a derivative work. |
| Name | **Tandem** (decided 2026-12-01). App ID **`com.idanreed.tandem`** (redirect `com.idanreed.tandem:/oauth2redirect`), host `tandem.svc.idanreed.com`, Authentik application `tandem`, image `ghcr.io/idanreed/tandem-server`. | Internal names stay `habits`: crates `habits-*`, the `habits-server` binary, `HABITS_*` variables, Kotlin packages. Renaming them is churn with no user-visible effect. |

## 2. Architecture

```
┌──────────────────────────── crates/ (Rust workspace) ─────────────────────────────┐
│ domain   pure logic: Habit/Entry/Frequency/WeekdayList, computed entries,         │
│          completion, Score, Streaks, chart buckets, CSV export, Loop .db v26 IO,  │
│          HLC + LWW merge                                                          │
│ store    rusqlite schema + migrations (device schema & server schema), queries   │
│ core     Crux App: Event / Model / ViewModel per screen / Effects:                │
│          Render · Http (sync, token refresh) · Store · Time · Notify (reminders)  │
│          · Auth (shell login + secure storage) · Platform (files, share, widgets) │
│ ffi      BoltFFI bridge + EffectRouter (Store handled in Rust, rest → shell)      │
│ server   axum: /api/v1/sync, /healthz, dashboard (askama+htmx+uPlot+SVG)         │
│ dev-oidc tiny test issuer (JWKS + token mint) for hermetic auth tests             │
│ testkit  headless Rust "shell" that drives core for multi-device sync sims        │
│ oracle   differential runner: our domain vs upstream Kotlin harness               │
└──────────┬─────────────────────────┬───────────────────────────┬─────────────────┘
           │ JNI (.so via cargo-ndk) │ C ABI (staticlib/xcfw)    │ crate dep
   shells/android                shells/ios                  server binary → OCI image
   Compose · Glance · AppAuth    SwiftUI · WidgetKit         tandem.svc.idanreed.com
           └────────── HTTPS over tailnet (Headscale) ───────────┘
```

Repo layout:

```
flake.nix  flake.lock  Cargo.toml  rust-toolchain.toml  LICENSE (GPL-3.0)
crates/{domain,store,core,ffi,server,dev-oidc,testkit,oracle}
tools/oracle-kotlin/      Kotlin CLI over upstream uhabits-core (JVM target); upstream pinned as a flake input
fixtures/upstream/        ported uhabits-core test assets (csv_export/, loop.db, databases/0NN.db, views/*.png)
fixtures/viewmodels/      core ViewModel JSON snapshots → consumed by shell screenshot tests
fixtures/oracle/          committed oracle corpus (scenario → expected JSON), so T1 needs no JVM
shells/android/  shells/ios/
deploy/                   compose.yaml, Caddy snippet, Authentik blueprint, egress.nix drafts (copied into BBS at M5)
docs/status.md            progress ledger (orchestrator's resume point)
docs/decisions.md         ADRs (version pins, deviations)
docs/deviations.md        every intentional divergence from upstream behaviour, with reason
```

Rules for the core:

- The core owns all behaviour: sorting, filtering, toggle cycles, what a card shows, reminder schedules.
- Shells only render a ViewModel and perform effects.
- Shells hold no business logic. That's what makes an unverified iOS shell an acceptable risk.

## 3. Data and sync

- **Keys.** A habit is keyed by `uuid`, as upstream already does. An entry is keyed by `(habit_uuid, day)`, where `day` is a **local calendar date** (upstream `LocalDate`, days since 2000-01-01) and never a timestamp. Devices in different time zones therefore agree. The midnight-delay preference only shifts what counts as "today".
- **Habit fields** are each an LWW register: name, question, description, category, color, frequency, type, target_type, target_value, unit, archived, reminder, position, deleted.
  - `position` is a **fractional index string**, so concurrent reorders don't collide. The upstream integer `position` is derived from it on export.
- **Entry fields** `value` and `notes` are separate LWW registers.
- **HLC** is `(wall_ms, counter, device_id)`, small enough to hand-roll in `domain`. Wall time comes into the core through the Time effect, which keeps the logic deterministic in tests.
- **Device side:** domain tables plus an `outbox` of local changes not yet acknowledged.
- **Server side:** per-user tables plus `changes(seq, …)` with a monotonic `seq`.
- **`POST /api/v1/sync {cursor, changes[]}`**: the server merges by LWW and returns `{changes since cursor, new_cursor}`.
  - It's idempotent, so re-sending is always safe.
  - Triggers: after local edits (debounced), on foreground, and periodically (WorkManager / BGAppRefresh).
- **Never stored or synced:** computed entries, scores and streaks. Like upstream, they're recomputed from entries on device and on the server alike.
- **Device-local:** preferences (upstream treats them as per-device) and notification state.
- **Invariants**, each a property test:
  - Any interleaving of ops and syncs across N replicas converges to identical state.
  - Re-push is idempotent.
  - A deleted habit stays deleted under concurrent edits; the tombstone is its own register.
  - Merge is commutative and associative.

## 4. Auth and network

- Caddy listens on the tailnet only, so **both phones need the Tailscale app joined to Headscale in order to sync**. Login itself works anywhere, because `auth.idanreed.com` is public on the VPS. Offline-first covers the gaps.
- **Mobile login:** the shell runs the browser flow (AppAuth / `ASWebAuthenticationSession`), stores tokens in Keystore / Keychain through the `Auth` effect, and the core refreshes them via Http.
- **Server:**
  - `/api/*` takes a bearer JWT validated against the JWKS (cached), and skips forward-auth.
  - The dashboard routes use forward-auth headers.
  - Users are created on first sync from `sub`, `preferred_username` and `email`.
  - The Authentik app is bound to a group containing just the two of you.
- **Hermetic tests** use `crates/dev-oidc`. Mobile e2e tests point the app at it through a debug-build issuer override.

## 5. Parity scope

**In:**

- **List screen:** checkmark/number grid of the last N days, categories, sorts (manual, name, color, score, status; picking one again reverses it; category always first), filters (hide archived, hide completed / "entered"), search, multi-select (edit, color, categorise, archive, delete), drag reorder, short-toggle preference, value and notes popups.
- **Detail cards:** subtitle, overview, target, score, history plus editor, streaks, frequency, bar chart, notes. Bucket sizes come from the inventory.
- **Edit habit:** yes/no vs measurable, every frequency form, unit, target type and value, reminder time and days, color (20-colour palette), category.
- **Settings:** short toggle, midnight delay, skips, question marks, reverse day order, theme (auto/light/dark/pure black), disable animations, widget opacity, first weekday, export .db and CSV, import Loop .db (merged by UUID), auto backup (5 kept).
  - Android only: reminder sound, sticky notifications.
- **Reminders:** per weekday, with actions Yes/No (yes/no habits), Enter value (numerical) and Snooze, plus the upstream skip conditions.
- **Widgets:** all six types (checkmark, history, score, streak, frequency, target) plus stacked variants, on both platforms. On iOS, see §7 for interactivity.
- **Confetti and intro hints.**

**Quirks to replicate exactly:**

- Weekday bitmask starts at **Saturday** (bit 0).
- Scores are computed to **today + 30**.
- YES_AUTO overrides an explicit NO inside an interval.
- Incrementing from UNKNOWN gives 999.
- An AT_MOST habit with an empty period counts as completed.
- Numerical values are stored ×1000.
- The `Frequency` model only normalises `num == den` to 1/1. The edit UI separately resets `num ≥ den` to 1/1, and the numerical picker can keep an old numerator (e.g. 3/7 numerical). `docs/oracle.md` lists all 21 upstream quirks.
- No undo, since upstream has none.

**Upstream tests to port first:** `ScoreListTest` (23), `EntryListTest` (14), `StreakListTest`, `ScoreTest`, `EntryTest`, `WeekdayListTest`, `DatesTest`, `ImportTest`, `HabitsCSVExporterTest`, `Version22/23/26Test`. That's about 274 core tests in all, plus the `csv_export/` golden output.

## 6. Verification loop

Every tier has a single entry point. An agent may only report "done" with the tier its brief names green, and must give the command and pass counts as evidence.

| Tier | Command | Speed | Contents |
|---|---|---|---|
| **T0** | `cargo nextest run -p <crate>`, `cargo clippy`, `cargo fmt --check` | seconds | inner loop while editing |
| **T1** | `nix flake check` (hermetic) | minutes | See below. |
| **T2** | `nix run .#verify` | ~10 min | See below. |
| **T3** | `nix run .#verify-e2e` | slow, per milestone | See below. |
| **T4** | `nix run .#oracle-diff -- --cases N` | per milestone, or nightly | See below. |
| **T5** | `nix run .#parity-shots` + reviewer agent | per milestone | See below. |

- **T1, `nix flake check`:**
  - All Rust tests:
    - Ported upstream tests.
    - The oracle corpus replay.
    - insta ViewModel snapshots.
    - Store migration tests.
    - Sync convergence proptests.
    - Server integration tests (in-process axum, temp SQLite, `dev-oidc`).
    - Dashboard HTML snapshots.
  - Static checks: clippy `-D warnings`, rustfmt, nixfmt, statix, deadnix.
  - Packaging: the server image builds.
- **T2, `nix run .#verify`:**
  - T1.
  - Android:
    - Gradle JVM unit tests.
    - **Robolectric + Roborazzi screenshot tests that render `fixtures/viewmodels/*.json`**, so no emulator is needed.
    - `assembleDebug`.
  - iOS: an xtool build (a compile gate), and `swift test` on Linux for the non-UI Swift glue, if the S3 spike shows that's feasible.
  - Playwright screenshots of the dashboard.
- **T3, `nix run .#verify-e2e`:**
  - Headless emulator (`/dev/kvm` is usable; swiftshader GPU) running instrumented Compose tests against the real Rust `.so`.
  - Multi-device sync e2e: emulator + 2 `testkit` clients + a local server container + `dev-oidc`.
  - Offline/online flapping, time zone, DST and midnight-delay cases.
- **T4, `nix run .#oracle-diff -- --cases N`:**
  - Random scenarios generated by proptest, run through **upstream Kotlin uhabits-core (JVM)** and through `habits-domain`.
  - Compared: computed entries, completion, scores, streaks, chart buckets and CSV bytes.
  - Scores aim for bit-exactness (same f64 operation order), with ≤1e-12 tolerated and anything above logged in `docs/deviations.md`.
  - Also checks `.db` round-trips: our export into upstream `LoopDBImporter`, and theirs into ours.
  - New failing cases are minimised and **appended to `fixtures/oracle/`**, which T1 replays.
- **T5, `nix run .#parity-shots` + reviewer agent:**
  - The same dataset is rendered in the upstream app (built from the pinned source, data loaded through its own .db import) and in ours, on the emulator, with screenshot pairs taken per screen and card.
  - A reviewer agent compares the pairs and files discrepancies.
  - Also reviews dashboard screenshots.

**Fixture contract:**

- Core insta snapshots are exported to `fixtures/viewmodels/`.
- The Android screenshot tests render those fixtures, and the iOS ones will on the Mac later.
- A change to a ViewModel therefore shows up as a reviewed diff in every shell.

**Rules:**

- Agents never weaken, skip or delete a test to make it pass.
- Ported upstream tests can change only with an entry in `docs/deviations.md`.
- Screenshot goldens are updated only together with a viewed diff.

## 7. iOS without a Mac (for now)

**Build path, spike S3 in M0:**

1. **xtool** (nixpkgs; 2.0 is in beta) builds SwiftPM iOS apps on Linux. It uses a Darwin SDK extracted from `Xcode.xip`. You download **Xcode 27.1** once with a free Apple ID; it has to match nixpkgs Swift 6.4.2. Then `nix run .#ios-sdk-setup -- ~/Downloads/Xcode_27.1.xip` runs unattended (S3, ADR 0003).
2. The Rust core cross-compiles to `aarch64-apple-ios` as a **staticlib**, which needs no Apple linker. Bundled SQLite's C code is compiled with nixpkgs clang `-target arm64-apple-ios -isysroot <xtool SDK>`. `boltffi pack apple` needs macOS (it calls `xcodebuild` and `lipo`), so on Linux we use `boltffi generate swift`/`header` and assemble the xcframework by hand (it's a directory plus Info.plist).
3. xtool links the app and produces an **unsigned .ipa**.

**Install path:**

- **SideStore** on the partner's iPhone signs the .ipa with a free Apple ID and refreshes it on the device every 7 days.
- One-time setup:
  - Turn on Developer Mode.
  - Install SideStore and make the pairing file with **iloader**, which is in nixpkgs. jitterbugpair is archived.
- Free-account limits:
  - 3 active sideloaded apps, SideStore included.
  - 10 app IDs per 7 days; the app plus its widget extension use 2.
- **Confirmed friction:** iOS runs one VPN at a time, and SideStore's LocalDevVPN has to be on while it installs or refreshes, so Tailscale goes off for a moment each week. A Shortcut that swaps the two is untested; the fallback is a weekly reinstall over USB.
- **Apple's sign-in changes on 2026-11-20 broke some tools,** and SideStore 0.6.4 is marked do-not-use. Check the latest release first (`docs/install-ios.md`).
- **App Groups and widget extensions work under SideStore,** which rewrites the IDs. xtool 1.24's own free-ID install drops App Groups, so that fallback loses widgets until xtool 2.0.

**Limits:**

- No simulator and no XCTest/XCUITest on Linux.
- xtool lacks asset catalogs and App Intents, and has macro rough edges.
- So:
  - iOS widgets ship **read-only** until a Mac exists, because interactive widgets need App Intents.
  - We avoid `@Observable`.
  - The app icon goes through xtool config.
  - Widget↔app data sharing needs **App Groups** under free provisioning. SideStore claims support; S3 verifies it.

**Verification on Linux:**

- The compile gate.
- `swift test` on Linux for generated types and the effect handler, if feasible.
- Everything else rests on the "thin shell" rule plus core tests.
- Manual check on the partner's phone at each milestone.

**When the Mac arrives** (checklist goes in `docs/mac-setup.md`):

- nix-darwin + Xcode + SSH alias, then the Mac as a remote builder.
- XcodeGen spec over the same sources.
- Simulator snapshot tests of `fixtures/viewmodels`.
- Interactive widgets.

**If S3 fails partway,** the iOS shell keeps being written against the same contract, unbuilt, and the blocker is recorded in `docs/status.md`.

## 8. Orchestration protocol

- **Orchestrator role.** The main session plans, writes the contracts and the agent briefs, merges, runs the gates, and owns `docs/status.md`, the ledger it resumes from after compaction or a crash. For long autonomous runs, arm `/deadman`. It doesn't write feature code beyond contracts and glue.
- **Contract first.** Each milestone starts with a contract commit from the orchestrator:
  - Domain types.
  - Crux `Event` / `ViewModel` / `Effect` enums.
  - DB schema.
  - Sync API types (Rust types shared by server and testkit).
  - Tracks build against the frozen contract, and only the orchestrator may change it.
- **Fan-out.** Up to 4–5 agents at once, each in its **own git worktree** (`isolation: "worktree"`), with **disjoint directory ownership**. A milestone can run as a Workflow script (fan out, then verify, then review) when the goal prompt opts into workflows.
- **Each brief states:**
  - The paths the agent owns, and the paths it must not touch.
  - The contract it builds against.
  - The exact verify command that must be green.
  - The definition of done.
  - The required report: what changed, the test evidence (command and pass counts), known gaps, and deviations.
- **Merge gate:**
  1. The agent rebases on `main` and gets T2 green in its worktree.
  2. The orchestrator merges, and T2 runs on `main`.
  3. At milestone end: T3, T4, T5, and a `/code-review high` pass, followed by a fix round.
  4. Then the milestone is tagged `m<N>`.
- **Outward-facing actions need explicit approval:** pushing to Forgejo/GitHub, any change in `~/local/projects/server/BasicBastardSelfhosted`, publishing images, or anything that triggers a Komodo deploy.
- **Commits:** conventional commits, with no AI attribution trailers.

## 9. Milestones

### M0: Foundations and spikes

The orchestrator runs these 4 spikes in parallel:

- **S1, flake and workspace:**
  - crane, pinned toolchain with targets `aarch64-linux-android`, `x86_64-linux-android`, `aarch64-apple-ios`, `aarch64-apple-ios-sim`.
  - Devshells `default`, `android`, `ios`.
  - Stubs for `verify*` apps.
  - `git init`, GPL LICENSE, `docs/status.md`.
- **S2, Crux and BoltFFI on Android:**
  - The skeleton: a minimal core (counter + `Store` effect via EffectRouter + rusqlite) → APK → headless emulator → instrumented test passes.
  - BoltFFI CLI packaged in the flake.
  - An ADR pinning exact versions.
- **S3, iOS on Linux:** the steps in §7, ending in a written report per step. Needs the user to download Xcode 27.1 for the SDK steps.
- **S4, oracle harness:**
  - Upstream pinned as a non-flake input.
  - The upstream JVM core built under Nix.
  - A Kotlin CLI that takes a JSON scenario and returns JSON results for computed entries, completion, scores, streaks, chart data, CSV export, and .db import/export.

**Gate:** T1 green; the emulator round-trip passes; the oracle CLI answers one scenario; the S3 report is written; the version-pin ADR exists.

Fallback: if Crux/BoltFFI 0.20 is unworkable, fall back to Crux 0.18 + UniFFI, the mature bridge. That needs your sign-off.

### M1: Domain parity

The orchestrator lands the contract first: `crates/domain` `time`, `models`, the `EntryList` container, and the `habit::recompute` signature. Then two tracks run in parallel:

- **A-algo** (`crates/domain`): entries, intervals, completion, scores, streaks, all chart and card data, and list sorting/matching. It's one track because scores depend on computed entries. It also wires `habits-domain` into the S4 oracle.
- **A-io** (new `crates/io`, `habits-io`): CSV export, plus Loop `.db` v26 import/export with migrations 09–26. It gets its own crate so `domain` stays pure, since this needs rusqlite.

The device storage schema moves to M2-B2, because it's shaped by sync.

**Gate:**

- Every ported upstream core test passes.
- T4 shows **0 diffs over 10k cases**.
- `csv_export/` is byte-identical.
- `.db` round-trips in both directions.

### M2: App core, sync and dashboard

Three tracks in parallel:

- **B1, Crux core:**
  - Every screen's events and ViewModels: list (sort, filter, search, categories, multi-select, reorder), detail cards, edit, settings, import/export.
  - Preferences and reminder schedule computation.
  - insta fixtures.
- **B2, sync and server API:**
  - HLC, outbox, merge, `/api/v1/sync`.
  - JWT/JWKS validation, `dev-oidc`.
  - `testkit` multi-device sims and convergence proptests (≥10k cases).
- **B3, dashboard:**
  - Read-only cards for both users, built on `domain` + `store`.
  - Playwright screenshots.

**Gate:** T1 + T2 green; 2 testkit clients and the server converge; the dashboard screenshots have been reviewed.

### M3: Shells

Three tracks in parallel:

- **C1, Android:**
  - All screens and themes, plus Roborazzi screenshots.
  - AppAuth login, WorkManager sync, reminders with notification actions, SAF import/export and auto-backup.
- **C2, Android widgets:** the 6 types plus stacked variants, in Glance.
- **C3, iOS:**
  - All screens, local notifications with actions, `ASWebAuthenticationSession`, BG refresh.
  - Read-only WidgetKit.
  - xtool build, if S3 worked.

**Gate:**

- T2 + T3 green.
- T5 Android parity review closed.
- iOS compiles, or is documented as blocked.

### M4: Hardening

- Sync e2e with emulator + testkit + server.
- Time zone, DST, midnight delay, flapping network.
- Performance on 30 habits × 10 years.
- `/code-review high` and `/security-review` on the server (auth, input limits, per-user isolation on the API).

**Gate:** every tier green and every finding closed.

### M5: Ship

Prepared autonomously; **each outward step needs your approval.**

- **Server image:**
  - `dockerTools`, version-tagged.
  - Pushed to GHCR by GitHub Actions, following the `ratio-manager` precedent. The Forgejo registry is the alternative.
- **BBS changes, on a branch:**
  - `stacks/tandem/compose.yaml`:
    - Bound to `127.0.0.1:10310` (next free in the Tracking block; re-check `docs/services.md`).
    - `user: 1000:1000`, healthcheck subcommand.
    - Data in `/mnt/fast/tandem`.
  - Komodo `[[stack]]` entry.
  - Caddy vhost `tandem.svc.idanreed.com`: forward-auth for the web, bearer for `/api/*`; satisfies the AS-5 lint.
  - Authentik blueprint: public PKCE client, custom-scheme redirect, group-bound.
  - `secrets.sops.json` + `secrets.example.env`.
  - `sqlite_backup` line in `backup-prepare.sh`.
  - `egress.nix`, allowing only `auth.idanreed.com` for JWKS.
  - Gatus probes, Glance tile, `docs/services.md` row.
  - `./tests/run.sh stack habits` green.
- **Android:** a signed release APK, with the keystore held in sops.
- **iOS:** a `.ipa` for SideStore.
- **Install walkthrough:** `docs/install.md`.

## 10. Risks

| Risk | Mitigation |
|---|---|
| Crux/BoltFFI churn and open bugs (executor task eviction #577, stream wakeups #441, Swift 6 codegen #670) | Exact pins, the S2 spike, and the thin-effect design. Avoid streams where a plain command works. Generated Swift builds in Swift 5 mode. Fall back to 0.18 + UniFFI. |
| iOS can't be built on Linux | S3 exit criteria; the shell is still written to the contract; a Mac checklist. |
| Free provisioning: App Groups, 7-day expiry, VPN conflict | Verified in S3. If App Groups fail, iOS widgets wait for the Mac. Fallback is reinstalling via xtool. |
| iOS limit of 64 pending notifications (habits × weekdays) | Use one repeating daily trigger when all 7 days are selected; otherwise weekly repeats, prioritised by next fire time. |
| Gradle/AGP on NixOS | Gradle from the devshell, aapt2 override; hermetic deps later. |
| Floating-point score drift vs Kotlin | Same operation order, an oracle at ≤1e-12, deviations logged. |
| Phones off the tailnet | Offline-first; a sync status shows "last synced". |

## 11. Steps only you can do

1. **iOS SDK:** download Xcode 27.1 (`Xcode_27.1.xip`, about 5 GB) from developer.apple.com with any Apple ID, then run `nix run .#ios-sdk-setup -- ~/Downloads/Xcode_27.1.xip`. It needs about 25 GB free while it runs and keeps about 7 GB. For USB installs, add `services.usbmuxd.enable = true` to your NixOS config.
2. **Partner's iPhone:** turn on Developer Mode, install SideStore with iloader from Linux, and install Tailscale on Headscale.
3. **Your Android phone:** allow installs from unknown sources, and have Tailscale connected.
4. **Approve the M5 outward steps:**
   - Create the Forgejo repo and GitHub mirror.
   - GHCR publish.
   - Push the BBS branch, which deploys via Komodo and applies the Authentik blueprint.
5. **Later:** set up the Mac (`docs/mac-setup.md`).

## 12. Defaults you can override in the goal prompt

- ~~App name `habits` and ID `com.idanreed.habits`~~ → decided: **Tandem**, `com.idanreed.tandem` (2026-12-01).
- Port 10310.
- GHCR rather than the Forgejo registry.
- minSdk 28 / iOS 17.
- Prepare-only deploy.
- Agent concurrency ≤5.
