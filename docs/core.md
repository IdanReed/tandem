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

Types come from `cargo run -p habits-ffi --features codegen --bin codegen -- <kotlin|swift> <dir>`; the BoltFFI bindings from `boltffi pack` in `crates/ffi` (S2 report).

### Effects the shell performs

| Effect | Operation | Answer with |
|---|---|---|
| `Render` | — | nothing; re-read the view |
| `Time` | `Now` | `TimeResult::Now { epoch_ms, utc_offset_ms }` (the offset at that instant) |
| | `After { millis }` | `TimeResult::Elapsed` once that much time passed. Never cancelled; the core ignores stale ones. |
| `Http` | crux_http `HttpRequest` | crux_http `HttpResult`: `Ok(response)` for any status, `Err` for transport failures |
| `Auth` | `Load` | `AuthResult::Session { session }` (the stored session or `None`) |
| | `SignIn { issuer, client_id, redirect_uri, scopes }` | Run Auth Code + PKCE (AppAuth / `ASWebAuthenticationSession`), store the tokens, answer `Session { Some(..) }`, `Cancelled` or `Failed`. Fill `token_endpoint` from discovery and `username`/`email` from the ID token. |
| | `Store { session }` | persist (Keystore / Keychain), `Done` |
| | `SignOut` | forget the tokens, `Done` |
| `Notify` | `Schedule { schedule }` | nothing. Replace every pending reminder: Android one exact alarm per `schedule.fires`, iOS the `schedule.ios.requests`. When an alarm fires, send `NotificationEvent::ReminderDue { habit, date }`. |
| | `Show { notification }` / `Cancel { habit }` | nothing; post or remove the habit's notification. Its buttons send `NotificationEvent::{Yes, No, Enter, Snooze}`, a tap `Opened`, a swipe `Dismissed`. |
| `Platform` | `PickFile` | nothing now; copy the picked file somewhere readable and send `ImportEvent::FilePicked { path }` (`None` if cancelled) |
| | `ShareFile`, `OpenUrl`, `ShowMessage`, `Confetti`, `Haptic`, `OpenNotificationSettings` | nothing; just do it. Skip confetti when the system's animator scale is 0 (upstream). |
| `Widgets` | `Update { widgets }` | nothing; redraw each placed widget from its `WidgetViewModel`. A newly placed widget sends `WidgetEvent::Configure { widget_id, kind }`; the core shows `ViewModel.widget_config`; the pick comes back as `WidgetEvent::Picked`. Taps send the `WidgetTap` event for the widget's `day`. |

`Store` and `Io` never reach the shell.

### Events

`Event` groups events per screen: `App` (start, foreground, back, system theme, sync), `List`, `Dialog` (answers to `ViewModel.dialog`), `Edit`, `Detail`, `Settings` (`Tapped { key }` for every row), `Import`, `Notification`, `Widget`, `Intro`. Dates are days since 2000-01-01, habits are uuids.

Text stays in the shell until submitted: the edit form sends every field with `EditEvent::Save`; text dialogs answer with `TextConfirmed`; the checkmark and number popups send their notes with the button (and with `Dismissed` so edited notes are kept, as upstream does). Search is the exception (`SearchChanged` per keystroke). Reset local text state whenever `EditVm.form_id` changes.

`AppEvent::Back` closes the dialog, then the history editor, the search or the selection, then the top screen. When `ViewModel.back_exits_app`, let the system handle back.

### View models

`ViewModel`: `loading`, `theme` (dark, pure black), `stack` (draw the last route), `back_exits_app`, `list`, `detail` + `history_editor` (B4), `edit`, `settings`, `intro`, `about`, `widget_config`, `dialog`, `sync`.

- **Colours** are palette indices (upstream's 20-colour palette) or `ColorVm::{Contrast40, Contrast60}`.
- **List cells** (`CellVm`) are already resolved per upstream's drawing rules: a glyph (`stroked` for YES_AUTO) or a short number, its colour, the unit under it, the notes dot. `ListVm.days` and each row's `cells` are today first, 60 of them (upstream's `MAX_CHECKMARK_COUNT`); show as many as fit, newest on the right (left when `reverse_days`), and scroll back through the rest. Category headers are rows; long-pressing one sends `CategoryLongPressed`.
- **Drag and drop** (when `can_reorder`): move rows locally, and on drop send `Reorder { from, to }` with indices into `rows`.
- **Selection** mode is on while `selection` is `Some`; its flags say which actions to show.
- **Dialogs**: `DialogVm` covers every popup and picker. `Options` dialogs answer with `OptionPicked { index }`.

### Fixtures

`fixtures/viewmodels/<prefix>__<case>.json` are serde JSON of representative view models for screenshot tests. The prefix names the type: `app__` `ViewModel`, `list__` `ListVm`, `edit__` `EditVm`, `settings__` `SettingsVm`, `dialog__` `Option<DialogVm>`, `intro__` `Option<IntroVm>`, `about__` `Option<AboutVm>`, `sync__` `SyncVm`; B4's `show__`, `widget__`, `notification__` are listed in `docs/core-views.md`. A test fails when an export is stale:

```sh
cargo insta review -p habits-core                                      # snapshots
UPDATE_VIEWMODEL_FIXTURES=1 nix develop -c cargo nextest run -p habits-core exported
```

## Behaviour notes

- **Local edits** compute their values when the event arrives (e.g. the toggle's next value), then ask `Time::Now`; the reply stamps the whole batch with one HLC tick, applies it to the replica, recomputes the touched habits, persists with `Store::ApplyLocal`, reschedules reminders, pushes widgets and arms the sync debounce. A UI change is therefore visible one shell round trip after the tap.
- **Validation**: local changes failing `Change::validate` (text over 16 kB, frequency parts over 10 000) are not saved, with "Failed to save changes."; remote changes failing `validate_shape` are dropped.
- **Today** is the local date of the last clock reading minus the midnight delay (3 h when on). It is refreshed on start, foreground, every edit and by a timer at each day boundary; a change recomputes every habit.
- **Sync** (signed in only): on start, foreground, 2 s after the last edit, every 15 min while running, on `AppEvent::SyncRequested` (manual or WorkManager / BGAppRefresh). One round at a time; a trigger during a round runs another right after. Status, pending count and "Last synced" are in `SyncVm`. Offline and server errors back off 30 s, doubling to 15 min; a 401 refreshes the token once, then signs out (data kept); a 400 is shown and not retried until the next trigger.
- **Sign-out** wipes the replica (`DeviceStore::reset`, new node id); preferences stay.
- **Preferences** are upstream's keys, stored as strings with `Store::SetPref` (`prefs::keys::ALL` are loaded at start). Snoozes and widget configuration are JSON under `pref_snoozes` and `pref_widgets`.
- **Backups**: on start and foreground, `<files>/Backups/Loop Habits Backup *.db` beyond the newest 5 are deleted and a new one is written if the newest is over a day old (upstream `AutoBackup`). "Export full backup" writes there too and shares it; CSV goes to `<files>/CSV/`.
- **Import** plans with `habits-io` against the current habits, then applies the plan as one local edit (so it syncs). Updated habits keep their position (deviation core-4).

## Tests

```sh
nix develop -c cargo nextest run -p habits-core -p habits-ffi
```

`crates/core/src/tests/harness.rs` is a fake shell: it runs every command, answers Store with an in-memory device store, Time with a fixed clock and Auth from a script, records fire-and-forget effects and parks timers, HTTP and imports for the test to resolve. `sync_test.rs` adds a fake ADR 0004 server. `crates/ffi/tests/bridge.rs` drives the real FFI against SQLite files; `crates/ffi/tests/testkit_sync.rs` syncs two cores and a testkit device through the real server (`habits-testkit`'s `TestEnv`). The Android instrumented test (`PersistenceTest`) creates habits through the UI and finds them after a relaunch.
