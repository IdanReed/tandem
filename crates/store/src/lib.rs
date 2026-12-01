//! SQLite persistence for sync replicas (PLAN.md §3, ADR 0004).
//!
//! **M2 contract.** Signatures are fixed by the orchestrator; bodies are
//! implemented by track B2. B1 calls [`DeviceStore`] from the FFI
//! `EffectRouter`; the server wraps [`ServerStore`].

use std::path::Path;

pub use habits_sync::{Change, Hlc, ReplicaState, SyncRequest, SyncResponse};

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Sqlite(#[from] rusqlite::Error),
    #[error("invalid stored data: {0}")]
    Invalid(String),
}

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
    #[allow(dead_code)]
    conn: rusqlite::Connection,
}

impl DeviceStore {
    pub fn open(path: &Path) -> Result<Self> {
        let _ = path;
        todo!("B2")
    }

    pub fn open_in_memory() -> Result<Self> {
        todo!("B2")
    }

    pub fn load(&self) -> Result<DeviceSnapshot> {
        todo!("B2")
    }

    /// Persists local writes (LWW-merged into the state tables) and appends
    /// them to the outbox, in one transaction.
    pub fn apply_local(&mut self, changes: &[Change], last_hlc: Hlc) -> Result<()> {
        let _ = (changes, last_hlc);
        todo!("B2")
    }

    /// Oldest unacknowledged local writes, with their outbox ids.
    pub fn outbox(&self, limit: usize) -> Result<Vec<(i64, Change)>> {
        let _ = limit;
        todo!("B2")
    }

    /// Drops outbox rows with `id <= up_to` (the server has them).
    pub fn ack(&mut self, up_to: i64) -> Result<()> {
        let _ = up_to;
        todo!("B2")
    }

    /// Persists changes received from the server (LWW-merged) and the new
    /// cursor, in one transaction.
    pub fn apply_remote(&mut self, changes: &[Change], cursor: u64, last_hlc: Hlc) -> Result<()> {
        let _ = (changes, cursor, last_hlc);
        todo!("B2")
    }

    /// Device-local preference (never synced).
    pub fn pref(&self, key: &str) -> Result<Option<String>> {
        let _ = key;
        todo!("B2")
    }

    pub fn set_pref(&mut self, key: &str, value: &str) -> Result<()> {
        let _ = (key, value);
        todo!("B2")
    }

    /// Wipes replica state, outbox and cursor and issues a new node id (sign
    /// out / switch account). Prefs are kept.
    pub fn reset(&mut self) -> Result<()> {
        todo!("B2")
    }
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
pub struct ServerStore {
    #[allow(dead_code)]
    conn: std::sync::Mutex<rusqlite::Connection>,
}

impl ServerStore {
    pub fn open(path: &Path) -> Result<Self> {
        let _ = path;
        todo!("B2")
    }

    pub fn open_in_memory() -> Result<Self> {
        todo!("B2")
    }

    /// Creates the user on first sight of `sub`; refreshes username/email.
    pub fn upsert_user(&self, sub: &str, username: &str, email: &str) -> Result<User> {
        let _ = (sub, username, email);
        todo!("B2")
    }

    pub fn users(&self) -> Result<Vec<User>> {
        todo!("B2")
    }

    /// Merges `req.changes` into the user's state, appends the ones that won to
    /// the user's log, and returns every logged change after `req.cursor`
    /// plus the new cursor — all in one transaction.
    pub fn sync(&self, user_id: i64, req: &SyncRequest) -> Result<SyncResponse> {
        let _ = (user_id, req);
        todo!("B2")
    }

    pub fn load_state(&self, user_id: i64) -> Result<ReplicaState> {
        let _ = user_id;
        todo!("B2")
    }
}
