# ADR 0004: Sync, storage and dashboard contract (M2)

Status: accepted (2026-11-30)

## Crates
| Crate | Owner | Role |
|---|---|---|
| `habits-sync` | orchestrator (implemented) | `Hlc`/`HlcClock`, `Change`, `HabitField`, LWW `ReplicaState`, `habit_changes`, `key_between` (fractional order keys), `SyncRequest`/`SyncResponse` |
| `habits-store` | B2 | `DeviceStore` (one per app install) and `ServerStore` (users, per-user state, per-user change log). Signatures are fixed; bodies are B2's. |
| `habits-server` | B2 | axum binary: `/api/v1/sync` (bearer JWT via JWKS), `/healthz`, `healthcheck` subcommand, forward-auth `Viewer`; nests the dashboard router at `/` |
| `habits-dashboard` | B3 | `DashboardData` trait + `router(data, clock)`. Read-only, server-rendered. |
| `habits-core`, `habits-ffi` | B1 | Crux app; the FFI `EffectRouter` maps the core's Store effect onto `DeviceStore` |

## Replication model
- **State.** Every replica holds `ReplicaState`:
  - one LWW register per habit field, keyed by habit uuid;
  - one LWW register for each entry's value and one for its notes, keyed by `(habit uuid, LocalDate)`.
  - Unwritten registers hold upstream defaults at `Hlc::ZERO`.
- **Entries.** An entry exists once either of its registers has been written. Upstream stores explicit UNKNOWN rows, and so do we.
- **Ordering.** Habits are ordered by `OrderKey`, a fractional base-62 string, ties broken by uuid. `position` is derived and never replicated.
  - Reorders and appends go through `plan_move(ordered, uuid, to)`. It's normally one write. When the neighbours tie (two offline devices each created a first habit with key `"V"`), or keys exceed `MAX_KEY_LEN`, it re-keys every habit with `spread_keys`.
  - `key_between` returns `None` and never panics.
- **Deletion.** Deletion is the `Deleted(true)` tombstone register. Later edits to other fields don't resurrect the habit.
- **HLC invariant.** A node never stamps two different values for the same register with the same HLC. A local edit batch uses one `HlcClock::tick`, with at most one change per register.
- **Derived data.** Computed entries, scores and streaks are never stored or synced. Every replica recomputes them with `habits-domain`.

## Protocol: `POST /api/v1/sync`
- **Request:** `SyncRequest { api_version: 1, node, cursor, changes }`, where `changes` is the device outbox.
- **Server, in one transaction:**
  1. Merge every change into the user's state.
  2. Append the changes that **won** to the user's log, with monotonic `seq`.
  3. Return `SyncResponse { cursor: max seq, changes: log entries with seq > request.cursor }`.
- **Idempotence.** Re-sending is always safe. A 2xx response means every request change is durable, so the device acks its outbox up to the ids it sent.
- **Device, after the response:**
  - `DeviceStore::apply_remote(changes, cursor, last_hlc)`, then `ack(max sent outbox id)`.
  - The core merges the same changes into its in-memory `ReplicaState` and calls `HlcClock::observe` for each.
- **Paging.** Pull is not paged in v1, since the data is small. Push is batched by the device (`outbox(limit)`).

## Validation
- `Change::validate(now_ms)` bounds untrusted input:
  - days within 1900-01-01..=2199-12-31
  - text fields ≤ 16 KiB
  - palette 0..20
  - frequency parts 1..=10000
  - finite, non-negative target
  - reminder time
  - order keys valid
  - HLC with a node id, at most 1 day ahead of the validator, counter not exhausted
  - uuid of 1–64 characters from `[A-Za-z0-9-]`
- **The server** rejects a request containing any invalid change with 400 and applies nothing.
- **Devices** drop remote changes that fail `Change::validate_shape()` (every check except clock drift, since a device's own clock may be skewed and the server already checked drift); they log them and don't apply them.
- HLC counters saturate rather than overflow.

## Server responses (B2)
- 401 means re-authenticate (token refresh, then sign in).
- 503 means the identity provider is unreachable (JWKS fetch failed), so back off and retry.
- 400 means an invalid change. Report it in the sync status, and don't retry the same batch.
- A request cursor past the end of the log is treated as 0.
- The log keeps only the newest winning change per field, so a pull from cursor 0 returns exactly the user's state.

## Identity and auth
- **Server.** `/api/*` requires `Authorization: Bearer <JWT>` from Authentik, validated against the issuer JWKS (cached). The user key is `sub`; `upsert_user(sub, preferred_username, email)` runs on each sync.
- **Dashboard.** The dashboard routes trust Caddy forward-auth (`X-Authentik-Username`) and are only reachable through Caddy. Both users see both users' habits (PLAN §4).
- **Tests.** Hermetic tests use `crates/dev-oidc` (B2), which issues tokens and serves the JWKS.

## Device startup and offline flow (B1)
1. `Store::Load` → `DeviceSnapshot { node, last_hlc, cursor, state, outbox_len }`.
2. `HlcClock::restore(last_hlc)`; the core keeps `ReplicaState` in memory and projects it with `ReplicaState::habits()` / `entries(uuid)` → `habits_domain::recompute`.
3. **Each local edit:**
   - `tick(now)` → changes (`habit_changes`, `EntryValue`/`EntryNotes`, `OrderKey`, `Deleted`).
   - Apply them to the in-memory state.
   - `Store::ApplyLocal(changes, last_hlc)`.
   - Schedule a debounced sync.
4. **Sync** runs when signed in and online: `Store::Outbox` → Http POST → `Store::ApplyRemote` + `Store::Ack`.
   - It also runs on foreground and periodically (WorkManager / BGAppRefresh).
5. If the core's effect macro requires `Facet` on payloads, Store payloads carry serialized bytes (serde_json of `habits-sync` types) rather than adding Facet derives to domain types.
