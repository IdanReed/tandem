# habits-server

The sync server and the home of the read-only dashboard (PLAN.md §2–§4, ADR 0004). One binary, `habits-server`, built by `nix/server.nix` and shipped as a shell-less OCI image.

| Crate | Role |
|---|---|
| `habits-store` | SQLite persistence: `DeviceStore` (one per app install) and `ServerStore` (users, per-user state, per-user change log) |
| `habits-server` | axum app: `/api/v1/sync`, `/healthz`, the dashboard behind forward-auth; `healthcheck` subcommand |
| `habits-dev-oidc` | Test OIDC issuer mirroring Authentik (library + `dev-oidc` binary) |
| `habits-testkit` | Headless devices (`SimDevice`) that sync against the real server |

## Running it locally

```sh
nix run .#server-dev
```

This starts `dev-oidc` on `127.0.0.1:10311` and the server on `127.0.0.1:10310` with a temporary database, then prints a token for `alice` and ready-to-paste `curl` commands for a sync and a dashboard request. `HABITS_DEV_PORT`, `HABITS_DEV_OIDC_PORT` and `HABITS_TZ` override the defaults. Ctrl-C stops both and deletes the temp directory.

By hand, from the devshell:

```sh
cargo run -p habits-dev-oidc -- serve --key /tmp/dev-oidc.json &
HABITS_DB=/tmp/habits.db HABITS_LISTEN=127.0.0.1:10310 \
HABITS_OIDC_ISSUER=http://127.0.0.1:10311/application/o/habits/ \
HABITS_OIDC_AUDIENCE=habits cargo run -p habits-server
cargo run -p habits-dev-oidc -- mint --key /tmp/dev-oidc.json --sub alice
```

`dev-oidc keygen --out FILE --alg RS256|ES256` writes a key file; `serve` generates one if `--key` does not exist yet.

## Configuration

Everything comes from the environment. Empty values count as unset. A bad value stops the server at startup with the variable's name (exit code 2).

| Variable | Default | Meaning |
|---|---|---|
| `HABITS_OIDC_ISSUER` | **required** | Exact `iss` of accepted tokens. Authentik: `https://auth.idanreed.com/application/o/<slug>/` (trailing slash included). |
| `HABITS_OIDC_AUDIENCE` | **required** | Client id that must appear in `aud` (Authentik puts the provider's client id there). |
| `HABITS_OIDC_JWKS_URL` | discovered | JWKS location. Unset: read `jwks_uri` from `<issuer>/.well-known/openid-configuration` once (Authentik: `<issuer>jwks/`). |
| `HABITS_DB` | `/data/habits.db` | SQLite database path (created and migrated on start). |
| `HABITS_LISTEN` | `0.0.0.0:8080` | Listen address. Also where `healthcheck` probes. |
| `HABITS_TZ` | `$TZ`, then `UTC` | IANA zone whose calendar date is the dashboard's "today". The tz database is compiled in (jiff), so the image needs no tzdata. |
| `HABITS_FIRST_WEEKDAY` | `sunday` | Dashboard's first weekday: a name (`mon`, `Monday`, …) or upstream's integer, 1 = Sunday … 7 = Saturday. |
| `HABITS_FORWARD_AUTH_HEADER` | `X-Authentik-Username` | Header carrying the signed-in user on dashboard requests. |
| `HABITS_MAX_BODY_BYTES` | `8388608` (8 MiB) | Largest `/api` request body; larger is `413`. Devices batch their outbox below this. |
| `HABITS_JWT_LEEWAY_SECS` | `60` | Clock skew tolerated on `exp`/`nbf`. |
| `HABITS_JWKS_REFRESH_COOLDOWN_SECS` | `30` | Minimum time between JWKS fetch attempts caused by an unknown `kid` (or by a failed fetch). |
| `HABITS_JWKS_TTL_SECS` | `3600` | Cached keys are refetched (lazily, on the next request) after this long. |
| `RUST_LOG` | `info` | tracing filter, e.g. `habits_server=debug`. Logs go to **stderr**. |
| `HABITS_LOG_FORMAT` | `text` | `json`: one object per line, event fields flattened next to `timestamp`, `level`, `target` and `message` (for Loki and similar). |
| `HABITS_LOG_COLOR` | `auto` | ANSI colour in text logs. `auto` colours only when stderr is a terminal and `NO_COLOR` is unset or empty, so `docker logs`, CI and `2>file` get plain text. `always` and `never` override that, including `NO_COLOR`. JSON is never coloured. |

## HTTP API

### `POST /api/v1/sync`

Headers: `Authorization: Bearer <access token>`. The body is a `SyncRequest` (JSON, see `crates/sync/src/lib.rs`):

```json
{
  "api_version": 1,
  "node": 4711,
  "cursor": 0,
  "changes": [
    {"kind": "habit", "habit": "0123abcd", "field": {"field": "name", "value": "Meditate"},
     "hlc": {"wall_ms": 1796136919736, "counter": 0, "node": 4711}},
    {"kind": "entry_value", "habit": "0123abcd", "day": 9800, "value": 2,
     "hlc": {"wall_ms": 1796136919736, "counter": 1, "node": 4711}}
  ]
}
```

Order of checks: bearer token (before the body is read) → body size → `api_version` (read before the rest, so a future shape still gets a clear answer) → body shape → every change's `Change::validate(server now)` → one store transaction. The response is a `SyncResponse`: `{"cursor": <new cursor>, "changes": [...], "server_id": "<32 hex>"}` with every logged change after the request's cursor, the caller's own winning writes included. A 2xx means every change in the request is durable.

`server_id` identifies the database (see [Server identity](#server-identity)). The request may carry the `server_id` its cursor belongs to; a device leaves it out before its first response. Both fields are optional on the wire.

Errors are JSON, `{"error": <code>, "message": <text>}`:

| Status | `error` | When |
|---|---|---|
| 400 | `invalid_body` | Not JSON, missing `api_version`, or not a `SyncRequest` |
| 400 | `unsupported_api_version` | `api_version` ≠ 1 |
| 400 | `invalid_change` | Some change fails validation (`"change <i>: …"`); **nothing** is applied |
| 401 | `unauthorized` | Missing/malformed bearer, bad signature, wrong `iss`/`aud`, expired, unknown key, missing `sub`, not an access token (an ID token: no `azp`/`scope`). Has `WWW-Authenticate: Bearer …`. Re-authenticate. |
| 404 | `not_found` | Unknown `/api` route |
| 413 | — | Body over `HABITS_MAX_BODY_BYTES` |
| 500 | `internal` | Database failure (logged) |
| 503 | `auth_unavailable` | The JWKS cannot be fetched and no cached key applies. Retry later; do not sign out. |

Validation (ADR 0004 §Validation) bounds untrusted input: days 1900-01-01..=2199-12-31, text ≤ 16 KiB, palette 0..20, frequency parts 1..=10000, finite non-negative target, reminder time in range, valid order keys, HLC with a node id and at most a day ahead of the server clock, habit uuids of 1–64 `[A-Za-z0-9-]`.

### `GET /healthz`

No auth. `200 ok` when the database answers a query, `503` otherwise.

### `habits-server healthcheck [ADDR]`

Exits 0 iff `GET /healthz` returns 200. `ADDR` defaults to `HABITS_LISTEN` (a wildcard address probes loopback). The image has no shell or curl, so this is its container healthcheck (also baked into the image config).

### `habits-server rotate-server-id`

Gives the database at `HABITS_DB` a new server id and prints the old and new ones. Every device then resets its cursor and sends its whole state on its next sync. Run it after restoring the database from a copy, with the server stopped (`docs/deploy.md`, Rollback). It refuses a path with no database (exit 2) rather than creating one.

### Dashboard: `/`, `/u/{user}/h/{uuid}…`, `/static/…`

`habits_dashboard::router` (track B3, see `docs/dashboard.md`) sets no fallback and is merged at the root. Each of its routes is wrapped in forward-auth: a request without a non-blank `HABITS_FORWARD_AUTH_HEADER` gets `401`; otherwise the value is inserted as a `habits_dashboard::Viewer` request extension. The router reads data through `StoreData` (a `DashboardData` over `ServerStore`) and dates through a `ClockFn` in `HABITS_TZ`.

**Unknown paths** outside `/api` and `/healthz` go through the same forward-auth, because the layer covers the router's fallback too. Without the header they get `401`, like a dashboard page, so an anonymous request learns nothing about which paths exist. With the header they get a plain `404`. This is deliberate: auth comes first. Unknown paths under `/api` are the JSON `404` above, since the bearer token is checked per route.

## Auth model

- **API: bearer JWTs from Authentik.** Authentik signs access tokens with the provider's certificate key: `RS256` for RSA (its default self-signed certificate) or `ES256`/`ES384` for EC. The server accepts exactly `RS256/384/512` and `ES256/384`, and the token's `alg` must match the published key's type (and `alg`, when the JWK has one). `none`, HMAC and keys of other types are rejected, which rules out algorithm confusion. Required claims: `exp`, `iss` (exact match), `aud` (contains the client id; a string or an array), `sub` (non-empty), `azp` (equal to the client id) and `scope` (any value); `nbf` is honoured if present.
- **Only access tokens.** Authentik's token response also carries an ID token, signed with the same key for the same `iss` and `aud`, so signature and audience checks alone would accept it as a bearer token. In Authentik 2026.8 (`authentik/providers/oauth2/id_token.py`, `IDToken.to_access_token`), every grant's access token gets `azp`, `uid` and `scope`; ID tokens get none of them.
  - **What doesn't work:** the header can't tell them apart (`typ` is `JWT` on both, the same `kid`). `nonce` and `c_hash` are copied into access tokens too.
  - **What the server requires:** `azp` and `scope`, which are standard access-token claims. It does not require Authentik's own `uid`.
  - **The limit:** a custom Authentik scope mapping that emitted `azp` or `scope` would put them in ID tokens as well. None of the default mappings does, and the blueprint adds none.
- **Identity** is `sub`. On every sync the server upserts the user with `preferred_username` (falling back to `sub`) and `email` (or empty), so renames in Authentik show up on the next sync.
- **JWKS cache.** Keys are fetched on first use and kept for `HABITS_JWKS_TTL_SECS`. A token whose `kid` is not cached triggers one refetch, at most once per `HABITS_JWKS_REFRESH_COOLDOWN_SECS` (random kids cannot hammer Authentik); a key rotation in Authentik is therefore picked up on the first token that uses it. If a refetch fails, cached keys keep verifying tokens; a token with no usable key gets `503` until Authentik is back.
- **Dashboard: forward-auth.** Caddy's `forward_auth` (BBS `import protected`) asks Authentik, then sets `X-Authentik-Username`. The server trusts that header on non-`/api` routes, so **it must only be reachable through Caddy**, which must overwrite (or strip) any client-supplied copy. The server listens on `127.0.0.1` on the host. Both users see both users' habits (PLAN §4). The header grants nothing on `/api`, and a bearer token grants nothing on the dashboard.
- **Tests** use `habits-dev-oidc`, which mirrors Authentik's layout (`/application/o/<slug>/.well-known/openid-configuration`, `/application/o/<slug>/jwks/`), keys (`RS256` by default, `ES256` optional, hex `kid`s, `use: sig`) and access-token claims (`iss`, `sub`, `aud`, `exp`, `iat`, `auth_time`, `acr`, `amr`, `sid`, `email`, `email_verified`, `name`, `given_name`, `preferred_username`, `nickname`, `groups`, `azp`, `uid`, `scope`).

## Storage

Both databases are SQLite (rusqlite, bundled) in WAL mode, versioned with `PRAGMA user_version` (migrations in `crates/store/src/schema.rs`, one transaction each) and told apart by `PRAGMA application_id` (`HBDV` device, `HBSV` server). Opening the wrong kind of file, a foreign SQLite file (e.g. a Loop backup) or a newer schema is an error, never a silent migration.

**Registers.** Every LWW register is stored with its HLC as three integer columns (`wall`, `counter`, `node`; the `u64` node is bit-cast to `i64`). Merging compares HLCs in Rust with `Hlc`'s ordering, under the exact rule of `Lww::set` (strictly newer wins), so loading the tables into a fresh `ReplicaState` gives the same state as applying the changes in memory.

| Table | Device | Server | Rows |
|---|---|---|---|
| `habit_registers` | `(habit, field)` | `(user_id, habit, field)` | One per written habit register. `value` is the field's wire JSON (`"Meditate"`, `{"numerator":3,"denominator":7}`, …). |
| `entries` | `(habit, day)` | `(user_id, habit, day)` | One per entry. `value` + HLC and `notes` + HLC; an unwritten register holds its default (`UNKNOWN` / `""`) at HLC 0. |
| `meta` | single row | single row | Device: `node`, clock (`hlc_wall`, `hlc_counter`), `cursor`, `server_id` (of the cursor's server, `''` before the first). Server: `server_id`, `serving` (set while a server process has the file open) |
| `outbox` | `id AUTOINCREMENT`, `change` JSON | — | Unacknowledged local writes, verbatim and in order |
| `prefs` | `key → value` | — | Device-local preferences (never synced) |
| `users` | — | `id`, `sub UNIQUE`, `username`, `email`, `seq` | `seq` is the user's last log sequence number |
| `changes` | — | `(user_id, seq)`, unique `(user_id, habit, register)` | The user's change log |

**Device semantics.**
- The node id is random on first open (non-zero, below 2⁶³ so it survives signed 64-bit integers on the shells).
- `apply_local` merges and appends to the outbox in one transaction.
- Outbox ids are never reused, even after `reset`, so a stale or repeated `ack` cannot drop an unsent write.
- `apply_remote` merges and stores the cursor as given (it may move back if the server was restored).
- `apply_response(server_id, …)` is `apply_remote` plus the identity check: if `server_id` differs from a non-empty stored id, the cursor becomes 0 and the whole state is queued in the outbox (`enqueue_full_state`), in the same transaction. A non-empty id is remembered.
- The stored clock only moves forward and always carries the device's node, and `load()` never returns a clock behind any stored HLC, so a restored `HlcClock` never re-issues a stamp.
- `reset` wipes registers, outbox, cursor and server id, keeps prefs and the clock's time, and issues a new node id.
- Commits use `synchronous=NORMAL`: they survive an app crash; power loss can lose the last commit.

**Server semantics.**
- `sync` is one `IMMEDIATE` transaction: merge every change, append only the winners to the log with the next `seq`, then return everything after the request's cursor.
- The log is **compacted**: appending a register's new value deletes its older log row, so the log holds the latest winning change per register, each at the `seq` it was appended with. Pulling after any cursor still yields the newest value of every register changed since, and a full pull (cursor 0) is exactly the user's state.
- The request's cursor counts from 0 when it is beyond the log's end before this request's pushes (a restored database), or when the request names another `server_id`. A cursor beyond the end also rotates the server id, unless the request named another one.
- Commits use `synchronous=FULL`, because a 2xx promises durability.
- `ServerStore` is one connection behind a `Mutex`: calls are serialized, which is plenty for two users. Handlers run store calls on `spawn_blocking`; the dashboard's reads take the same lock briefly.

### Server identity

ADR 0004 Amendment 1. A restored or replaced database lacks writes the devices already had acknowledged, and no device would send them again. So the database has a random id, sent in every response. A device that sees a different id from the one its cursor belongs to resets its cursor to 0 and sends its whole state; LWW makes that harmless when nothing was lost. The id changes:

- **New database.** It gets an id with its schema.
- **At start, after a crash or a restore.** `begin_serving` marks the file when the server starts, and a clean shutdown (SIGTERM, SIGINT) clears the mark. A file still marked at start was not shut down cleanly, or is a copy of a running database (the nightly online backup), so it gets a new id. The log says `database was not shut down cleanly or is a restored copy: new server id`.
- **On a cursor past the end of the log.** A cursor beyond the user's log proves the log went back.
- **By hand.** `habits-server rotate-server-id` covers a copy taken while the server was stopped, which the other triggers can miss.

## Image

`nix build .#server-image` produces `ghcr.io/idanreed/habits-server:0.1.0`, a `dockerTools.buildLayeredImage` tarball (about 22 MB compressed, 58 MB unpacked: the binary, glibc, libgcc). There is no shell.

- Entrypoint `habits-server`, user `1000:1000`, workdir and volume `/data` (owned by 1000), `/tmp` 1777, port `8080/tcp`.
- Env `HABITS_DB=/data/habits.db`, `HABITS_LISTEN=0.0.0.0:8080`; set `HABITS_OIDC_ISSUER`, `HABITS_OIDC_AUDIENCE`, `HABITS_TZ` in compose.
- Image healthcheck: `habits-server healthcheck` every 30 s.
- TLS roots for fetching the JWKS are compiled in (rustls + webpki roots), so no CA bundle is needed.
- `checks.server-image` builds it in T1. `checks.server-smoke` runs the release binaries in the build sandbox: dev-oidc issues a token, the server accepts a sync, the dashboard and API reject unauthenticated requests, and `healthcheck` passes.

## Tests

| Where | What |
|---|---|
| `crates/store/tests/{device,server}.rs` | Persistence and reopen, WAL, migrations and schema guards, outbox/ack, cursor, prefs, reset, LWW, compaction, idempotent re-push, rollback on invalid input, thread sharing; server identity: ids per database, `begin_serving` after a crash or for an online copy, rotation on a cursor past the log, `apply_response` and `enqueue_full_state` |
| `crates/store/tests/convergence.rs` | Multi-replica simulation (proptest): 2–4 devices (real files on tmpfs, skewed and jumping clocks), random creates, edits, toggles, notes, `plan_move` reorders, archives, deletes, restarts and re-logins; syncs with lost requests, lost responses and small batches. After a final round, server = every device in memory = every device on disk = a full pull = the union of all writes. A second property adds server backups, restores and empty replacements (no sign-outs, so every write survives on its device). Also scripted runs, including two offline devices' first habits reordered after sync, and acknowledged edits surviving a restore. |
| `crates/store/tests/isolation.rs` | Two accounts with colliding habit uuids: no response ever carries the other account's writes, and each state is exactly its own writes |
| `crates/sync/tests/*` | `ReplicaState` commutativity, associativity, idempotence under permutation and duplication; tombstones under concurrent edits; HLC monotonicity; `key_between` and `plan_move` order properties; exact JSON round-trips |
| `crates/server/tests/api.rs` | In-process server + dev-oidc over HTTP (and the real dashboard): valid, malformed, forged (`none`, HS256 confusion, foreign key, tampered payload), wrong-audience, wrong-issuer, expired and not-yet-valid tokens; JWKS discovery, refetch on unknown `kid`, rate limiting, stale keys through an outage, 503 with no keys; 413, wrong `api_version`, `invalid_change` cases; isolation; forward-auth; synced habits rendered on the dashboard |
| `crates/testkit/tests/scenarios.rs` | `SimDevice`s over HTTP: two users with two devices each, offline edits, LWW under clock skew, delete racing an edit, reorder racing a reorder, lost response and retry, a late device, rejected tokens; the server database restored from an online backup, replaced by an empty one, restored from an offline copy, and the ordering only `rotate-server-id` catches (`TestEnv::snapshot_server`, `swap_server`) |

Proptests run 256 cases by default. The M2 gate uses 10 000:

```sh
PROPTEST_CASES=10000 cargo nextest run --cargo-profile release -p habits-sync -p habits-store
```

The simulation writes its databases under `/dev/shm` when it exists, because fsync on a real disk would dominate the run.

## For device code (B1)

`habits_testkit::SimDevice::round_trip` is the reference device flow:
1. `outbox(batch)`, then POST with the stored `server_id`.
2. On 2xx:
   - `observe` every received HLC and apply the changes in memory;
   - call `apply_response(server_id, changes, cursor, clock.last())`, then `ack(last sent id)`;
   - if it reports `server_changed`, use cursor 0 and sync again, since the outbox now holds the whole state.
3. On anything else: keep the outbox and retry later (401: refresh the token; 503: just retry).

`habits_testkit::post_sync` and `TestEnv` can drive a Crux-core device the same way.
