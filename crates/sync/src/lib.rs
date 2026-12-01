//! Offline-first replication (PLAN.md §3, ADR 0004).
//!
//! Every replica (device or server) holds a [`ReplicaState`]: one LWW register
//! per habit field and per entry field, each stamped with an [`Hlc`]. Replicas
//! exchange [`Change`]s; applying the same set of changes in any order, any
//! number of times, yields the same state.
//!
//! Invariant callers must keep: a node never stamps two *different* values for
//! the same register with the same `Hlc` (use [`HlcClock::tick`] once per
//! local edit batch, and at most one change per register per batch).

mod hlc;
mod order_key;
mod state;
mod validate;

pub use hlc::{Hlc, HlcClock};
pub use order_key::{MAX_KEY_LEN, is_valid_key, key_between, plan_move, spread_keys};
pub use state::{EntryRecord, HabitRecord, Lww, ReplicaState, habit_changes};
pub use validate::{
    InvalidChange, MAX_CLOCK_DRIFT_MS, MAX_FREQUENCY_PART, MAX_TEXT_LEN, MAX_UUID_LEN,
};

use habits_domain::{Frequency, HabitType, LocalDate, PaletteColor, Reminder, TargetType};
use serde::{Deserialize, Serialize};
// Linked only to switch on its `float_roundtrip` feature for every user of
// the wire types (see Cargo.toml).
use serde_json as _;

/// Habit identity: upstream's `uuid` (32 hex chars), stable across replicas.
pub type HabitUuid = String;

/// One replicated write.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Change {
    Habit {
        habit: HabitUuid,
        field: HabitField,
        hlc: Hlc,
    },
    EntryValue {
        habit: HabitUuid,
        day: LocalDate,
        value: i32,
        hlc: Hlc,
    },
    EntryNotes {
        habit: HabitUuid,
        day: LocalDate,
        notes: String,
        hlc: Hlc,
    },
}

impl Change {
    pub fn hlc(&self) -> Hlc {
        match self {
            Change::Habit { hlc, .. }
            | Change::EntryValue { hlc, .. }
            | Change::EntryNotes { hlc, .. } => *hlc,
        }
    }

    pub fn habit(&self) -> &str {
        match self {
            Change::Habit { habit, .. }
            | Change::EntryValue { habit, .. }
            | Change::EntryNotes { habit, .. } => habit,
        }
    }
}

/// A habit field with its new value. `OrderKey` replaces upstream's integer
/// `position` (see [`key_between`]); `Deleted` is a tombstone register.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "field", content = "value", rename_all = "snake_case")]
pub enum HabitField {
    Name(String),
    Question(String),
    Description(String),
    Category(String),
    Color(PaletteColor),
    Frequency(Frequency),
    HabitType(HabitType),
    TargetType(TargetType),
    TargetValue(f64),
    Unit(String),
    Archived(bool),
    Reminder(Option<Reminder>),
    OrderKey(String),
    Deleted(bool),
}

/// Wire version of `/api/v1/sync`.
pub const API_VERSION: u32 = 1;

/// `POST /api/v1/sync` body. `cursor` is the last `SyncResponse::cursor` this
/// device stored (0 initially); `changes` are its unacknowledged local writes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SyncRequest {
    pub api_version: u32,
    pub node: u64,
    pub cursor: u64,
    pub changes: Vec<Change>,
    /// The `SyncResponse::server_id` that `cursor` belongs to (empty before
    /// the first response that carried one). The server uses it to tell a
    /// device that already knows it is talking to another database from one
    /// whose cursor proves this database went backwards (ADR 0004 amendment).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub server_id: String,
}

/// Every change the server's log holds after `cursor` (which may include the
/// caller's own, now acknowledged, writes), and the new cursor. Receiving the
/// response means every change in the request is durable on the server.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SyncResponse {
    pub cursor: u64,
    pub changes: Vec<Change>,
    /// The server database's identity. It changes when the database is
    /// replaced or restored from a copy, and then the device's cursor and its
    /// acknowledged outbox no longer describe what the server holds: see
    /// [`server_changed`]. Empty from a server that predates it.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub server_id: String,
}

/// Whether a response stamped `seen` comes from a different server database
/// than the one the device last synced with (`stored`), so the device must
/// distrust the response's cursor, reset its cursor to 0 and send its whole
/// state again (ADR 0004 amendment). Never true before the device has stored
/// an id, nor for a response without one.
pub fn server_changed(stored: &str, seen: &str) -> bool {
    !stored.is_empty() && !seen.is_empty() && stored != seen
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn server_changed_needs_two_different_known_ids() {
        assert!(!server_changed("", ""));
        assert!(!server_changed("", "a"), "first contact adopts the id");
        assert!(!server_changed("a", ""), "an older server sends none");
        assert!(!server_changed("a", "a"));
        assert!(server_changed("a", "b"));
    }

    #[test]
    fn server_id_is_optional_on_the_wire() {
        // Bodies from before the field existed still decode…
        let req: SyncRequest =
            serde_json::from_str(r#"{"api_version":1,"node":7,"cursor":3,"changes":[]}"#).unwrap();
        assert_eq!(req.server_id, "");
        let resp: SyncResponse = serde_json::from_str(r#"{"cursor":3,"changes":[]}"#).unwrap();
        assert_eq!(resp.server_id, "");
        // …and an empty id is left out, so those bodies are unchanged.
        assert_eq!(
            serde_json::to_string(&req).unwrap(),
            r#"{"api_version":1,"node":7,"cursor":3,"changes":[]}"#
        );
        let resp = SyncResponse {
            server_id: "ab12".into(),
            ..resp
        };
        assert_eq!(
            serde_json::to_string(&resp).unwrap(),
            r#"{"cursor":3,"changes":[],"server_id":"ab12"}"#
        );
    }
}
