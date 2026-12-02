# The iOS shell (`shells/ios`)

The SwiftUI app for the partner's iPhone. Like the Android shell it renders the core's `ViewModel` and performs the core's effects; it holds no behaviour (PLAN §2, `docs/core.md`). It is built on Linux with xtool and installed with SideStore ([ADR 0003](adr/0003-ios-on-linux.md), [install-ios.md](install-ios.md)).

**State (M3, track C3):** every screen, dialog, effect handler and widget is written. Everything that isn't SwiftUI builds and is tested on Linux against the real core; the SwiftUI code is only syntax-checked until the Darwin SDK is installed (see [What is verified where](#what-is-verified-where)).

## Commands

```sh
nix run .#ios-codegen        # Generated/: Swift types, BoltFFI bindings, type schema
nix run .#swift-linux-test   # codegen, habits-ffi staticlib, dev-oidc + habits-server, swift build + swift test
nix run .#ios-build          # needs the SDK: Tandem.ipa + HabitsFFI.xcframework in shells/ios/out/
nix run .#ios-sdk-status     # is the SDK there? how to install it
```

`nix run .#verify` (T2) runs `swift-linux-test`, then `ios-build` when the SDK is installed and prints `SKIP ios-build: SDK missing …` otherwise. `HABITS_IOS_CONFIGURATION=debug nix run .#ios-build` builds the debug configuration, the only one that talks plain HTTP (to dev-oidc and a local server, see [Plain HTTP](#plain-http)); the default is `release`. `HABITS_IOS_TEST_OIDC_PORT` / `HABITS_IOS_TEST_SERVER_PORT` move the test servers off 18611/18610.

**Several checkouts.** The scripts' build outputs (the cargo target with the staticlib, dev-oidc and habits-server; SwiftPM's scratch dir; the `.ipa`'s extracted binary) live in `~/.cache/habits-clone/ios/<checkout>/`, where `<checkout>` is the first 12 hex digits of the SHA-256 of the checkout's path. Git worktrees build different code, and a shared directory once handed one worktree's dev-oidc to another's `SyncTests`. Only what every checkout can share stays in `~/.cache/habits-clone/ios/` itself: the gcroot that keeps xtool's toolset alive (the SDK lives in SwiftPM's own directory). Two runs at once still share the test ports, so `swift-linux-test` refuses to start when 18611 or 18610 already answers: wait, or set the port variables.

## Layout

```
shells/ios/
  Package.swift          one SwiftPM package: xtool, swift test on Linux, Xcode later
  xtool.yml              app com.idanreed.tandem + widget extension
  boltffi.apple.toml     overlay enabling [targets.apple] for `boltffi generate swift`
  Generated/             (git-ignored) SharedTypes + Serde, HabitsFFI bindings, schema.json,
                         Info/ (the app's Info.plist per configuration)
  Sources/
    CHabitsFFI/          module map over the generated boltffi.h (git-ignored), links libhabits_ffi.a
    HabitsKit/           Foundation only, Linux-tested: Core, handlers, auth, widgets, palette, fixtures
    HabitsCore/          FfiBridge: HabitsKit's Core over BoltFFI's CoreFfi (links Rust)
    HabitsUI/            SwiftUI shared by app and widget: theme, glyphs, ring, charts, widget views
    HabitsApp/           the app: screens, dialogs, iOS adapters (Keychain, ASWebAuthenticationSession,
                         UNUserNotificationCenter, WidgetCenter, BGTaskScheduler)
    HabitsWidget/        the WidgetKit extension (read-only, no Rust)
  Tests/
    HabitsTestSupport/   fakes of every handler protocol, a test executor, a FakeBridge
    HabitsKitTests/      fixtures, wire format, Core, handlers, palette, packaging
    HabitsCoreTests/     the real core over FFI: end to end, and sync through dev-oidc + habits-server
  Support/               Info.plists (Habits-Info.plist for every configuration, Habits-Info.debug.plist
                         the debug app's additions) and entitlements (App Group group.com.idanreed.tandem)
  Resources/AppIcon.png  xtool iconPath (no asset catalogs)
```

Every target uses Swift 5 language mode: the generated code isn't Swift 6 clean (PLAN §10), and the UI hasn't met the compiler yet.

## Codegen

`nix run .#ios-codegen` writes four things, all git-ignored like `shells/android/generated/`:

1. **Types:** the repo's codegen binary, `cargo run -p habits-ffi --features codegen --bin codegen -- swift Generated`, as for Kotlin. facet_generate 0.19.1 doesn't escape Swift keywords, so the binary refuses to generate when a case or field name would be one (rename it in the core). The generated `Package.swift` is dropped; `Serde` and `SharedTypes` are targets of ours.
2. **Bindings:** `boltffi generate swift --overlay shells/ios/boltffi.apple.toml`, run in `crates/ffi` (its `boltffi.toml` keeps Apple disabled; the overlay enables it without touching the crate). It writes `HabitsFfiBoltFFI.swift` (`CoreFfi`, the `CruxShell` protocol) and `boltffi.h`, which moves next to the `CHabitsFFI` module map. `boltffi pack apple` needs macOS (S3).
3. **Schema:** `cargo run -p habits-ffi --features codegen --bin codegen -- schema Generated/schema.json` writes the facet registry behind those types as JSON. The generated Swift types only speak bincode; with field and variant names from the schema, `HabitsKit.Transcoder` turns the core's serde-JSON fixtures into bincode and back, so tests (and later, previews and Mac snapshot tests) read `fixtures/viewmodels/*.json` straight into the generated types.
4. **Info.plists:** `Generated/Info/Habits-Info.release.plist` is `Support/Habits-Info.plist`; `Habits-Info.debug.plist` adds `Support/Habits-Info.debug.plist`'s keys (a repeated key is an error). xtool takes one `infoPath` for every configuration, so `xtool.yml` points at `Generated/Info/Habits-Info.plist` and `ios-build` copies the configuration's plist there before building (run `ios-codegen` first when building with xtool by hand).

**Building habits-ffi.** The Swift bindings call BoltFFI's newer export names (`boltffi_init_class_habits_ffi_core_ffi_new`); a plain `cargo build` of the crate exports the older ones (`boltffi_core_ffi_new`). The scripts therefore build it as `boltffi build` does: `cargo rustc -p habits-ffi --lib --crate-type staticlib … -- --cfg boltffi_binding_expansion` with the `BOLTFFI_BINDING_EXPANSION*` environment (`ffiStaticlib` in `nix/ios.nix`). Only the staticlib is built: the crate's cdylib would need Apple's linker for iOS.

**The xcframework.** `ios-build` also assembles `out/HabitsFFI.xcframework` by hand (an `Info.plist`, `ios-arm64/` and, when the SDK bundle has the simulator SDK, `ios-arm64-simulator/`, each with `libhabits_ffi.a` and `Headers/{boltffi.h,module.modulemap}`). xtool doesn't need it (it links through the `.systemLibrary` and `-L`); it is for an Xcode build on a Mac (`.binaryTarget`), which is also the ADR 0003 fallback if `-L` linking fails under Swift Build.

## Architecture

```
SwiftUI (HabitsApp, HabitsUI) ──Event──▶ Core (HabitsKit) ──bincode──▶ FfiBridge ──▶ CoreFfi (Rust)
        ▲   @ObservedObject core.view          ▲  main queue                         │
        │                                      └── EffectInbox ◀── CruxShell.process_effects (Rust threads)
        └──────────── handlers: Time · Http · Auth · Notify · Platform · Widgets (protocol-based)
```

- **`Core`** (HabitsKit) owns a `CoreBridge` and an `Executor` (the main queue in the app, a serial test queue on Linux). Effects arrive on Rust worker threads and hop to the executor; a batch is handled in order; Render re-reads `view()`. Outputs are resolved on the executor. Render, Notify, Platform and Widgets are fire-and-forget and never resolved. `Core` is an `ObservableObject` where Combine exists (manual `objectWillChange`; no `@Published`, no `@Observable`, xtool #197) and takes plain observers elsewhere.
- **Time** answers `Now` with the UTC offset at that instant (`TimeZone.secondsFromGMT(for:)`) and `After` with a one-shot timer, never cancelled (ADR 0005).
- **Http** maps crux_http's request onto `URLRequest` (headers as-is, repeats kept) and every completed exchange, any status, onto `HttpResult.ok`; only transport failures are errors (`timeout`, `url`, `io`). An `http://` request outside a debug build is a `url` error and never reaches the transport ([Plain HTTP](#plain-http)).
- **Auth** (`AuthHandler`): `Load` reads the Keychain. `SignIn` discovers the issuer, builds the authorize URL with PKCE (S256), state and nonce, runs `ASWebAuthenticationSession`, checks state, exchanges the code, checks the ID token's nonce, **stores the session, then** answers; a second `SignIn` while one runs joins it (one browser session). `Store` is the core's refresh: written **synchronously**, before the next request of the same batch (the core sends `Auth::Store` and the retried sync together), so a rotated refresh token is never lost. `SignOut` deletes, then revokes the refresh token (best effort). The token refresh itself, single-flight and backoff are the core's (`crates/core/src/sync.rs`). The issuer and client id are the core's; a debug build (`AppEnvironment.debugBuild`, `#if DEBUG`) has Settings → Sign-in server to point them at dev-oidc. Plain-HTTP issuers are refused except in debug builds ([Plain HTTP](#plain-http)).
- **Notify** applies the core's iOS plan (`schedule.ios.requests`, B4's `views::reminders`): every pending request is replaced, `Daily`/`Weekly` become repeating `UNCalendarNotificationTrigger`s, `Once` a single one, capped at 64. Categories `YesNo` (Yes, No, Later) and `Numerical` (Enter as a text field, Later) carry the core's labels; Later opens the app (the snooze picker is an in-app dialog). Responses become `NotificationEvent`s; a repeating reminder's day is the delivery's local date; text typed into Enter is `EnterValue` (the core parses it as the number popup does), and Enter with nothing typed opens the app at the popup. Permission is requested with the first scheduled reminder.
- **Platform:** the document picker (`fileImporter`; the pick is copied to `<cache>/Import/` and sent as `ImportEvent.filePicked`), the share sheet (which also offers Save to Files), open URL, a toast, confetti (skipped with Reduce Motion), a haptic tick, the app's notification settings.
- **Public backup folder** (Settings → "Select public backup folder"): a second `fileImporter` for `.folder` answers `PickFolder` with a bookmark of the folder (base64, the token; iOS bookmarks of picker URLs carry their security scope) and its name (the label); `BookmarkFolders` resolves it and holds access while a request runs. `ListFolder`, `WriteToFolder` and `DeleteFromFolder` are `HabitsKit.BackupFolder` (`FileManager`, on a serial queue), answered with a `PlatformResult`. A stale bookmark still resolves; picking the folder again replaces it. Files in iCloud Drive that aren't downloaded list as `.…icloud` placeholders, so they don't count towards the 5 kept.
- **Widgets:** each `WidgetData` is written as bincode to `<App Group>/Widgets/<id>.bin` (`WidgetStore`), stale files are removed, then `WidgetCenter.reloadAllTimelines()`. The App Group ID is resolved at run time (`AppGroup.current`), since free-account signers rewrite it.
- **Background:** `BGAppRefreshTask` `com.idanreed.tandem.sync`, scheduled on entering the background (15 min earliest) and after each run, sends `SyncRequested` (queued by the core until it has loaded) and completes when the round ends, or at once when the core, past `SyncStateVm.loading`, is signed out (`BackgroundSync`). Becoming active, on launch too (`onChange(of:initial: true)`), sends `Foreground` (the core syncs, replans reminders, pushes widgets, runs the automatic backup) and `SystemThemeChanged` when the system theme flipped; a significant time change sends `Foreground` too.

### Plain HTTP

A release app never sends a token or the habits in the clear; a debug app (`AppModel.debugBuild`, `#if DEBUG`, `HABITS_IOS_CONFIGURATION=debug`) may, to dev-oidc and a local habits-server. Each layer checks on its own:

- **The core** (`docs/core.md`, "Plain HTTP"): Settings → Sync server takes only `https://` in a release build, and a sync round won't POST to a stored plain-HTTP URL or refresh at a plain-HTTP token endpoint.
- **`HttpHandler` and `AuthHandler`** apply one rule, `PlainHTTP.allows(url, debugBuild:)`: https always, http only in a debug build. A refused request is an error before the transport.
- **App Transport Security:** only the debug app's Info.plist has an exception, `NSAllowsLocalNetworking` (local addresses only, never `NSAllowsArbitraryLoads`). The release `.ipa` has none: `ios-build` fails if its app or widget Info.plist mentions `NSAppTransportSecurity`, and `PackagingTests` checks the generated plists on Linux.

### Screens

Navigation follows `ViewModel.stack`: the list is the root, Detail, Settings and About are pushed; Edit and the intro are modal (an iOS adaptation of upstream's activities). A pop, a swipe-down or a Cancel sends `AppEvent.back`, which the core resolves (dialog, history editor, then screen). The widget picker is `ViewModel.widgetConfig`, not a route: a sheet over everything, whose Cancel or swipe-down sends `WidgetEvent.configureCancelled`.

| Screen | From | Notes |
|---|---|---|
| List | `ListVm` | Ring + name, one button per day (`CellVm`, drawn as resolved), newest on the right (left when `reverse_days`), a sideways drag scrolls through the 60 days. Tap and long press go to the core (`CellTapped`/`CellLongPressed` with window coordinates for confetti). Filter menu (sorts with arrows, hide archived/completed), overflow menu (night mode, reorder, settings, help, about), search (`.searchable`), selection toolbar, hint card, empty state, a sync badge. Reorder is an edit mode with drag handles (`Reorder { from, to }`). |
| Detail | `ShowHabitViewModel` | Toolbar in the habit colour with the core's menu; cards: subtitle, notes, overview ring, target, score and bars with bucket menus, calendar, streaks, frequency. Charts are SwiftUI `Canvas`/shapes from the chart view models, scrolled to the newest column. |
| History editor | `HistoryEditorViewModel` | A sheet over Detail; each day's tap/long press is sent, the core toggles or opens a popup. |
| Edit | `EditVm` | A form; text stays local until Save; resets when `form_id` changes; pickers send their `Pick…` event. |
| Settings | `SettingsVm`, `SyncVm` | Every row by key (switch, choice, action); the account section shows the sync status. Adds the placed home-screen widgets (tap: choose habits). |
| About, Intro | `AboutVm`, `IntroVm` | About: links, developers (and all contributors), translators by language. Intro pages with next/done. |
| Widget picker | `WidgetConfigVm` | Multi-select; one habit makes a single widget, several a stack. |
| Dialogs | `DialogVm` | Sheets for habit type, checkmark and number popups (notes kept on swipe-away, as upstream's dismiss), colours, frequency, options, time (12/24 h per the core), weekdays, snooze; alerts for text input (the core's validation error as the message: a refused server URL comes back as the same alert) and confirmations. |

Colours are upstream's (`ThemeColors`: light, dark and pure-black palettes and contrast levels, the widget theme), in code because xtool has no asset catalogs.

### Widgets

Interactive widgets need App Intents, which xtool can't build, so iOS widgets are **read-only**: a tap opens the app at the habit (a numerical checkmark opens that day's value popup). Without intents a WidgetKit widget also can't be configured per instance, so the extension offers **three slots of each of the six kinds** (18 gallery entries, `WidgetSlot`), each with a fixed widget id (1000 + 10 × kind + n) in the core's widget configuration. Tapping an unconfigured slot opens the app's habit picker for it (`WidgetEvent.configure`), as placing a widget does on Android; Settings lists the placed slots to reconfigure them. A slot with several habits is a stack: checkmarks as a grid (4 or 8), charts one or two at a time; each item links to its habit on medium and large widgets. The extension reads the App Group and never links Rust; widgets can't scroll, so charts show their newest columns.

## What is verified where

| | Linux, now (`swift-linux-test`) | Needs the SDK (`ios-build`) | Needs a device or a Mac |
|---|---|---|---|
| Generated types | every fixture (67) decodes, re-encodes to the same bytes and reads back as the same JSON; S2 wire bytes; every event variant | | |
| BoltFFI bindings + habits-ffi | linked on x86_64 Linux, driven end to end | aarch64-apple-ios staticlib (bundled SQLite against the iPhoneOS SDK), the hand-built xcframework | simulator slice use |
| Core, handlers | fakes: dispatch order, resolve/no-resolve, Time, Http status mapping and plain-HTTP refusal, Auth (PKCE vector, single flight, state/nonce/invalid_grant, http refusal, synchronous Store, revocation), notification plan (fixture, triggers, categories, 64 cap, responses), widget store, deep links, BackgroundSync, the backup folder's requests over a directory (list, copy, delete, failures) | | the folder picker, bookmarks and their security scope |
| Packaging | the generated Info.plists: release without an ATS exception, debug with `NSAllowsLocalNetworking` only; xtool.yml builds the generated one | the `.ipa`'s Info.plists (no ATS exception in a release build) | |
| Real core over FFI | create, toggle, popup with notes, relaunch on the same SQLite file; detail screen; reminder plan from a real habit and a Yes response; widget slot configured and its payload updated; CSV export shared; a picked backup folder receives the full backup | | |
| Sync | dev-oidc + habits-server: the sign-in server set in the core, sign-in (Auth Code + PKCE), push, second device pulls, every round refreshes and rotates, relaunch with the persisted token, sign-out wipes | | Tailscale/Authentik on the phone |
| SwiftUI app and widget | **syntax only** (the Linux build parses inactive `#if os(iOS)` code) | type-checking, linking, `.ipa` contents | rendering, gestures, notifications, Keychain, `ASWebAuthenticationSession`, BG refresh, App Group under SideStore |

## Installing

Build with `nix run .#ios-build` (after the one-time `nix run .#ios-sdk-setup`), then follow [install-ios.md](install-ios.md) (SideStore with a free Apple ID; Tandem needs 2 App IDs: app + widget extension). After installing: the intro shows on first launch; add a Tandem widget and tap it to choose its habit. That doc's "Hello from Rust: 42" check is from the S3 spike and is now the intro screen.

## Core gaps

Found while building the shell; each is worked around here.

1. ~~**Swift keywords as enum cases.**~~ Fixed (F3): the variants are `Event::ImportData` and `SettingKind::Toggle`, and the codegen binary rejects keyword names.
2. ~~**No schema output from the codegen binary.**~~ Fixed (F3): `codegen schema <file>`; the standalone `tools/schema` crate is gone. (facet_generate 0.19.1's Swift JSON plugin references a `JsonSerializer` its runtime doesn't ship, so the schema is still how fixtures reach the generated types.)
3. **BoltFFI symbol names.** `boltffi generate swift` binds to the expansion-build exports; documented above, but it means any non-BoltFFI build of the crate links no shell. Proposal: note it in `docs/core.md` ("build the staticlib with `boltffi build` or its cfg/env").
4. ~~**No auth issuer setting.**~~ Fixed (F3): debug builds have Settings → Sign-in server (`DialogEvent::AuthServerSaved`); the shell's `HABITS_OIDC_ISSUER` override is gone.
5. ~~**`SyncRequested` before the core has loaded is dropped.**~~ Fixed (F3): the core queues it, and `SyncStateVm.loading` covers "account not loaded yet"; `BackgroundSync` no longer waits a settle time.
6. ~~**Entering a value from a notification** takes two events.~~ Fixed (F3): `NotificationEvent::EnterValue { habit, date, text }`.
7. ~~**Shell-held strings.**~~ Fixed (F3): the list and selection menus, the reorder mode, About, the weekday and number dialogs and the sync status take their labels from the view models (the selection menu now says upstream's "Categorize" and "Reminder"). Still in the shell: the widget gallery names and the placed-widgets section of Settings, which belong to the slot workaround below and to the extension, which can't run the core.
8. **Widgets per instance.** The core's widget model assumes the platform assigns widget ids at placement; iOS without App Intents can't, hence slots. Nothing to change in the core until intents are available (Mac).

## Risks for the first SDK build

- The SwiftUI and WidgetKit code has never been type-checked: expect a round of compile fixes (API availability, builder type inference, `ToolbarContentBuilder` branches).
- `.systemLibrary` + `-L` linking under Swift Build for iOS (ADR 0003); fallback: the xcframework as a `.binaryTarget`.
- Bundled SQLite (the only C in the core) against `iPhoneOS27.1.sdk` with nixpkgs clang (only shown against stand-in headers in S3).
- BoltFFI's generated Swift on Darwin (global mutable vtable; fine in Swift 5 mode).
- xtool packing a widget extension that renders (xtool #313), App Groups under SideStore (SideStore #1437).
- Keychain access group and `BGTaskScheduler` registration under free-account signing (untested).
