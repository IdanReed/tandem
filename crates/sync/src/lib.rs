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
}

/// Every change the server's log holds after `cursor` (which may include the
/// caller's own, now acknowledged, writes), and the new cursor. Receiving the
/// response means every change in the request is durable on the server.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SyncResponse {
    pub cursor: u64,
    pub changes: Vec<Change>,
}
