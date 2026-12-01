//! SQLite persistence for sync replicas (PLAN.md §3, ADR 0004).
//!
//! **M2 contract.** Signatures are fixed by the orchestrator; bodies are
//! implemented by track B2. B1 calls [`DeviceStore`] from the FFI
//! `EffectRouter`; the server wraps [`ServerStore`].
//!
//! Storage model (see `docs/server.md` for the full schema):
//! - one `habit_registers` row per written habit register, value as JSON;
//! - one `entries` row per (habit, day) holding both entry registers;
//! - every register carries its HLC; merging is LWW with the exact rule of
//!   [`habits_sync::Lww::set`], so loading the tables into a fresh
//!   [`ReplicaState`] gives the same state as applying the changes in memory.
//!
//! Both kinds of database run in WAL mode, are versioned with
//! `PRAGMA user_version`, and are told apart by `PRAGMA application_id`.

mod registers;
mod schema;

use std::path::Path;
use std::sync::{Mutex, MutexGuard, PoisonError};

use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};

pub use habits_sync::{Change, Hlc, ReplicaState, SyncRequest, SyncResponse};

use registers::Scope;
use schema::Kind;

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Sqlite(#[from] rusqlite::Error),
    #[error("invalid stored data: {0}")]
    Invalid(String),
}

/// Latest device schema version (`PRAGMA user_version`).
pub const DEVICE_SCHEMA_VERSION: i64 = schema::latest_version(Kind::Device);
/// Latest server schema version (`PRAGMA user_version`).
pub const SERVER_SCHEMA_VERSION: i64 = schema::latest_version(Kind::Server);

/// Everything a device needs at startup.
#[derive(Clone, Debug, PartialEq)]
pub struct DeviceSnapshot {
    /// Random per-install node id, generated on first open.
    pub node: u64,
    /// Last timestamp the device's HLC issued or observed.
    pub last_hlc: Hlc,
    /// Last `SyncResponse::cursor` stored (0 before the first sync).
    pub cursor: u64,
    pub state: ReplicaState,
    pub outbox_len: usize,
}

/// One app install's database: replica state, outbox, sync cursor, prefs.
pub struct DeviceStore {
    conn: rusqlite::Connection,
}

/// A fresh random node id: non-zero and below 2^63, so it survives an `i64`
/// round trip through SQLite and signed 64-bit integers on the shells.
fn new_node_id(avoid: u64) -> Result<u64> {
    loop {
        let n = getrandom::u64().map_err(|e| Error::Invalid(format!("no OS randomness: {e}")))?
            & (i64::MAX as u64);
        if n != 0 && n != avoid {
            return Ok(n);
        }
    }
}

/// Returns `(wall_ms, counter)` of the later of two timestamps, ignoring node.
fn later_clock(a: Hlc, b: Hlc) -> (i64, u32) {
    (a.wall_ms, a.counter).max((b.wall_ms, b.counter))
}

impl DeviceStore {
    pub fn open(path: &Path) -> Result<Self> {
        Self::init(Connection::open(path)?, true)
    }

    pub fn open_in_memory() -> Result<Self> {
        Self::init(Connection::open_in_memory()?, false)
    }

    fn init(mut conn: Connection, file: bool) -> Result<Self> {
        schema::prepare(&mut conn, Kind::Device, file)?;
        let exists: bool =
            conn.query_row("SELECT EXISTS (SELECT 1 FROM meta)", [], |r| r.get(0))?;
        if !exists {
            conn.execute(
                "INSERT INTO meta (id, node, hlc_wall, hlc_counter, cursor) VALUES (1, ?1, 0, 0, 0)",
                params![new_node_id(0)? as i64],
            )?;
        }
        Ok(DeviceStore { conn })
    }

    /// `(node, last_hlc, cursor)` from the meta row.
    fn meta(&self) -> Result<(u64, Hlc, u64)> {
        let (node, wall, counter, cursor): (i64, i64, i64, i64) = self.conn.query_row(
            "SELECT node, hlc_wall, hlc_counter, cursor FROM meta WHERE id = 1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )?;
        let hlc = registers::hlc_from_row(wall, counter, node)?;
        Ok((node as u64, hlc, cursor as u64))
    }

    /// The node id is the device's; `last_hlc` here is clamped so that it is
    /// never behind any timestamp stored in the state (a restored
    /// [`habits_sync::HlcClock`] then never re-issues an existing HLC).
    pub fn load(&self) -> Result<DeviceSnapshot> {
        let (node, stored, cursor) = self.meta()?;
        let state = registers::load_state(&self.conn, Scope::Device)?;
        let (wall_ms, counter) =
            later_clock(stored, registers::max_hlc(&self.conn, Scope::Device)?);
        let outbox_len: i64 = self
            .conn
            .query_row("SELECT count(*) FROM outbox", [], |r| r.get(0))?;
        Ok(DeviceSnapshot {
            node,
            last_hlc: Hlc {
                wall_ms,
                counter,
                node,
            },
            cursor,
            state,
            outbox_len: outbox_len as usize,
        })
    }

    /// Persists local writes (LWW-merged into the state tables) and appends
    /// them to the outbox, in one transaction.
    ///
    /// `last_hlc` is the clock's last timestamp; the stored value only moves
    /// forward and always keeps this device's node.
    pub fn apply_local(&mut self, changes: &[Change], last_hlc: Hlc) -> Result<()> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        {
            let mut insert = tx.prepare_cached("INSERT INTO outbox (change) VALUES (?1)")?;
            for change in changes {
                registers::merge(&tx, Scope::Device, change)?;
                let json =
                    serde_json::to_string(change).map_err(|e| Error::Invalid(e.to_string()))?;
                insert.execute(params![json])?;
            }
        }
        store_last_hlc(&tx, last_hlc)?;
        tx.commit()?;
        Ok(())
    }

    /// Oldest unacknowledged local writes, with their outbox ids.
    pub fn outbox(&self, limit: usize) -> Result<Vec<(i64, Change)>> {
        let limit = i64::try_from(limit).unwrap_or(i64::MAX);
        let mut stmt = self
            .conn
            .prepare_cached("SELECT id, change FROM outbox ORDER BY id LIMIT ?1")?;
        let mut rows = stmt.query(params![limit])?;
        let mut out = Vec::new();
        while let Some(r) = rows.next()? {
            let id: i64 = r.get(0)?;
            let json: String = r.get(1)?;
            let change = serde_json::from_str(&json)
                .map_err(|e| Error::Invalid(format!("outbox row {id}: {e}")))?;
            out.push((id, change));
        }
        Ok(out)
    }

    /// Drops outbox rows with `id <= up_to` (the server has them).
    ///
    /// Outbox ids are never reused (`AUTOINCREMENT`, kept across [`reset`]),
    /// so a late or repeated ack can never drop a write that was not sent.
    ///
    /// [`reset`]: DeviceStore::reset
    pub fn ack(&mut self, up_to: i64) -> Result<()> {
        self.conn
            .execute("DELETE FROM outbox WHERE id <= ?1", params![up_to])?;
        Ok(())
    }

    /// Persists changes received from the server (LWW-merged) and the new
    /// cursor, in one transaction.
    ///
    /// The cursor is stored as given (it may move backwards if the server's
    /// log was restored from a backup); `last_hlc` is handled as in
    /// [`apply_local`](DeviceStore::apply_local).
    pub fn apply_remote(&mut self, changes: &[Change], cursor: u64, last_hlc: Hlc) -> Result<()> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        for change in changes {
            registers::merge(&tx, Scope::Device, change)?;
        }
        let cursor = i64::try_from(cursor)
            .map_err(|_| Error::Invalid(format!("cursor out of range: {cursor}")))?;
        tx.execute("UPDATE meta SET cursor = ?1 WHERE id = 1", params![cursor])?;
        store_last_hlc(&tx, last_hlc)?;
        tx.commit()?;
        Ok(())
    }

    /// Device-local preference (never synced).
    pub fn pref(&self, key: &str) -> Result<Option<String>> {
        Ok(self
            .conn
            .query_row(
                "SELECT value FROM prefs WHERE key = ?1",
                params![key],
                |r| r.get(0),
            )
            .optional()?)
    }

    pub fn set_pref(&mut self, key: &str, value: &str) -> Result<()> {
        self.conn.execute(
            "INSERT INTO prefs (key, value) VALUES (?1, ?2)
             ON CONFLICT DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        Ok(())
    }

    /// Wipes replica state, outbox and cursor and issues a new node id (sign
    /// out / switch account). Prefs are kept.
    ///
    /// The clock's wall time and counter survive, re-stamped with the new node.
    pub fn reset(&mut self) -> Result<()> {
        let (old_node, _, _) = self.meta()?;
        let node = new_node_id(old_node)?;
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        tx.execute_batch(
            "DELETE FROM habit_registers;
             DELETE FROM entries;
             DELETE FROM outbox;",
        )?;
        tx.execute(
            "UPDATE meta SET node = ?1, cursor = 0 WHERE id = 1",
            params![node as i64],
        )?;
        tx.commit()?;
        Ok(())
    }
}

/// Moves the stored clock forward to `last` (wall, counter); never backwards.
fn store_last_hlc(conn: &Connection, last: Hlc) -> Result<()> {
    let (wall, counter): (i64, i64) = conn.query_row(
        "SELECT hlc_wall, hlc_counter FROM meta WHERE id = 1",
        [],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    let stored = registers::hlc_from_row(wall, counter, 0)?;
    let (wall, counter) = later_clock(stored, last);
    conn.execute(
        "UPDATE meta SET hlc_wall = ?1, hlc_counter = ?2 WHERE id = 1",
        params![wall, i64::from(counter)],
    )?;
    Ok(())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct User {
    pub id: i64,
    /// OIDC `sub`: the identity key.
    pub sub: String,
    pub username: String,
    pub email: String,
}

/// The server database: users, per-user replica state, per-user change log.
/// Safe to share across request handlers.
///
/// One connection behind a mutex: every call holds the lock for its whole
/// transaction, so calls are serialized. That is plenty for two users; async
/// callers should run calls on a blocking thread (`spawn_blocking`).
///
/// The change log is *compacted*: it keeps only the newest winning change per
/// register, each under the `seq` it was appended with. A client that pulls
/// everything after its cursor still receives the latest value of every
/// register that changed since, and a full pull (cursor 0) is exactly the
/// user's state.
pub struct ServerStore {
    conn: std::sync::Mutex<rusqlite::Connection>,
}

impl ServerStore {
    pub fn open(path: &Path) -> Result<Self> {
        Self::init(Connection::open(path)?, true)
    }

    pub fn open_in_memory() -> Result<Self> {
        Self::init(Connection::open_in_memory()?, false)
    }

    fn init(mut conn: Connection, file: bool) -> Result<Self> {
        schema::prepare(&mut conn, Kind::Server, file)?;
        Ok(ServerStore {
            conn: Mutex::new(conn),
        })
    }

    /// A panic while the lock was held rolled its transaction back (dropping a
    /// `Transaction` rolls back), so a poisoned connection is still usable.
    fn conn(&self) -> MutexGuard<'_, Connection> {
        self.conn.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Creates the user on first sight of `sub`; refreshes username/email.
    pub fn upsert_user(&self, sub: &str, username: &str, email: &str) -> Result<User> {
        let conn = self.conn();
        let existing = conn
            .query_row(
                "SELECT id, username, email FROM users WHERE sub = ?1",
                params![sub],
                |r| {
                    Ok((
                        r.get::<_, i64>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                    ))
                },
            )
            .optional()?;
        let id = match existing {
            Some((id, u, e)) if u == username && e == email => id,
            _ => conn.query_row(
                "INSERT INTO users (sub, username, email) VALUES (?1, ?2, ?3)
                 ON CONFLICT (sub) DO UPDATE SET username = excluded.username, email = excluded.email
                 RETURNING id",
                params![sub, username, email],
                |r| r.get(0),
            )?,
        };
        Ok(User {
            id,
            sub: sub.to_owned(),
            username: username.to_owned(),
            email: email.to_owned(),
        })
    }

    pub fn users(&self) -> Result<Vec<User>> {
        let conn = self.conn();
        let mut stmt = conn.prepare("SELECT id, sub, username, email FROM users ORDER BY id")?;
        let users = stmt
            .query_map([], |r| {
                Ok(User {
                    id: r.get(0)?,
                    sub: r.get(1)?,
                    username: r.get(2)?,
                    email: r.get(3)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(users)
    }

    /// Merges `req.changes` into the user's state, appends the ones that won to
    /// the user's log, and returns every logged change after `req.cursor`
    /// plus the new cursor — all in one transaction.
    ///
    /// A `req.cursor` beyond the log's end (the server database was replaced
    /// or restored) is treated as 0, so the device receives everything.
    /// `req.api_version` is the HTTP layer's concern and is not checked here.
    pub fn sync(&self, user_id: i64, req: &SyncRequest) -> Result<SyncResponse> {
        let mut conn = self.conn();
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let mut seq: i64 = tx
            .query_row(
                "SELECT seq FROM users WHERE id = ?1",
                params![user_id],
                |r| r.get(0),
            )
            .optional()?
            .ok_or_else(|| Error::Invalid(format!("unknown user id {user_id}")))?;
        {
            let mut drop_old = tx.prepare_cached(
                "DELETE FROM changes WHERE user_id = ?1 AND habit = ?2 AND register = ?3",
            )?;
            let mut append = tx.prepare_cached(
                "INSERT INTO changes (user_id, seq, habit, register, change)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
            )?;
            for change in &req.changes {
                if registers::merge(&tx, Scope::User(user_id), change)? {
                    seq += 1;
                    let register = registers::register_key(change)?;
                    let json =
                        serde_json::to_string(change).map_err(|e| Error::Invalid(e.to_string()))?;
                    drop_old.execute(params![user_id, change.habit(), register])?;
                    append.execute(params![user_id, seq, change.habit(), register, json])?;
                }
            }
        }
        tx.execute(
            "UPDATE users SET seq = ?1 WHERE id = ?2",
            params![seq, user_id],
        )?;
        let from = match i64::try_from(req.cursor) {
            Ok(c) if c <= seq => c,
            _ => 0,
        };
        let changes = {
            let mut stmt = tx.prepare_cached(
                "SELECT seq, change FROM changes WHERE user_id = ?1 AND seq > ?2 ORDER BY seq",
            )?;
            let mut rows = stmt.query(params![user_id, from])?;
            let mut out = Vec::new();
            while let Some(r) = rows.next()? {
                let s: i64 = r.get(0)?;
                let json: String = r.get(1)?;
                out.push(
                    serde_json::from_str(&json)
                        .map_err(|e| Error::Invalid(format!("log seq {s}: {e}")))?,
                );
            }
            out
        };
        tx.commit()?;
        Ok(SyncResponse {
            cursor: seq as u64,
            changes,
        })
    }

    pub fn load_state(&self, user_id: i64) -> Result<ReplicaState> {
        registers::load_state(&self.conn(), Scope::User(user_id))
    }

    /// Cheap liveness probe for `/healthz`: the database answers a query.
    pub fn health_check(&self) -> Result<()> {
        self.conn()
            .query_row("SELECT 1", [], |r| r.get::<_, i64>(0))?;
        Ok(())
    }

    /// Number of rows in the user's (compacted) change log.
    pub fn log_len(&self, user_id: i64) -> Result<usize> {
        let n: i64 = self.conn().query_row(
            "SELECT count(*) FROM changes WHERE user_id = ?1",
            params![user_id],
            |r| r.get(0),
        )?;
        Ok(n as usize)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn later_clock_ignores_node() {
        let a = Hlc {
            wall_ms: 5,
            counter: 1,
            node: 9,
        };
        let b = Hlc {
            wall_ms: 5,
            counter: 2,
            node: 1,
        };
        assert_eq!(later_clock(a, b), (5, 2));
        assert_eq!(later_clock(b, a), (5, 2));
    }
}
