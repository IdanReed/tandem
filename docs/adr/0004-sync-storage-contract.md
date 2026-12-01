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
  - `DeviceStore::apply_remote(changes, cursor, last_hlc)`, then `ack(max sent outbox id)`. Since Amendment 1 this is `apply_response(server_id, changes, cursor, last_hlc)`, which also checks the server's identity.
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
- A request cursor past the end of the log is treated as 0. Since Amendment 1 this also rotates the server id.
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

## Amendment 1: server identity (M4, track H1, 2026-12-01)

**Problem.** A 2xx response makes the device acknowledge its outbox, and its cursor moves past those changes. If the server database is then restored from an older backup, or replaced by an empty one, the server lacks changes that now exist only on devices, and no device sends them again. Treating a cursor past the end of the log as 0 only re-pulls what the server still has.

**Decision.** The server database has an identity, and a device that sees a new one sends its whole state again. Every change is additive: new fields are `#[serde(default)]` and omitted when empty, the stores only gain methods, and Events and ViewModels are unchanged.

- **Wire.**
  - `SyncResponse.server_id` is the database's id: 32 random hex characters.
  - `SyncRequest.server_id` is the id the device's cursor belongs to. It is empty before the first response that carried one.
  - `habits_sync::server_changed(stored, seen)` is the rule: true iff both ids are non-empty and they differ.
- **Device.** `DeviceStore::apply_response(server_id, changes, cursor, last_hlc)` replaces `apply_remote` in the device flow. In one transaction it:
  1. merges the changes, which is still safe under LWW;
  2. if the server changed, stores cursor 0 instead of the response's and queues every written register in the outbox (`enqueue_full_state`, from `ReplicaState::to_changes`);
  3. otherwise stores the cursor as before;
  4. remembers a non-empty id.

  `reset` forgets the id. The core mirrors the decision in memory: cursor 0, `outbox_len` grows by the queued count, and `sync.again` is set so another round runs right after this one, under a new round tag. That round sends everything and pulls from 0. Re-sending is idempotent (LWW), so a false alarm costs one full round and loses nothing.
- **When the id changes.** A copy of the database carries the id, so a restore needs a trigger of its own.
  1. **New database.** An id is created with the schema; migration v2 gives existing databases one.
  2. **Start after a crash or a restore.** `ServerStore::begin_serving()` runs when the server starts and `end_serving()` after a clean shutdown. A file still marked as served at start was not shut down cleanly, or is a copy of a running database (the nightly backup is taken online). Either way it gets a new id.
  3. **Cursor past the end of the log.** A request whose cursor is past the end of the user's log proves the log went back. The log's end is taken *before* the request's own pushes, which can otherwise hide the gap. The id is rotated in the same transaction, unless the request named another id: that device already knows, and skipping the rotation spares the others a second re-send. The server serves such a request from 0.
  4. **By hand.** `habits-server rotate-server-id` rotates the id. It is a step of the restore runbook (`docs/deploy.md`).

  Case 3 alone misses one ordering: after an offline copy is restored, other devices can push enough to carry the log past a stale cursor before that device syncs. Case 2 covers online backups, and case 4 covers every other copy.
- **Tests.**
  - The convergence proptest has a variant with server snapshots, restores and replacements and no sign-outs, so every write stays on its device. After a final round, every write must be on the server and on every device.
  - Testkit scenarios cover an online backup restored, an empty replacement, an offline copy caught by the cursor, and the ordering only a manual rotation catches.
  - Store, core and FFI unit tests cover the rest.

**Rejected.**
- **A new id at every start.** It would make every restart, deploy and reboot send every device's whole state.
- **Per-node watermarks on the server**, kept in reserve. The server would record the newest HLC it accepted from each node and return the caller's. A device whose acknowledged writes are newer would know the server lost them. That catches every restore with no trigger, but costs a server table, a response field and a per-device acknowledged high-water mark. Triggers 2–4 already cover the restore paths in `docs/deploy.md`.
