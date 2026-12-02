# The Android shell (`shells/android`)

A Compose app that renders the core's `ViewModel` and performs its effects (PLAN §2: no behaviour in Kotlin). The core and its contract are described in `docs/core.md` and ADR 0005; the toolchain pins are in ADR 0002 and `docs/spikes/s2-android.md`.

## Layout

```
shells/android/
  settings.gradle.kts, build.gradle.kts, gradle/libs.versions.toml
  shared/                 generated code only (BoltFFI bindings, facet types, the .so's)
  charts/, widgets/       C2: the habit screen and Glance widgets (docs/android-widgets.md)
  generated/              written by every nix script (gitignored)
  out/                    android-release's signed APKs and checksums (gitignored)
  app/src/
    main/kotlin/com/idanreed/habits/
      HabitsApp.kt        the process's single Core and its effect handlers
      MainActivity.kt     the only activity: renders, and runs UI-bound effects
      core/Core.kt        the bridge: update(event), view: StateFlow<ViewModel>
      core/Effects.kt     the handler set, and UiRequests (effects that need an activity)
      effects/            Time, Http, Widgets
      auth/               Auth (AppAuth) + SessionStore (Keystore)
      notify/             Notify: alarms, notifications, ReminderReceiver, BootReceiver
      platform/           Platform: share sheet, SAF, links; SaveFileActivity;
                          BackupFolders (the public backup folder over DocumentFile)
      sync/SyncWorker.kt  WorkManager periodic sync
      ui/                 Compose screens (list, edit, settings, about, intro, dialogs, theme);
                          the habit screen is :charts' ShowHabitScreen
    debug/, release/      AuthConnections (plain HTTP allowed in debug only),
                          the debug network security config, debug/…/ParityReceiver (T5 hook)
    test/                 JVM: fixture decoding + Roborazzi screenshots (goldens in test/screenshots)
    androidTest/          instrumented tests against the real Rust core
```

## The bridge and navigation

`HabitsApp.onCreate` builds the effect handlers and one `Core` (`CoreFfi` over `habits.db`), and sends `AppEvent::Start`. Activities, receivers and workers share it; the core is never closed in production (tests call `HabitsApp.restartCore()` to simulate a relaunch). Effects arrive on Rust worker threads and are handled on the main thread; `Render` re-reads `view()` into a `StateFlow`.

Every label comes from the view model; `res/values/strings.xml` holds only platform text (the launcher label, the notification channel, accessibility labels of the toolbar chrome, and the shell's own exact-alarm and share prompts).

`ui/App.kt` draws the theme (`ViewModel.theme`: light, dark, pure black), the last route of `stack` and the open `dialog`. The detail route is `:charts`' `ShowHabitScreen` (with `history_editor` as its dialog); the dialog host comes after it, so core popups stack above the editor. `widget_config` isn't a route: `:widgets`' configure activity draws it. `HabitsApp` installs the `WidgetActionSink` (`send` → `Core.update`, `viewModel` → `Core.viewState`, Compose snapshot state) so widget taps and the configure activity reach the process's core with no activity of ours alive. System back sends `AppEvent::Back` unless `back_exits_app`. Text fields stay local until submitted (`EditEvent::Save`, popup buttons, `TextConfirmed`); local form state resets when `EditVm.form_id` changes. `ProcessLifecycleOwner` sends `AppEvent::Foreground` on each start, and configuration changes send `SystemThemeChanged`.

## Drawing like upstream's views

The T5 review (`docs/parity-review.md`) measured where Compose and upstream's Android views part ways. The shell copies the views' arithmetic:

| Upstream | Here |
|---|---|
| `TextView` reads `android:textSize` (XML, styles, text appearances) with `getDimensionPixelSize`, so text is drawn at whole pixels: 14 sp is 37 px at 420 dpi, not 36.75. Width and line height follow (51 px lines, not 49). | `fontSize = 14.sp.wholePx` (`ui/theme`), and `:charts`' `ViewText` rounds the same way. Text a view paints on a canvas with `getDimension` (list cells, the header, charts, widgets) keeps the exact size. |
| TextViews have no tracking. | The theme's typography sets `letterSpacing = 0`; Material 3's styles add up to 0.5 sp. Only MDC buttons track (0.0892857 em, the edit SAVE). |
| The list views size themselves in code with `dp(x).toInt()`, truncating (3 dp is 7 px). | `3.dp.truncated` (`ui/common`). |
| `Gravity.CENTER*` halves leftover space with integer division. | `GravityCenterVertically`, `GravityCenter` (`ui/theme`). |
| AppCompat's toolbar: a 56 dp navigation button, the title at 72 dp (16 dp without a button), action items at their drawable's size and tint with 12 dp either side (min 48 dp), a 40 dp overflow button. | `Toolbar`, `ToolbarIcon`, `ToolbarOverflow` (`ui/common`); `:charts` has its own for the habit screen. |
| `LinearLayout` never lets negative margins shrink it: the edit form's boxes are 7 px taller than their label and field. | `FormBox` (`ui/edit`) lays out as that LinearLayout. |

## Effect handlers

| Effect | Handler | What it does |
|---|---|---|
| `Render` | `Core` | Re-reads the view model. |
| `Time` | `TimeEffects` | `Now`: wall clock and `TimeZone.getOffset(now)`. `After`: a main-thread delay, never cancelled. |
| `Http` | `HttpEffects` | OkHttp, no redirects. Every response, any status, is `HttpResult::Ok`; only transport failures are `Err` (`Timeout`, `Io`, `Url`). |
| `Auth` | `AuthEffects` | `Load`/`Store`/`SignOut` on `SessionStore`: the bincode `AuthSession` AES-GCM-encrypted with a non-exportable Android Keystore key, written with `commit()` so a rotated refresh token is durable first. `SignIn`: AppAuth discovery, Authorization Code + PKCE in a Custom Tab (launched by the activity), token exchange; `token_endpoint` from discovery, `username`/`email` from the ID token's `preferred_username`/`email`. Refresh is the core's own HTTP. |
| `Notify` | `NotifyEffects` | `Schedule`: cancels the previous alarms (their URIs are kept in prefs, so this works across process restarts) and sets one `setExactAndAllowWhileIdle` alarm per fire, at the fire's local date and time in the current zone, resolved per docs/core.md "Time zones and DST" (`NotifyEffects.fireInstant`: a spring-forward gap time fires when the gap ends, a repeated fall-back time at its first occurrence, a past instant is dropped, never fired late). Without exact-alarm access (API 31–32) it falls back to inexact alarms and asks once. `Show`/`Cancel`: channel `REMINDERS`, actions from the notification VM. |
| `Platform` | `PlatformEffects` | `PickFile`: SAF open document; the activity copies the document to `cacheDir` and sends `ImportEvent::FilePicked`. `ShareFile`: the share sheet through `FileProvider`, plus a "Save to device" chooser action (SAF create document, API 34+). `OpenUrl`, `ShowMessage` (snackbar), `Confetti` (konfetti, upstream's party; skipped when the animator scale is 0), `Haptic`, `OpenNotificationSettings`. The public backup folder's four requests are answered: `PickFolder` opens `ACTION_OPEN_DOCUMENT_TREE` with upstream's flags, takes a persistable read/write grant on the tree (and releases earlier ones) and answers with the tree URI (upstream's `publicBackupFolder` value) and upstream's `fullPathFor` path as the label; `ListFolder`, `WriteToFolder` and `DeleteFromFolder` run on one background thread over `DocumentFile` (`fromTreeUri`, or `fromFile` for a `file:` token, as upstream) and answer `Failed` on a revoked grant or a missing folder, which the core turns into a backup in the app's own directory. |
| `Widgets` | `WidgetEffects` | `WidgetDataStore.putAll` (`:widgets`): stores each placed widget's view and redraws it. |

Effects that need an activity go through `UiRequests` (a buffered channel the activity collects while started), so a request made during recreation isn't lost.

### Reminders and notification actions

- An alarm fires `ReminderReceiver` (`REMINDER_DUE`), which sends `NotificationEvent::ReminderDue`; the core decides and sends `Notify::Show`. Receivers use `goAsync()` and keep the process alive until the core has loaded.
- Notification buttons: Yes / No / dismiss go to `ReminderReceiver` → `NotificationEvent::{Yes, No, Dismissed}`. Enter, Later (snooze) and a tap open `MainActivity` directly (no trampoline) → `Enter`, `Snooze`, `Opened`. Enter opens the number popup, as upstream does, rather than an inline `RemoteInput` (`EnterValue` is for iOS's text-input action).
- `BootReceiver`: `BOOT_COMPLETED` and `MY_PACKAGE_REPLACED` only keep the process alive until the core's startup schedule is applied. Time, time-zone and exact-alarm permission changes send `Foreground`, which replans.

### Sync

The core syncs on start, foreground, after edits and every 15 minutes while running. `SyncWorker` (WorkManager, 15 min, network required) wakes a backgrounded app: it sends `AppEvent::SyncRequested` at once (the core queues it until it has loaded), waits while `SyncVm.state` is `LOADING`, and if signed in waits for the round to end.

## Permissions

| Permission | Why |
|---|---|
| `INTERNET`, `ACCESS_NETWORK_STATE` | Sync and sign-in. |
| `POST_NOTIFICATIONS` | Reminders. Asked at runtime (API 33+) once a reminder is scheduled, like upstream's `ListHabitsActivity.onResume`. |
| `USE_EXACT_ALARM` (33+), `SCHEDULE_EXACT_ALARM` (max SDK 32) | Exact reminder times. On 31–32 the user can revoke it; the app then explains and opens the system screen. |
| `RECEIVE_BOOT_COMPLETED` | Replan after a reboot. |
| `VIBRATE` | Haptic feedback on toggles. |

Release builds allow HTTPS only. Debug builds allow cleartext to `127.0.0.1`, `10.0.2.2` and `localhost` (dev-oidc and the dev server), and AppAuth's plain-HTTP connection builder and issuer check bypass (`src/debug/.../AuthConnections.kt`, docs/dev-oidc.md). The issuer and client id are the core's: a debug build (`PlatformInfo.debugBuild = BuildConfig.DEBUG`) has Settings → Sign-in server. Tests pick the dev-oidc user and the browser through `AuthEffects.testBrowser` (`login_hint`, browser package), which throws in release builds.

## Running things

```sh
nix run .#android-build                 # .so + bindings + assembleDebug
nix run .#android-release               # signed release APK → shells/android/out/ (see "Releases")
nix run .#android-emulator              # boot AVD tandem-api37_0 on 5580 (-- stop); HABITS_EMULATOR_PORT=… for another
nix run .#android-test-e2e              # T3: dev-oidc + habits-server, connectedDebugAndroidTest, server check
nix run .#android-screenshots           # verify goldens (or: record | compare)
nix run .#verify                        # T2: flake check + verifyRoborazziDebug + assembleDebug (+ other tracks)
nix run .#verify-e2e                    # T3
nix develop .#android                   # gradle, adb, emulator, cargo, boltffi
```

Emulator instances run `-read-only`, so several tracks can share the AVD on different ports. The e2e script reuses a running emulator on its port and stops only one it started. Extra arguments go to Gradle (e.g. `-Pandroid.testInstrumentationRunnerArguments.class=com.idanreed.habits.ListFlowsTest`); a filtered run skips the server check.

**Several checkouts.** Builds stay in each checkout (cargo's `target/`, `shells/android/**/build`); the Gradle home, `ANDROID_USER_HOME` and the AVD under `~/.cache/habits-clone/` are shared, which is safe. A running emulator, its `adb reverse` ports and the backend ports 10411/10410 are not: `android-test-e2e` takes `~/.cache/habits-clone/e2e-<emulator port>.lock` for the whole run (`flock`; another checkout's run waits, up to `HABITS_E2E_LOCK_TIMEOUT` seconds, default 3600), refuses to start when a backend port already answers, and writes its dev-oidc and server logs to `~/.cache/habits-clone/e2e/<checkout>/` (`<checkout>`: the first 12 hex digits of the SHA-256 of the checkout's path). Two checkouts can also run at once on different `HABITS_EMULATOR_PORT`s with different `HABITS_E2E_OIDC_PORT` / `HABITS_E2E_SERVER_PORT`.

## Releases

`nix run .#android-release` (in `nix/android.nix`) does the following:

1. It builds the Rust `.so` for arm64-v8a and x86_64 with cargo's release profile (`boltffi pack android --release`), then runs `gradle assembleRelease`, signed with the release key. Extra arguments go to Gradle.
2. It copies the APK to `shells/android/out/tandem-<versionName>.apk` (gitignored) and writes `tandem-<versionName>.sha256` beside it.
3. It runs `apksigner verify --print-certs` and fails unless the signer is the release certificate below. It also fails if the APK is debuggable.
4. It prints the file's size and SHA-256.

`versionName` and `versionCode` live in `app/build.gradle.kts` (currently `0.1.0` and `1`). Bump both for every release, because Android refuses an update with a lower `versionCode`. Tag the release `v<versionName>`, so Obtainium's version check matches the installed app.

The APK carries only arm64-v8a and x86_64 (`ndk.abiFilters`), the ABIs `libhabits_ffi.so` is built for. Without the filter, a dependency's 32-bit `.so` would let a 32-bit device install an app that can't load the core.

R8 is off (`isMinifyEnabled = false`), so v0.1.0 is about 45 MB, mostly unshrunk dex. Turning R8 on needs keep rules first, for the BoltFFI JNI bindings (the native methods, and the classes the Rust side looks up by name) and for the generated types. It then needs a T3 run against the minified build.

### The keystore

| | |
|---|---|
| Keystore | `~/.config/habits-clone/release.jks` (PKCS12, RSA 4096, alias `tandem`, `CN=Tandem, O=idanreed`, valid until 2056-12-01) |
| Passwords | `~/.config/habits-clone/release.properties`, with `storeFile`, `storePassword`, `keyAlias` and `keyPassword` |
| Permissions | The directory is mode 700 and both files are 600. Neither is in the repo. |
| Another location | Set `TANDEM_RELEASE_PROPERTIES` to another properties file. A relative `storeFile` is resolved against the properties file's directory. |

Without the properties file or the keystore, packaging a release fails with `Release signing: …` (the `checkReleaseSigning` task). It never falls back to the debug key. Debug builds, release compiles, lint and unit tests don't need the file.

> **Back up both files**, somewhere other than this machine. Android installs an update only when it's signed by the same key as the installed app. If the keystore is lost, users must uninstall to update, which loses their data unless they've exported a backup first.

Certificate fingerprint (public, and `nix/android.nix` pins it):

```
SHA-256: BA:74:8B:E9:05:92:07:0A:C3:FB:5E:2D:B2:3B:20:9A:0C:93:8D:C0:B4:5D:A7:65:46:D3:12:BC:FC:00:2E:78
SHA-1:   7A:B9:BB:44:78:EE:42:1B:39:78:38:97:87:8D:10:F7:10:7F:96:9C
```

To check an APK by hand, run `$ANDROID_HOME/build-tools/37.0.0/apksigner verify --print-certs tandem-<version>.apk` in `nix develop .#android`.

### Distribution (Obtainium)

The APK and its `.sha256` are attached to the GitHub release of the `v<version>` tag in `IdanReed/habits`. Publishing needs the user's approval (CLAUDE.md). On the phone, in Obtainium:

1. Add an app with the source URL `https://github.com/IdanReed/habits`. The source type is GitHub, which uses releases.
2. Under "Filter APKs by regular expression", enter `tandem-.*\.apk`.
3. On the first install, compare the APK's signing certificate with the fingerprint above. You can use `apksigner` on the downloaded file, or an app such as AppVerifier. From then on, Android itself refuses any update signed by a different key.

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
  - `BackupFolderTest`: Settings → "Select public backup folder" through the real DocumentsUI picker (UI Automator: "Use this folder", "Allow"; `PlatformEffects.testInitialFolder` opens it in `Download/TandemBackupTest`), then the persisted grant, the label, upstream's newest-five pruning and today's backup on a resume (seven old backups seeded through the shell with `touch -t`, their ages checked), and "Export full backup" landing in the folder. Coming back from the picker would start a second, unordered resume backup, so the test turns `HabitsApp.foregroundOnStart` (debug-only) off and sends the one resume itself, then waits for that backup to finish (today's file in the folder, its cache copy deleted).
  - `ReminderTest`: exact alarms at 8:00 for the next week, each held by AlarmManager; a fired alarm posts the notification; "Yes" marks the day and clears it; "Later" opens the snooze picker.
  - `SignInSyncTest`: Settings → server URL → sign-in server (dev-oidc's issuer) → Sign in. The browser leg runs in `TestBrowserActivity`, a test-APK browser in Java that GETs the authorize URL and forwards the redirect; dev-oidc's `login_hint` answers at once. The test then creates a habit and waits for the synced status, and the e2e script checks the server holds the habit for alice. It is skipped outside `android-test-e2e`, which passes `devOidcIssuer` and `syncServer`.

## Parity shots (T5)

`nix run .#parity-shots-ours` (in `nix/android.nix`) builds the debug APK, boots the parity AVD (`parity-api37`, port 5590) if it isn't up, and runs `tools/parity/parity.py capture --app ours` into `~/.cache/habits-clone/parity/ours/`, with the same screen ids and manifest format as upstream's set; `nix run .#parity-report` then pairs them. `PARITY_KEEP_EMULATOR=1` leaves an emulator it booted running; `--only REGEX` limits the screens.

The `Ours` adapter drives a debug-only hook, `ParityReceiver` (not exported; the harness's adbd is root):

- **Dataset**: `parity.db` is copied into the app with run-as, then imported through the app's own Loop `.db` import (`ImportEvent::FilePicked`, as the file picker does).
- **State**: per screen, the app is force-stopped, the hook closes the core, writes every `screens.json` state key into the store's `prefs` table (upstream's key names and string values) and starts a fresh core on them.
- **Navigation**: the core's events (open a habit, select + edit, create, settings, about); the intro is a first run (`pref_first_run=true`).
- **Elements**: test tags are resource ids (`testTagsAsResourceId` at the root); `detail.scroll` and `card.<name>` come from `:charts`.
