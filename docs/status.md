# Status ledger

The orchestrator keeps this file up to date. It's the resume point after compaction or a crash.

## Current milestone: M0–M4 done (tags m0–m4) · M5 done except the homeserver deploy, which is blocked on the user

| Track | Owner | Branch/worktree | State | Notes |
|---|---|---|---|---|
| S1 flake + workspace | orchestrator | main | done | T1 green: rust-clippy, rust-fmt, rust-tests, nix-fmt, nix-statix, nix-deadnix |
| S2 Crux+BoltFFI → Android | agent | worktree | in progress | |
| S3 iOS on Linux | agent | merged | done (partial: SDK-gated) | Swift↔Rust on Linux 7/7; ios-build wired, SKIPs until SDK; boltffi pack apple needs macOS → generate swift + hand-built xcframework |
| S4 oracle harness | agent | merged | done | hermetic Gradle (fetchDeps); T4 10k cases seed 1 and seed 7: 0 mismatches, --score-tol 0 (bit-exact); corpus replay in T1 |
| M2 contract | orchestrator | main | done | fa62cd2 habits-sync implemented (13 tests); store/dashboard signatures; ADR 0004 |
| M2 B1 core app + ffi | agent | merged | done | 640 Rust tests; T1/T2/T3 green on main; 36 viewmodel fixtures; deviations core-1..9; Time is a core-owned effect (no crux_time) |
| M2 review (security + sync) | agent | read-only | done | 4 findings: stale sync response leaks across accounts; the edit form clobbers remote edits; popup notes-dismiss re-asserts a stale value; worker panic hangs effects. Clean: JWT/JWKS, isolation, XSS, server txn |
| F2 M2 review fixes (core/ffi) | agent | merged | done | RoundTag on all 6 sync continuations (+2 extra holes: late token refresh, sign-in during sign-out); edit form diffs vs baseline; SetEntryNotes; worker catch_unwind (Store → error state, Io keeps serving); 11 regression tests fail-before/pass-after |
| M4-T time/DST/perf hardening | agent | merged | done | 3 time bugs fixed (DST midnight timer, tz change via non-clock path, reminder refire storm); DST reminder contract in docs/core.md; toggle 48.6→2.3 ms, startup 88→22 ms; oracle 0 |
| H1 M4 hardening backlog (a–e) | agent | merged | done | server id + 3 rotation triggers (crash marker, cursor past log end, `rotate-server-id`); ID tokens rejected via azp+scope; dashboard columns whole; logs on stderr, NO_COLOR/json. 708 tests; 10k proptests 82/82 |
| M3 C3 iOS shell (Linux-verified parts; SwiftUI unbuilt until SDK) | agent | merged | done | HabitsKit/HabitsCore/HabitsApp/HabitsWidget; 56 Swift tests on Linux incl. real core over FFI + dev-oidc/server sync; ios-codegen; SwiftUI is parse-checked only |
| M3 C2 Android detail/charts/widgets | agent | merged | done | upstream drawing ports; 54 JVM tests + Roborazzi goldens (show/widget fixtures, dark/pure black); 4 instrumented (widget host); card heights match upstream refs; deviation android-1 |
| M3 C1 Android infra + list/edit/settings/account | agent | merged | done | all screens/dialogs; AppAuth+Keystore; AlarmManager per DST contract; WorkManager; 14+3 instrumented incl. sign-in e2e with server check; parity ours 122 PNGs; deviations android-2..4 |
| T5 parity review | agent | merged | done | docs/parity-review.md: data identical everywhere; 38/38 screens have chrome/styling defects (D1–D16); cards 27 exact + 33 acceptable + 22 defects. D2/D4 routed to F3; the rest → polish track P2 after F3 |
| F4 cleartext gate (core/iOS/Android) + About links | agent | merged | done | https-only outside debug at core/iOS/Android; release plist without ATS exception; About = attribution + source; deviations sync-2, core-13. T2 743/743, T3 green on its branch |
| R1 Tandem rename + D3 public backup folder | agent | merged | done* | Tandem everywhere user-facing; D3 on core/iOS/Android; per-checkout caches (ios/android/dashboard). *BackupFolderTest flaked once on main (backup timing) → R1 fixing deterministically |
| P2 Android parity polish D1,D3,D5–D16 + harness | agent | merged | done | screens with defects 38→2 (only D3 row, R1 delivers); pairs matching 27→70/122; list 16/16; determinism 122/122; tolerance verdicts; TextInput error rendered; deviations core-14, android-5 |
| M4 review (post-m2 crates + Android/iOS security) | agent | read-only | done | 1 finding: iOS release allows cleartext sync (NSAllowsLocalNetworking + no scheme gate on Server URL). Everything else sound (server-id rotation, azp/scope, logging, DST cache, Keystore, exported components, PendingIntents, Keychain, App Group) |
| F3 core gaps (1)–(11) + shell updates | agent | merged | done | + D2/D4; T1 739/739, T2, T3 green on main; goldens: only intended settings/about changes |
| M2 B2 store/server/auth/testkit | agent | merged | done | 474 tests; PROPTEST_CASES=10000 67/67; 8 HTTP scenarios; image 21.8MB; fixed serde_json float round-trip bug in sync |
| M2 B3 dashboard | agent | merged | done | overview + detail pages, uPlot 1.6.32/htmx 2.0.11 vendored; 26 tests + insta; 12 Playwright shots reviewed by the orchestrator; T2 green on main |
| D1 M5 deploy drafts (deploy/ only, BBS read-only) | agent | merged | done | port 10310; Caddy bearer/forward-auth split with header strip; 2 Authentik apps + habits-users group; 21/21 BBS lints on a scratch copy; docs/deploy.md runbook with [CONFIRM] items |
| O1 dev-oidc auth code + PKCE + refresh | agent | merged | done | Authentik-shaped paths; 22 tests + 2 testkit e2e (expiry → 401 → refresh → sync); docs/dev-oidc.md |
| P1 T5 parity harness (upstream APK + shots) | agent | merged | done | 38 screen ids / 122 PNGs; 120/122 pixel-identical across runs; adapter for ours stubbed in tools/parity/parity.py; widgets/dialogs not captured yet |
| M2 B4 core views (show/widgets/reminders) | agent | merged | done | 86 view tests; fixtures/viewmodels/{show,widget,notification}__*; docs/core-views.md; T1 360/360, T2 green |
| M1 domain contract | orchestrator | main | done | f383fb8: time, models, EntryList container, recompute signature |
| M1 A-algo (crates/domain) | agent | worktree | in progress | started early: does not depend on spikes |
| M1 A-io (crates/io) | agent | merged d43b28f | done | 92 tests; 15/15 csv_export files byte-identical from fixture data. Held: crates/io/tests/pending/csv_golden.rs (not compiled; move to tests/ after A-algo) |

## User decisions (2026-12-01)
- **Confirmed:**
  - hostname/port `*.svc.idanreed.com:10310`;
  - dashboard TZ America/Chicago, **week starts Monday**;
  - GHCR image;
  - Forgejo primary with a GitHub `IdanReed/habits` push mirror, **public** repo;
  - Authentik: PKCE app + forward-auth app, both restricted to a dedicated group (only its members get access);
  - tokens: access 5 min, refresh 90 days rotated;
  - healthz, Gatus and egress as drafted;
  - About drops Rate/Feedback/Translate;
  - Android release keystore at `~/.config/habits-clone/release.jks` (outside the repo, user backs it up), APK on GitHub releases (Obtainium).
- **Pre-approved outward actions (do them when the step comes, no re-ask):**
  - 13: create the Forgejo + GitHub repos/mirror, push main and tags;
  - 14: push the `v0.1.0` tag → GHCR image via GitHub Actions;
  - 15: local BBS branch + stack tests;
  - 16: push the BBS branch to Forgejo main (Komodo deploy), run `nrs-vps` (blueprint) and `nrs-vm` if needed;
  - 17: publish the Android APK to GitHub releases.
- **App name: Tandem** (2026-12-01). It gives:
  - app id `com.idanreed.tandem`, redirect `com.idanreed.tandem:/oauth2redirect`;
  - host `tandem.svc.idanreed.com` (port 10310);
  - Authentik: app `tandem` (client id `tandem`), forward-auth app `tandem-dashboard`, group `tandem-users`;
  - image `ghcr.io/idanreed/tandem-server`, GitHub repo `IdanReed/tandem`, Forgejo repo `tandem`.
  - Crate names stay `habits-*` (internal).
- **Item 11, public backup folder (D3): yes**, to be built (core SettingKey + Platform folder pick + Android SAF tree URI).
- **Partner's Authentik username: skipped for now.** Deploy with `tandem-users` = idan only; add the partner by hand later (the runbook covers it).

## Blocked on user
- **Homeserver deploy (M5 step 16) is waiting on the user.**
  - The BBS branch `tandem` is ready and green at `~/local/projects/server/bbs-tandem`: commit 148e128 from forgejo/main, 21/21 lints, deploy-check 22/22, stack 3/3, authentik 26/26, gatus 6/6, caddy valid, image pinned.
  - `nrs-vm`/`nrs-vps` build from the user's BBS working copy, which holds 10 unpushed commits. `nrs-vm` currently fails sops (SCAN_SFTP_HOST_KEY missing).
  - Tandem needs `nrs-vm` (its data dir via stack-dirs.nix, and backup-prepare) and `nrs-vps` (the Authentik blueprint), so deploying it would also deploy the user's unpushed work. That's outside the approval.
  - User's choice:
    - (a) merge `tandem` into their main (merge-tree is clean; the merged tree passes 21/21 lints), run `sopsgen apply`, push, then `nrs-vm` + `nrs-vps`;
    - (b) tell the orchestrator to do (a) once they've sorted their pending work;
    - (c) defer.
- iOS SDK: download Xcode_27.1.xip (free Apple ID), then `nix run .#ios-sdk-setup -- ~/Downloads/Xcode_27.1.xip`. Until then, iOS is compiled only through Swift-on-Linux tests.

## Log
- 2026-12-02: M5 status:
  - **Done:** 13 (Forgejo idan/tandem + GitHub IdanReed/tandem public, both in sync); 14 (GHCR tandem-server:0.1.0, digest fce32e2a…); 15 (BBS branch `tandem` green in ~/local/projects/server/bbs-tandem); 17 (GitHub release android-v0.1.0: tandem-0.1.0.apk 44.7 MB, sha256 2283e026…, cert BA:74:8B:…:2E:78).
  - Final T5: 69/122 pairs matching. The new differences are expected: about and intro.s1 show the Tandem name (core-15); settings has the D3 row and the Account section (core-14).
  - **Remaining (user):**
    - 16: homeserver deploy. Merge `tandem` into BBS main, `sopsgen apply`, push, nrs-vm + nrs-vps; or tell the orchestrator to do it.
    - The partner's Authentik username (add them to tandem-users).
    - Xcode 27.1 SDK for iOS builds; SideStore setup on the partner's iPhone.
    - Back up ~/.config/habits-clone/.
  - **Optional follow-ups:**
    - R8 minify (keep rules for BoltFFI/generated types);
    - Forgejo→GitHub push mirror (UI token);
    - the Mac checklist;
    - the empty-list icon size (upstream draws ~105 sp);
    - the dashboard history-chart first label on phones.
- 2026-12-02: main green on every tier: T1 759/759, T2, T3 (18 instrumented + server check), T4 2000 seed 41 0 mismatches → tagged m3, m4 (pushed to both remotes). Final T5 capture running, then the release APK build and publish.
- 2026-12-02:
  - A watchdog-revived (unattended) session couldn't merge, commit or push: approvals aren't available headless. It left an uncommitted ledger note; the interactive session then merged R1 (214d63b, one backup per resume, core-17) and A1 (signed release build, keystore at ~/.config/habits-clone, cert SHA-256 BA:74:8B:…:2E:78).
  - Lesson: the deadman revive can only report, not finish approval-gated steps.
- 2026-12-01: BBS branch ready (step 15 done). Deploy (16) is BLOCKED on the user: nrs-* builds from the user's working copy, which has 10 unpushed commits and a failing sops check.
- 2026-12-01: GHCR image published: ghcr.io/idanreed/tandem-server:0.1.0 @ sha256:fce32e2ac0f48b39a163e3e609829abbf5b91808fd9f8db1ea9c4422ee22fb0d (public, anonymous pull OK). Workflow run 46816581936 green (5 min).
- 2026-12-01: M5 progress:
  - GitHub repo IdanReed/tandem created (public), main + tags pushed. Forgejo idan/tandem in sync.
  - Tag v0.1.0 pushed. The tag push didn't trigger Actions, so the workflow was dispatched by hand on v0.1.0 (run 46816581936).
  - BBS step 15 runs in a separate worktree `~/local/projects/server/bbs-tandem` (branch `tandem` from forgejo/main), because the user's BBS checkout has 8 unpushed commits + a dirty file. Before any nrs-vm/nrs-vps, check that the user's unpushed commits wouldn't be rolled back or deployed.
- 2026-12-01: R1 merged; main T1 757/757, T2 green (iOS SyncTests pass with per-checkout cache), T4 2000 seed 31: 0 mismatches; T3: BackupFolderTest flaky (timing of the post-picker backup) → R1 fixing. Proceeding with M5 server-side steps in parallel.
- 2026-12-01: P2 merged. T2's iOS SyncTests failure on main was cross-worktree contamination: nix/ios.nix keeps $cache/target and $cache/swiftpm-linux under ~/.cache/habits-clone/ios, shared by all worktrees, and R1's Tandem build leaked into main's run (dev-oidc came up as `tandem`). Fix assigned to R1 Phase B (per-worktree cache dirs).
- 2026-12-01: pushed main + tags to Forgejo `idan/tandem` (push-to-create; approved item 13). Gitleaks: no leaks in 183 commits. The GitHub push happens after the rename. Forgejo→GitHub push mirror needs a Forgejo UI token setup (optional, user); meanwhile both remotes are pushed directly.
- 2026-12-01: User chose **Tandem**, D3 yes, partner later. Autonomous run approved, with deadman re-armed. Plan:
  1. Merge P2.
  2. Rename track (Tandem ids everywhere user-facing) + D3.
  3. Tag m3/m4.
  4. M5 approved steps 13–17: repos/mirror/push, v0.1.0 image, BBS branch + stack tests, push BBS (Komodo) + nrs-vps/nrs-vm, verify the deploy, Android release APK on GitHub releases.
- 2026-12-01: F4 merged → M4 review finding closed. Follow-up sent to P2: Android TextInputDialog must render TextInput.error.
- 2026-12-01 (after the limit reset): F3 merged (T1 739/739, T2, T3 green). M4 review: 1 Important finding (iOS cleartext) → F4. P2 polish started. Remaining after P2+F4: tag m3/m4, final ledger, M5 needs the user's approval.
- 2026-12-01: C1 merged; main T1 730/730, T2 green, T3 green (17 instrumented + sign-in e2e: the server has the synced habit). parity-shots now also captures ours. T5 review and F3 started.
- 2026-12-01: M4-T merged; T1 730/730; T4 3000 cases seed 23: 0 mismatches. C1 told about the DST alarm contract.
- 2026-12-01: H1 merged (T1 708/708, T2 green). Doc follow-ups fixed (ADR 0005 ApplyResponse, deploy.md Authentik rebuild). Polish backlog: the uPlot History chart cuts its first axis label on phones (dashboard).
- 2026-12-01: C3 merged; T2 green. Core-gap backlog from C3, held until C1/C2 merge because renames change the generated Kotlin:
  (1) `Event::Import` / `SettingKind::Switch` are Swift keywords (codegen sed-patches them; rename);
  (2) a `codegen schema` mode;
  (3) an event to set the auth issuer;
  (4) SyncRequested dropped before load, and SyncVm can't express "loading";
  (5) `NotificationEvent::EnterValue { text }`;
  (6) list overflow/selection menu labels in the VM;
  (7) docs/core.md: the staticlib build flags (`--cfg boltffi_binding_expansion`).
  From C2: (8) core-views.md threshold is 80 dp, not px; (9) month_names in the score/frequency VMs (for i18n); (10) widget config outside the nav stack.
- 2026-12-01 ~13:30: second usage-limit stop (C1, C2, C3, P1, H1). Resumed C1/C2/C3/P1 with worktrees intact, telling them to commit often. H1's worktree was gone (uncommitted work lost) → H1 respawned fresh. Lesson: agent briefs now say to commit after each item.
- 2026-12-01: F2 merged; T1 671/671, T2 green → tag m2. (T3 deferred to the M3 merge: the shared emulator is in use by C1/C2.)
- 2026-12-01: D1 merged. Orchestrator fixed the image (binary on PATH=/bin; the compose healthcheck names it). M4 backlog:
  (a) server-epoch: after a server DB restore, devices must re-upload their full state (SyncResponse carries a DB id; a device seeing a new id resets cursor 0 and pushes to_changes);
  (b) docs/server.md says 404 for unknown paths, the server returns 401;
  (c) reject ID tokens as bearer;
  (d) dashboard calendar/frequency clipping;
  (e) plain logs when not a TTY;
  (f) OCI source label once the repo exists.
- 2026-12-01: B1 merged; main T1 640/640, T2 and T3 green; T4 3000 cases seed 11: 0 mismatches. M2 gate met; review running. M3 C1 started; C2 (detail/charts/widgets) and C3 (iOS) start when D1/O1 free slots.
- 2026-12-01: B2 merged. The orchestrator added `Change::validate_shape` (devices skip the drift check) and deflaked the testkit LWW scenario: random node ids broke a same-wall-time tie, 5/8 → 20/20 and 15× full suite green. T1 474/474. B1 told to wire DeviceStore.
- Open for later: (done: dev-oidc auth code flow, O1); server accepts ID tokens as bearer (M4 hardening: reject via token typ/at_hash heuristics or Authentik access-token claims); Caddy must strip a client-sent X-Authentik-Username (M5); image name ghcr.io/idanreed/habits-server assumed (M5).
- 2026-12-01: B3 merged (T2 green, incl. dashboard-shots). Polish list: the calendar card's leftmost column and the frequency chart's first axis label are clipped (dashboard, M4).
- 2026-12-01 ~08:50: session limit hit (reset 03:10) and stopped B1–B4 mid-task. User asked to arm deadman: done (claude-deadman-e0fab671, hourly; cancel when goal done). B4 verified and merged by the orchestrator. B1, B2, B3 resumed via SendMessage with their worktrees intact. Killed two orphaned waiter shells (`until ! pgrep -f "nix flake check"` matches itself).
- 2026-12-01: M1 review: 5 findings (import date OOM, key_between tie panic, unvalidated order keys, HLC counter overflow, O(n) max_hlc) all fixed in 7331a8a with regression tests; added Change::validate + plan_move. Tag m1. T1 275/275. B1/B2 notified of the API changes.
- 2026-12-01: S4 merged. M0 gate met → tag m0. M1 gate (ported tests, T4 0/10k, CSV golden, .db round-trips) met; /code-review pass on domain+io+sync before tag m1. T1 264/264.
- 2026-11-30: S3 merged; T2 (`nix run .#verify`) green on main. PLAN §7/§11 updated (Xcode 27.1 + ios-sdk-setup; iloader; VPN conflict confirmed).
- 2026-11-30: A-io merged (T1: 100/100 tests). Contract gaps relayed to A-algo: score lookup defaulting to 0.0, list-order helper.
- 2026-11-30: M1 started in parallel with M0 spikes (domain has no dependency on Crux/iOS). Store schema moved to M2-B2.
- 2026-11-30: plan approved; repo initialised; flake skeleton; T1 green.
