# The Android shell (`shells/android`)

A Compose app that renders the core's `ViewModel` and performs its effects (PLAN §2: no behaviour in Kotlin). The core and its contract are described in `docs/core.md` and ADR 0005; the toolchain pins are in ADR 0002 and `docs/spikes/s2-android.md`.

## Layout

```
shells/android/
  settings.gradle.kts, build.gradle.kts, gradle/libs.versions.toml
  shared/                 generated code only (BoltFFI bindings, facet types, the .so's)
  generated/              written by every nix script (gitignored)
  app/src/
    main/kotlin/com/idanreed/habits/
      HabitsApp.kt        the process's single Core and its effect handlers
      MainActivity.kt     the only activity: renders, and runs UI-bound effects
      core/Core.kt        the bridge: update(event), view: StateFlow<ViewModel>
      core/Effects.kt     the handler set, and UiRequests (effects that need an activity)
      effects/            Time, Http
      auth/               Auth (AppAuth) + SessionStore (Keystore)
      notify/             Notify: alarms, notifications, ReminderReceiver, BootReceiver
      platform/           Platform: share sheet, SAF, links; SaveFileActivity
      widgets/            Widgets: the sink C2's :widgets replaces
      sync/SyncWorker.kt  WorkManager periodic sync
      ui/                 Compose screens (list, edit, settings, about, intro, dialogs,
                          theme, show/Placeholder.kt until C2's :charts)
    debug/, release/      AuthConnections (plain HTTP allowed in debug only),
                          the debug network security config
    test/                 JVM: fixture decoding + Roborazzi screenshots (goldens in test/screenshots)
    androidTest/          instrumented tests against the real Rust core
```

## The bridge and navigation

`HabitsApp.onCreate` builds the effect handlers and one `Core` (`CoreFfi` over `habits.db`), and sends `AppEvent::Start`. Activities, receivers and workers share it; the core is never closed in production (tests call `HabitsApp.restartCore()` to simulate a relaunch). Effects arrive on Rust worker threads and are handled on the main thread; `Render` re-reads `view()` into a `StateFlow`.

`ui/App.kt` draws the theme (`ViewModel.theme`: light, dark, pure black), the last route of `stack` and the open `dialog`. System back sends `AppEvent::Back` unless `back_exits_app`. Text fields stay local until submitted (`EditEvent::Save`, popup buttons, `TextConfirmed`); local form state resets when `EditVm.form_id` changes. `ProcessLifecycleOwner` sends `AppEvent::Foreground` on each start, and configuration changes send `SystemThemeChanged`.

## Effect handlers

| Effect | Handler | What it does |
|---|---|---|
| `Render` | `Core` | Re-reads the view model. |
| `Time` | `TimeEffects` | `Now`: wall clock and `TimeZone.getOffset(now)`. `After`: a main-thread delay, never cancelled. |
| `Http` | `HttpEffects` | OkHttp, no redirects. Every response, any status, is `HttpResult::Ok`; only transport failures are `Err` (`Timeout`, `Io`, `Url`). |
| `Auth` | `AuthEffects` | `Load`/`Store`/`SignOut` on `SessionStore`: the bincode `AuthSession` AES-GCM-encrypted with a non-exportable Android Keystore key, written with `commit()` so a rotated refresh token is durable first. `SignIn`: AppAuth discovery, Authorization Code + PKCE in a Custom Tab (launched by the activity), token exchange; `token_endpoint` from discovery, `username`/`email` from the ID token's `preferred_username`/`email`. Refresh is the core's own HTTP. |
| `Notify` | `NotifyEffects` | `Schedule`: cancels the previous alarms (their URIs are kept in prefs, so this works across process restarts) and sets one `setExactAndAllowWhileIdle` alarm per fire, at the fire's local date and time in the current zone; past fires are skipped (upstream `IntentScheduler`). Without exact-alarm access (API 31–32) it falls back to inexact alarms and asks once. `Show`/`Cancel`: channel `REMINDERS`, actions from the notification VM. |
| `Platform` | `PlatformEffects` | `PickFile`: SAF open document; the activity copies the document to `cacheDir` and sends `ImportEvent::FilePicked`. `ShareFile`: the share sheet through `FileProvider`, plus a "Save to device" chooser action (SAF create document, API 34+). `OpenUrl`, `ShowMessage` (snackbar), `Confetti` (konfetti, upstream's party; skipped when the animator scale is 0), `Haptic`, `OpenNotificationSettings`. |
| `Widgets` | `WidgetEffects` | Keeps the latest `Update` and hands it to a `WidgetSink`. Until C2's `:widgets` lands, `InterimWidgetSink` writes each widget's bincode `WidgetData` to `files/widgets/<id>.bin`. |

Effects that need an activity go through `UiRequests` (a buffered channel the activity collects while started), so a request made during recreation isn't lost.

### Reminders and notification actions

- An alarm fires `ReminderReceiver` (`REMINDER_DUE`), which sends `NotificationEvent::ReminderDue`; the core decides and sends `Notify::Show`. Receivers use `goAsync()` and keep the process alive until the core has loaded.
- Notification buttons: Yes / No / dismiss go to `ReminderReceiver` → `NotificationEvent::{Yes, No, Dismissed}`. Enter, Later (snooze) and a tap open `MainActivity` directly (no trampoline) → `Enter`, `Snooze`, `Opened`.
- `BootReceiver`: `BOOT_COMPLETED` and `MY_PACKAGE_REPLACED` only keep the process alive until the core's startup schedule is applied. Time, time-zone and exact-alarm permission changes send `Foreground`, which replans.

### Sync

The core syncs on start, foreground, after edits and every 15 minutes while running. `SyncWorker` (WorkManager, 15 min, network required) wakes a backgrounded app: it waits for the core to load, sends `AppEvent::SyncRequested` if signed in, and waits for the round to end.

## Permissions

| Permission | Why |
|---|---|
| `INTERNET`, `ACCESS_NETWORK_STATE` | Sync and sign-in. |
| `POST_NOTIFICATIONS` | Reminders. Asked at runtime (API 33+) once a reminder is scheduled, like upstream's `ListHabitsActivity.onResume`. |
| `USE_EXACT_ALARM` (33+), `SCHEDULE_EXACT_ALARM` (max SDK 32) | Exact reminder times. On 31–32 the user can revoke it; the app then explains and opens the system screen. |
| `RECEIVE_BOOT_COMPLETED` | Replan after a reboot. |
| `VIBRATE` | Haptic feedback on toggles. |

Release builds allow HTTPS only. Debug builds allow cleartext to `127.0.0.1`, `10.0.2.2` and `localhost` (dev-oidc and the dev server), and AppAuth's plain-HTTP connection builder and issuer check bypass (`src/debug/.../AuthConnections.kt`, docs/dev-oidc.md). Tests can point sign-in elsewhere through `AuthEffects.debugOverride` (issuer, `login_hint`, browser package), which throws in release builds.

## Running things

```sh
nix run .#android-build                 # .so + bindings + assembleDebug
nix run .#android-emulator              # boot AVD habits-api37_0 on 5580 (-- stop); HABITS_EMULATOR_PORT=… for another
nix run .#android-test-e2e              # T3: dev-oidc + habits-server, connectedDebugAndroidTest, server check
nix run .#android-screenshots           # verify goldens (or: record | compare)
nix run .#verify                        # T2: flake check + verifyRoborazziDebug + assembleDebug (+ other tracks)
nix run .#verify-e2e                    # T3
nix develop .#android                   # gradle, adb, emulator, cargo, boltffi
```

Emulator instances run `-read-only`, so several tracks can share the AVD on different ports. The e2e script reuses a running emulator on its port and stops only one it started. Extra arguments go to Gradle (e.g. `-Pandroid.testInstrumentationRunnerArguments.class=com.idanreed.habits.ListFlowsTest`); a filtered run skips the server check.

## Tests

- **JVM** (`app/src/test`, part of T2):
  - `FixtureDecodeTest` decodes every `fixtures/viewmodels/*.json` into the generated Kotlin type its prefix names. `FixtureJson` is a reflective decoder for serde's conventions: snake_case, externally tagged enums, newtype variants. It fails on unknown fields and round-trips bincode.
  - `FixtureScreenshotTest` renders every `{app,list,edit,settings,dialog,intro,about}__` fixture, plus dark and pure-black variants, at 1080×1920/420 dpi (upstream's screenshot size). `TallFixtureScreenshotTest` renders Settings with each `sync__` state on a tall screen.
  - Dialogs render inline (`LocalInlineDialogs`) so a single capture holds them. Goldens live in `app/src/test/screenshots/` and change only with a viewed diff: `android-screenshots record`, then look at every changed image. (Roborazzi copies its cache, `build/intermediates/roborazzi`, back into the golden dir when the test task is up to date, so `record` clears that cache first; after removing a case by hand, clear it too.)
  - `WireFormatTest` covers the Kotlin side of the bincode wire fixtures.
- **Instrumented** (`app/src/androidTest`, T3, real Rust core on the emulator):
  - `PersistenceTest`: data survives recreation and a new core.
  - `ListFlowsTest`: both habit types; long press toggles and short press opens the popup, then the reverse with "toggle with short press"; number entry; edit and archive through the selection; drag reorder; sort, hide completed and search; a setting across a relaunch.
  - `ImportExportTest`: `.db` export written and shared; import of upstream's `fixtures/upstream/loop.db`, which Gradle copies into the test APK's assets.
  - `ReminderTest`: exact alarms at 8:00 for the next week, each held by AlarmManager; a fired alarm posts the notification; "Yes" marks the day and clears it; "Later" opens the snooze picker.
  - `SignInSyncTest`: Settings → server URL → Sign in against dev-oidc. The browser leg runs in `TestBrowserActivity`, a test-APK browser in Java that GETs the authorize URL and forwards the redirect; dev-oidc's `login_hint` answers at once. The test then creates a habit and waits for the synced status, and the e2e script checks the server holds the habit for alice. It is skipped outside `android-test-e2e`, which passes `devOidcIssuer` and `syncServer`.

## Integration points for C2

- `ui/show/Placeholder.kt` defines `ShowHabitScreen(vm, onEvent, modifier)`. Replace its import in `ui/App.kt` with `:charts`' composable and delete the placeholder. The history editor (`ViewModel.history_editor`) is drawn by C2's `HistoryEditorScreen` over the detail route.
- `WidgetEffects.sink` is a `WidgetSink` (`put(List<WidgetData>)`). Set it at startup in `HabitsApp.onCreate` to a sink that calls `WidgetDataStore.put(widgetId, payload)`. `WidgetEffects.latest` holds the last payloads for a widget provider started cold.
- Widget actions are events (`Event.Widget(...)`): C2's `WidgetActionSink` implementation in `:app` calls `app.core.update(event)`. For a cold process, use the `deliverInBackground` pattern from `ReminderReceiver`.
- `ui/widgetconfig/WidgetConfigScreen.kt` renders `WidgetConfigVm` (the `WidgetConfig` route) for a configuration activity.
- The palettes and theme colours are in `ui/theme/Theme.kt` (`Palette`, `HabitsColors`). If `:charts` needs them without depending on `:app`, they can move to a small shared module.

## Parity shots (T5)

`tools/parity/screens.json` (P1) isn't on main yet. The plan for `nix run .#parity-shots-ours`:

1. For each screen id, seed the same dataset the upstream run uses, through the app's own import (Settings → Import data with the manifest's `.db`).
2. Drive the app to the screen with the same `ListFlowsTest`-style steps.
3. Capture with UI Automator `takeScreenshot` into `<out>/<screen id>.png`.

This means one instrumented test class (`ParityShotsTest`) parameterised by the manifest, plus a nix app that runs it on the emulator and pulls the PNGs. The screen ids map onto the routes and dialogs above.
