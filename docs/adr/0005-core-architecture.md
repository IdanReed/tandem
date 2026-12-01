# ADR 0005: Core architecture (M2, track B1)

Status: accepted (2026-11-30). Builds on ADR 0002 (pins), ADR 0004 (sync and storage contract) and the S2 report (`docs/spikes/s2-android.md`). The developer guide is `docs/core.md`.

## Context

The Crux core (`habits-core`) owns every behaviour of the app (PLAN §2): the list screen, editing, settings, import/export, reminders, widgets and sync. The shells render a `ViewModel` and perform effects. `habits-ffi` wraps the core in an `EffectRouter` and handles the Rust-side effects (storage and file formats) itself.

## Decision

### Crates and dependencies

| Crate | Depends on | Role |
|---|---|---|
| `habits-core` | `habits-domain`, `habits-sync`, `crux_core`, `crux_http`, `facet`, `serde` | Pure Crux app. No I/O, no SQLite, no clock. |
| `habits-ffi` | `habits-core`, `habits-store`, `habits-io`, `boltffi` | BoltFFI surface, `EffectRouter`, Store and Io workers. |

The core does **not** depend on `habits-store` or `habits-io`. Store and Io payloads are core-owned types (`store::Snapshot`, `io::ImportStep`) that `habits-ffi` converts to and from the contract crates. This keeps the core free of rusqlite and zip, and lets its tests run without files.

New pin: `crux_http = "=0.20.0"` (the release paired with `crux_core` 0.20.0; it pins `facet =0.46.5` itself). `crux_time` is **not** used (see Time below).

### Effects

The core's `Effect` enum uses plain `#[effect]` (no typegen): it never crosses the FFI, so its payloads need neither `Facet` nor serde. `habits-ffi` defines the shell-visible `Effect` (`#[effect(facet_typegen)]`) with only the shell-bound variants and maps each one explicitly (S2 gotcha 4). Payloads of Rust-handled effects therefore carry `habits-sync`/`habits-domain` types directly, and the ADR 0004 "serde_json bytes" fallback isn't needed.

| Effect | Handled by | Operations | Output |
|---|---|---|---|
| `Render` | shell | — | `()` |
| `Store` | **Rust** (FFI store worker → `DeviceStore`) | `Load{pref_keys}`, `ApplyLocal`, `Outbox{limit}`, `Ack`, `ApplyResponse` (was `ApplyRemote`; ADR 0004 Amendment 1), `SetPref`, `Reset{pref_keys}` | `StoreResult` |
| `Io` | **Rust** (FFI io worker → `habits-io`) | `ImportLoopDb`, `ExportLoopDb`, `ExportCsv`, `ListBackups`, `ApplyBackupPlan`, `Delete` | `IoResult` |
| `Http` | shell | `crux_http::HttpRequest` (sync POST, OIDC token refresh) | `crux_http::HttpResult` |
| `Time` | shell | `Now`, `After{millis}` | `Now{epoch_ms, utc_offset_ms}` / `Elapsed` |
| `Auth` | shell | `Load`, `SignIn{issuer, client_id, redirect_uri, scopes}`, `Store{session}`, `SignOut` | `AuthResult` |
| `Notify` | shell | `Schedule{schedule}` (B4's `ReminderSchedule`, replaces all), `Show{notification}` (B4's `ReminderNotification`), `Cancel{habit}` | `()` |
| `Platform` | shell | `PickFile`, `ShareFile`, `OpenUrl`, `ShowMessage`, `Confetti`, `Haptic`, `OpenNotificationSettings` | `()` |
| `Widgets` | shell | `Update{widgets}`: each placed widget's B4 `WidgetViewModel` | `()` |

- **Time is a core-owned two-operation effect, not `crux_time`.** `crux_time` 0.18 reports UTC only, while the core needs the local UTC offset to derive "today" (with the midnight delay) and to label times. Its cancellable timers also `select!` a shell request against a oneshot inside one task: a concurrent await, which is exactly the #577 exposure the S2 report says to avoid. Debouncing here uses generation counters instead of cancellation: every timer is a single-await request whose expiry event carries the generation it was armed with, and a stale generation is ignored.
- **`Platform` is fire-and-forget.** The file picker's result comes back as an event (`Event::Import(FilePicked{path})`), like notification and widget actions. That survives activity recreation and keeps every shell-bound request either `()` or a single reply.
- **Reminder times are local wall-clock values.** B4's schedule lists every fire in the next 7 days as a local date and time (plus an iOS plan within the 64-request limit); the shell turns them into alarms with its own time zone rules, so DST stays the platform's problem. The core replans after every change, at each new day and on start, and re-checks `reminder_decision` when an alarm fires (`NotificationEvent::ReminderDue`).

### Task discipline (Crux #577, #441)

- Every `Command` task awaits **one** request and then sends an event (`request_from_shell(..).then_send(..)`). Multi-step flows (startup, sync, import, export, backup) are chains of events through `update`, never `join`/`select` inside a task.
- Independent steps may run as separate tasks (`Command::and`); no task awaits two things.
- No shell streams, no `CommandContext` carried across commands.

### Model

```
Model
├─ lifecycle: Phase (Booting → Loading → Ready), queued events received before Ready
├─ platform: PlatformInfo (kind, dirs, system dark, 24h clock, locale first weekday)
├─ clock: last Now {epoch_ms, utc_offset_ms}, today (LocalDate, midnight delay applied)
├─ replica: ReplicaState + HlcClock + node + cursor + outbox_len      (ADR 0004)
├─ cache: live habits in manual order + per-uuid (original entries, ComputedHabit)
├─ prefs: Prefs (typed upstream preferences + ours), persisted per key via Store::SetPref
├─ nav: Vec<Route>  (List at the root; Detail, Edit, Settings, Intro pushed)
├─ list: sort order, search, selection (uuids, selection order), hint
├─ edit: Option<EditForm>, dialog: Option<Dialog>
├─ account: Option<AuthSession>, sign-in in progress
└─ sync: SyncState (in flight, generation, failures, last synced, pending, error, retry-once flag)
```

- **Local edits** are computed when the event arrives (e.g. the toggle's next value), then stamped: the core asks `Time::Now`, and on the reply it `tick`s the HLC once for the whole batch, applies the changes to `ReplicaState`, recomputes the touched habits, renders, persists with `Store::ApplyLocal`, and arms the sync debounce. One tick per batch, at most one change per register (ADR 0004 invariant); multi-step batches (imports with duplicate uuids) are folded on a working copy and diffed before stamping.
- **Derived data** (`ComputedHabit`) is recomputed only for habits a batch touched, and for all habits when `today` or the first weekday changes. It is never stored.
- **Validation**: local changes are checked with `Change::validate(now)` before they reach the outbox (the server rejects a whole request with one invalid change); remote changes with `Change::validate_shape()` (no drift check: this device's clock may be the skewed one). Invalid ones are dropped.
- **New habit uuids** are `{node:016x}{wall_ms:011x}{counter:05x}` from the batch's HLC: 32 hex chars like upstream's, unique per install without a random source in the core.
- **Order keys** come from `habits_sync::plan_move` (ADR 0004): create appends, drag reorder moves within the manual order of all habits (archived included). It is usually one write; on tied or exhausted keys it re-keys every habit, all in the same tick.

### Events

One shell-facing `Event` enum, grouped per screen, with internal events last and skipped for serde and facet (S2 gotcha 4):

`App` (start, foreground, back, system theme, background sync) · `List` · `Dialog` (answers to the open dialog) · `Edit` · `Detail` · `Settings` (every row by key, account and sync included) · `Import` · `Notification` · `Widget` · `Intro` · `Internal(Box<Internal>)`.

Text input stays in the shell until an action: the edit form sends all its fields with `Save`, dialogs send their text with their button. The core validates and parses (upstream's `toDouble`, `NumberFormat.parse`, `Integer.parseInt` semantics) and reports errors in the view model. Search is the exception, as upstream filters on every keystroke.

### View models

`ViewModel` holds the navigation stack and one view model per screen on it, plus the open dialog, the theme, and the sync status. Everything is pre-formatted: labels, numbers, dates, colours as palette indices or contrast levels, enabled/visible flags. Shell-visible types use only structs, enums, `Vec`, `Option`, strings, integers, floats and booleans (no maps, tuples or arrays), so facet's Kotlin and Swift generators handle them.

Fixtures: every screen's view model is snapshot-tested with insta and exported to `fixtures/viewmodels/<screen>__<case>.json`. A test fails when an export is stale; `UPDATE_VIEWMODEL_FIXTURES=1 cargo nextest run -p habits-core` rewrites them.

### Sync orchestration (ADR 0004 device flow)

```
trigger (debounce 2 s after an edit │ foreground │ periodic 15 min │ manual │ background)
  └─ signed in? loaded? not in flight? → token fresh? ─no→ refresh (Http) → Auth::Store
       └─ Store::Outbox{500} → Http POST /api/v1/sync (bearer)
            ├─ 2xx → merge into ReplicaState + HlcClock::observe → Store::ApplyResponse (server-id check: on a new id, re-queue full state + one more round) → Store::Ack
            │        → more outbox? loop : status = synced(now)
            ├─ 401 → refresh once → retry the same batch once → still 401: signed-out state
            ├─ 400 (invalid change) → error status, no automatic retry of that batch
            ├─ transport error / 5xx (503: IdP down) → offline/error status, backoff 30 s · 2ⁿ up to 15 min
            └─ lost response → nothing acked; the next sync re-sends (the server is idempotent)
```

Sign-out (Settings → Sign out → confirm) runs `Auth::SignOut` and `Store::Reset`, then reloads the (now empty) replica.

### FFI (`habits-ffi`)

- `CoreFfi::new(shell, db_path)`; `update`, `resolve`, `view` as in S2.
- Store worker: one thread owns the `habits_store::DeviceStore` (FIFO, flush and join on drop: the S2 pattern, as a generic `worker::Worker`). An unopenable database answers every operation with an error and the core runs unpersisted.
- Io worker: a second `Worker` runs `habits-io` (import, `.db` and CSV export, backup listing and deletes), so a slow export never blocks storage.
- Codegen registers the FFI `Effect` (Render, Http, Time, Auth, Notify, Platform, Widgets), `Event` and `ViewModel`.

## Consequences

- Shells implement Time, Http, Auth, Notify, Platform and Widgets; nothing else. M3 can start from the effect table above.
- A Crux 0.21 upgrade changes typegen (ADR 0002); the plain `#[effect]` on the core enum is unaffected.
- Detail cards, widget views, reminder schedules, notifications, the snooze picker and the widget/notification entry actions are B4's pure builders in `crates/core/src/views/` (`docs/core-views.md`); the app calls them from `view()` and `update()` and carries their view models in `ViewModel` and the `Notify`/`Widgets` effects.
- The full guide for shell authors is `docs/core.md`.
