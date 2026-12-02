# The app core (`habits-core`) and its FFI (`habits-ffi`)

The Crux app that owns every behaviour of the mobile apps: the habit list, the habit screen, editing, settings, import/export, reminders, widgets and sync. Shells render its `ViewModel` and perform its effects; they hold no logic. Architecture and the reasons behind it: `docs/adr/0005-core-architecture.md`. The detail-screen, widget and reminder view builders are B4's: `docs/core-views.md`.

```
crates/core/src/
  lib.rs           App impl: dispatch per screen, persist preference writes, render
  effects.rs       Effect enum and every operation type (the shell contract)
  event.rs         Event enum grouped per screen, PlatformInfo, internal events
  model.rs         Model: replica, cache, prefs, navigation, per-screen state
  view_model.rs    ViewModel and every screen's view model
  app.rs           startup, clock, timers, back, routing of internal events
  edits.rs         local edits → HLC-stamped changes (upstream's commands)
  sync.rs          sync rounds, token refresh, account
  io_flows.rs      import, export, auto backup
  reminders.rs     Notify scheduling and notification actions (B4 builders)
  widgets.rs       widget actions, configuration and updates (B4 builders)
  dialogs.rs       answers to the open dialog
  screens/         list, edit, settings, detail, intro (+ dialog view models)
  prefs.rs         upstream Preferences over string key-values
  hints.rs         HintList / HintPresenter
  format.rs        JVM-compatible formatting and parsing
  strings.rs       English strings under upstream's resource names
  views/           B4's pure view builders
  tests/           ported upstream tests, flows, fixtures (docs/test-port-core.md)
crates/ffi/src/
  lib.rs           CoreFfi (BoltFFI), EffectRouter, the shell-facing Effect
  worker.rs        a FIFO worker thread resolving through the router
  store.rs         Store → habits_store::DeviceStore
  io.rs            Io → habits-io
```

## For shell authors

### The bridge

`CoreFfi::new(shell, db_path)`, then send `Event::App(AppEvent::Start { platform })` once. `update(event)` and `resolve(id, output)` take bincode; `view()` returns the bincode `ViewModel`. Every effect arrives through `CruxShell.process_effects(bytes)` (a bincode `Vec<Request<Effect>>`), possibly on a Rust worker thread: hop to the UI thread. On `Render`, re-read `view()`. Close the core (`close()` in Kotlin) to finish pending writes. The Android reference is `shells/android/app/src/main/kotlin/com/idanreed/habits/core/Core.kt`.

Types come from `cargo run -p habits-ffi --features codegen --bin codegen -- <kotlin|swift> <dir>`; the BoltFFI bindings from `boltffi pack` in `crates/ffi` (S2 report). facet_generate doesn't escape Swift keywords, so no shell-visible variant or field may be named like one once camel-cased (`Import`, `Switch`, `default`, …): `codegen swift` lists any it finds and fails.

### Building the library

`boltffi pack android` builds the Android `.so` itself. Anything else that links `habits-ffi` against BoltFFI's generated bindings (the iOS staticlib, the Swift tests on Linux) must build it the way `boltffi build` does, because the bindings call the exports of BoltFFI's *binding expansion* (`boltffi_init_class_habits_ffi_core_ffi_new`), and a plain `cargo build` of the crate exports older names (`boltffi_core_ffi_new`) that link no shell:

```sh
BOLTFFI_BINDING_EXPANSION=1 \
BOLTFFI_BINDING_EXPANSION_ROOT="$PWD/crates/ffi" \
BOLTFFI_BINDING_EXPANSION_SOURCE="$PWD/crates/ffi/src/lib.rs" \
BOLTFFI_BINDING_EXPANSION_SURFACE=native \
BOLTFFI_BINDING_METADATA_FEATURES="" \
cargo rustc -p habits-ffi --lib --crate-type staticlib --target <triple> [--release] \
  -- --cfg boltffi_binding_expansion
```

Build only the staticlib: the crate's cdylib would need the target's own linker (Apple's, for iOS). `ffi_staticlib` in `nix/ios.nix` is this command.

### Effects the shell performs

| Effect | Operation | Answer with |
|---|---|---|
| `Render` | — | nothing; re-read the view |
| `Time` | `Now` | `TimeResult::Now { epoch_ms, utc_offset_ms }` (the offset at that instant) |
| | `After { millis }` | `TimeResult::Elapsed` once that much time passed. Never cancelled; the core ignores stale ones. |
| `Http` | crux_http `HttpRequest` | crux_http `HttpResult`: `Ok(response)` for any status, `Err` for transport failures. Outside a debug build, an `http://` request is `Err(Url)` and never sent (see [Plain HTTP](#plain-http)). |
| `Auth` | `Load` | `AuthResult::Session { session }` (the stored session or `None`) |
| | `SignIn { issuer, client_id, redirect_uri, scopes }` | Run Auth Code + PKCE (AppAuth / `ASWebAuthenticationSession`), store the tokens, answer `Session { Some(..) }`, `Cancelled` or `Failed`. Fill `token_endpoint` from discovery and `username`/`email` from the ID token. |
| | `Store { session }` | persist (Keystore / Keychain), `Done` |
| | `SignOut` | forget the tokens, `Done` |
| `Notify` | `Schedule { schedule }` | nothing. Replace every pending reminder: Android one exact alarm per `schedule.fires`, iOS the `schedule.ios.requests`. Fire times are local wall-clock times: resolve them as in [Time zones and DST](#time-zones-and-dst). When an alarm fires, send `NotificationEvent::ReminderDue { habit, date }`. |
| | `Show { notification }` / `Cancel { habit }` | nothing; post or remove the habit's notification. Its buttons send `NotificationEvent::{Yes, No, Enter, Snooze}`, a tap `Opened`, a swipe `Dismissed`. A value typed into the notification itself (iOS's text-input Enter) is `EnterValue { habit, date, text }`: the core saves it as the number popup's Save would (trimmed, the day's notes kept) and cancels the notification, without opening a screen. Android's Enter opens the popup, as upstream (no `RemoteInput`). |
| `Platform` | `PickFile` | nothing now; copy the picked file somewhere readable and send `ImportEvent::FilePicked { path }` (`None` if cancelled) |
| | `ShareFile`, `OpenUrl`, `ShowMessage`, `Confetti`, `Haptic`, `OpenNotificationSettings` | nothing; just do it. Skip confetti when the system's animator scale is 0 (upstream). |
| | `PickFolder` | the public backup folder: run the system folder picker and keep access across restarts (Android: `ACTION_OPEN_DOCUMENT_TREE` + `takePersistableUriPermission`; iOS: a security-scoped bookmark). `PlatformResult::Picked { folder: Some(PickedFolder { token, label }) }`, or `None` if cancelled. `token` is how you find the folder again (Android: the tree URI string, upstream's `publicBackupFolder` value; iOS: the bookmark, base64), `label` what Settings shows (upstream: the folder's path). |
| | `ListFolder { folder }` | `Files { files }`: every file's `name` and `modified_ms`, or `Failed { message }` when the folder can't be read (permission revoked, folder gone). The core filters and prunes. |
| | `WriteToFolder { folder, source_path, name, mime_type }` | copy the file at `source_path` into the folder as `name` (replace a file of that name): `Done` or `Failed`. |
| | `DeleteFromFolder { folder, names }` | delete those files (missing ones are fine): `Done` or `Failed`. |
| `Widgets` | `Update { widgets }` | nothing; redraw each placed widget from its `WidgetViewModel`. A newly placed widget sends `WidgetEvent::Configure { widget_id, kind }`; the core sets `ViewModel.widget_config` (not a route: the launcher's configure step draws it over whatever the app shows); the pick comes back as `WidgetEvent::Picked`, a cancel as `ConfigureCancelled`. Taps send the `WidgetTap` event for the widget's `day`. |

`Store` and `Io` never reach the shell. Of the `Platform` operations, only the four folder ones are answered (with a `PlatformResult`); resolving any other request is a shell bug.

### Events

`Event` groups events per screen: `App` (start, foreground, back, system theme, sync), `List`, `Dialog` (answers to `ViewModel.dialog`), `Edit`, `Detail`, `Settings` (`Tapped { key }` for every row), `ImportData` (the file picker's answer), `Notification`, `Widget`, `Intro`. Dates are days since 2000-01-01, habits are uuids.

Text stays in the shell until submitted: the edit form sends every field with `EditEvent::Save`; text dialogs answer with `TextConfirmed`; the checkmark and number popups send their notes with the button (and with `Dismissed` so edited notes are kept, as upstream does). Search is the exception (`SearchChanged` per keystroke). Reset local text state whenever `EditVm.form_id` changes.

`AppEvent::Back` closes the dialog, then the history editor, the search or the selection, then the top screen. When `ViewModel.back_exits_app`, let the system handle back.

Events beyond "a row or button was pressed":

| Event | When |
|---|---|
| `AppEvent::Foreground` | the app comes to the screen, on launch too (upstream `onResume`): refresh, reminders, widgets, a sync and the automatic backup. Queued (once) until the core has loaded |
| `AppEvent::SyncRequested` | manual or background sync; queued until the core has loaded |
| `SettingsEvent::Tapped { key }` | any settings row, including `About` (opens About) and, in debug builds, `AuthServer` |
| `DialogEvent::AuthServerSaved { issuer, client_id }` | `DialogVm::AuthServer`'s save |
| `NotificationEvent::EnterValue { habit, date, text }` | a value typed into a reminder (iOS text input) |
| `WidgetEvent::Configure` / `Picked` / `ConfigureCancelled { widget_id }` | the launcher's widget configuration (`ViewModel.widget_config`) |
| `ImportEvent::FilePicked { path }` (in `Event::ImportData`) | the file picker's answer |

### View models

`ViewModel`: `loading`, `theme` (dark, pure black), `stack` (draw the last route), `back_exits_app`, `list`, `detail` + `history_editor` (B4), `edit`, `settings`, `intro`, `about`, `widget_config`, `dialog`, `sync`.

- **Labels** are all in the view models, in upstream's English: the list toolbar's menus (`ListMenuVm`: filter, sort, search, settings, help, about, and iOS's reorder mode), the selection action mode (`SelectionVm`: edit, change color, archive, unarchive, categorize, delete, reminder), About's cards (`AboutVm`: links, developers, contributors, translators by language), the weekday dialog's OK/Cancel, the number popup's Skip, the edit form's Color, the sync status's pending count (`SyncVm.pending_label`). Shells keep only platform text: launcher and widget-gallery names, the notification channel, accessibility labels of system chrome ("More options", "Navigate up"), and their own permission and share prompts.
- **Colours** are palette indices (upstream's 20-colour palette) or `ColorVm::{Contrast40, Contrast60}`.
- **List cells** (`CellVm`) are already resolved per upstream's drawing rules: a glyph (`stroked` for YES_AUTO) or a short number, its colour, the unit under it, the notes dot. `ListVm.days` and each row's `cells` are today first, 60 of them (upstream's `MAX_CHECKMARK_COUNT`); show as many as fit, newest on the right (left when `reverse_days`), and scroll back through the rest. Category headers are rows; long-pressing one sends `CategoryLongPressed`.
- **Drag and drop** (when `can_reorder`): move rows locally, and on drop send `Reorder { from, to }` with indices into `rows`.
- **Selection** mode is on while `selection` is `Some`; its flags say which actions to show, its `*_label`s what to call them.
- **Sync**: `SyncVm.state` is `Loading` until the stored session is read, then `SignedOut`, `Idle`, `Syncing`, `Offline` or `Error`.
- **Widget configuration**: `widget_config` isn't on `stack`; the launcher's configure step (Android's activity, an iOS sheet) draws it over whatever the app shows.
- **Dialogs**: `DialogVm` covers every popup and picker. `Options` dialogs answer with `OptionPicked { index }`. `TextInput.error` is validation text to show under the field (the server URL dialog, when Save was refused: the core keeps the dialog open with the typed text).

### Fixtures

`fixtures/viewmodels/<prefix>__<case>.json` are serde JSON of representative view models for screenshot tests. The prefix names the type: `app__` `ViewModel`, `list__` `ListVm`, `edit__` `EditVm`, `settings__` `SettingsVm`, `dialog__` `Option<DialogVm>`, `intro__` `Option<IntroVm>`, `about__` `Option<AboutVm>`, `sync__` `SyncVm`; B4's `show__`, `widget__`, `notification__` are listed in `docs/core-views.md`. A test fails when an export is stale:

```sh
cargo insta review -p habits-core                                      # snapshots
UPDATE_VIEWMODEL_FIXTURES=1 nix develop -c cargo nextest run -p habits-core exported
```

## Behaviour notes

- **Local edits** compute their values when the event arrives (e.g. the toggle's next value), then ask `Time::Now`; the reply stamps the whole batch with one HLC tick, applies it to the replica, recomputes the touched habits, persists with `Store::ApplyLocal`, reschedules reminders, pushes widgets and arms the sync debounce. A UI change is therefore visible one shell round trip after the tap.
- **Validation**: local changes failing `Change::validate` (text over 16 kB, frequency parts over 10 000) are not saved, with "Failed to save changes."; remote changes failing `validate_shape` are dropped.
- **Today** is the local date of the last clock reading minus the midnight delay (3 h when on). It is refreshed on start, foreground, every edit and by a timer at each day boundary; a change recomputes every habit. See [Time zones and DST](#time-zones-and-dst).
- **Sync** (signed in only): on start, foreground, 2 s after the last edit, every 15 min while running, on `AppEvent::SyncRequested` (manual or WorkManager / BGAppRefresh). One round at a time; a trigger during a round runs another right after. A `SyncRequested` sent before the core has loaded is queued like widget and notification actions, and runs once the stored session has been read. Status, pending count and "Last synced" are in `SyncVm`; its state is `Loading` until that read, so a background task can tell "not loaded yet" (wait) from `SignedOut` (nothing to do). Offline and server errors back off 30 s, doubling to 15 min; a 401 refreshes the token once, then signs out (data kept); a 400 is shown and not retried until the next trigger.
- **Sign-out** wipes the replica (`DeviceStore::reset`, new node id); preferences stay.
- <a id="plain-http"></a>**Plain HTTP** never carries a token or the habits in a release build (`PlatformInfo::debug_build` false). Debug builds also allow `http://`, for dev-oidc and a local habits-server (`docs/dev-oidc.md`). Every layer checks:
  - **Settings → Sync server** (`SettingKey::ServerUrl`) saves only an `https://` URL with a host in a release build (`http://` too in a debug build); a blank field keeps the current one. Anything else keeps the dialog open with the typed text and `DialogVm::TextInput.error` "Must be an https:// URL" (debug: "Must be an http:// or https:// URL"), like upstream's form errors. Deviation sync-2.
  - **A sync round** refuses to POST to a stored non-https URL (one saved before this check), and a token refresh to a non-https token endpoint: nothing is sent, the round ends with `SyncVm.error` "Sync failed: the sync server must use https://" (or "the sign-in server …"), without a backoff retry; the next trigger checks again.
  - **The shells** refuse the same requests: iOS `HttpHandler` and `AuthHandler` (`PlainHTTP`), and only the debug app's Info.plist has an ATS exception (`docs/ios.md`); Android `HttpEffects` (`Err(Url)` before OkHttp) and the release network security config (`cleartextTrafficPermitted="false"`), and AppAuth's https-only defaults outside debug.
- **The sign-in server** (OIDC issuer URL and client id, `pref_auth_issuer` / `pref_auth_client_id`) defaults to Authentik's tandem application. Every `Auth::SignIn` and token refresh uses the stored values. A debug build (`PlatformInfo::debug_build`) shows it in Settings → Account (`SettingKey::AuthServer`, enabled while signed out): it opens `DialogVm::AuthServer`, answered with `DialogEvent::AuthServerSaved { issuer, client_id }` (trimmed; blank restores the default). This is PLAN §4's debug-build issuer override, which the end-to-end tests use for dev-oidc; release builds don't offer it (a debug-only row rather than an "advanced" switch: the issuer only changes for development, and release shells refuse plain-HTTP issuers anyway, see [Plain HTTP](#plain-http)).
- **Preferences** are upstream's keys, stored as strings with `Store::SetPref` (`prefs::keys::ALL` are loaded at start). Snoozes and widget configuration are JSON under `pref_snoozes` and `pref_widgets`.
- **Backups**: on each `Foreground` (upstream `AutoBackup`, from `onResume`; a start without one, such as a widget tap or a background sync, makes none), `<files>/Backups/Loop Habits Backup *.db` beyond the newest 5 are deleted, then a new one is written if the newest is over a day old. One run at a time (`Model::auto_backup_running`): a `Foreground` during a run is skipped, so a cold start makes one backup. "Export full backup" writes there too and shares it; CSV goes to `<files>/CSV/`.
- **The public backup folder** (Settings → Database → "Select public backup folder", `SettingKey::PublicBackupFolder`; upstream's `publicBackupFolder`): `Platform::PickFolder` answers with a token and a label, kept in the `publicBackupFolder` and `publicBackupFolderLabel` preferences; the row's summary is the label ("No folder selected" before). From then on automatic backups run in that folder instead (upstream `runInPublicDir`): `ListFolder`, the same plan over its `Loop Habits Backup *.db` files (`DeleteFromFolder` for the oldest beyond 5), and a new backup is written to `<cache>/Backups/`, copied in with `WriteToFolder` and deleted from the cache. "Export full backup" goes the same way and shares the cache copy (upstream shares the folder's). If the folder can't be listed or written, the backup goes to `<files>/Backups/` as without a folder (deviation core-16). As upstream, a picked folder can be replaced but not cleared.
- **Import** plans with `habits-io` against the current habits, then applies the plan as one local edit (so it syncs). Updated habits keep their position (deviation core-4).

## Time zones and DST

The core has no time zone database. Every `Time::Now` answer carries the UTC offset at that instant, and that is all it knows; `crates/core/tests/time_test.rs` drives it through travel and Chicago/London DST nights with a simulated shell.

- **Today** is upstream's `computeToday`: the date of `epoch_ms + utc_offset_ms − delay`. A missing or repeated local hour doesn't change it, and it never skips or repeats a day. Entries are keyed by that local date (PLAN §3), so two devices in different zones that check "today" near midnight write two different days.
- **Any clock reading** (start, foreground, an edit, a sync round, a fired reminder) on a new day or with a new offset than the previous one runs what the midnight timer runs: widgets are redrawn, reminders replanned and the timer re-armed for the next boundary in the current offset. Shells don't need to report time zone changes beyond answering `Now` truthfully; sending `AppEvent::Foreground` on `ACTION_TIMEZONE_CHANGED` / `NSSystemTimeZoneDidChange` just makes it immediate.
- **The midnight timer** waits for the next boundary counted in the current offset. Without the delay the boundary is midnight, and DST changes happen at or after it, so the wait is exact. With the delay the day starts at 03:00, after the usual 01:00–02:00 changes, so the timer wakes an hour early and re-arms from that reading.
- **Reminder fire times** (`FireTime { day, hour, minute }`) are local wall-clock times; the core never shifts them. The shell resolves each one in the device's zone:
  - a time that doesn't exist (in a spring-forward gap, e.g. 02:30 when 02:00 jumps to 03:00) fires at the **end of the gap**, the transition instant (03:00). Not `atZone`'s default, which adds the gap's length (03:30): a replan at 03:10 would see 02:30 as past and drop it, and the reminder would be lost;
  - a time that happens twice (in a fall-back overlap, e.g. 01:30 when 02:00 goes back to 01:00) fires at its **first** occurrence (`atZone`'s default);
  - a fire whose instant has already passed is **dropped**, never fired late. In the repeated hour a replan lists 01:30 again (the wall clock reads 01:15), and its first occurrence is an hour ago.

  So each reminder shows once, at the nearest valid instant. The core itself never lists a reminder at the current minute (upstream `getUpcomingTimeInMillis`), so the replan that follows `ReminderDue` can't re-fire it. iOS triggers match date components with the system's own rules (unverified on a device). Upstream differs in a gap and in the overlap: deviation views-10.

## Tests

```sh
nix develop -c cargo nextest run -p habits-core -p habits-ffi
```

`crates/core/src/tests/harness.rs` is a fake shell: it runs every command, answers Store with an in-memory device store, Time with a fixed clock and Auth from a script, records fire-and-forget effects and parks timers, HTTP and imports for the test to resolve. `sync_test.rs` adds a fake ADR 0004 server. `crates/ffi/tests/bridge.rs` drives the real FFI against SQLite files; `crates/ffi/tests/testkit_sync.rs` syncs two cores and a testkit device through the real server (`habits-testkit`'s `TestEnv`). The Android instrumented test (`PersistenceTest`) creates habits through the UI and finds them after a relaunch.
