//! The Rust-side handler for `habits_core::Effect::Store`: every operation
//! is the matching `habits_store::DeviceStore` call (ADR 0004 device flow).
//! It runs on the store worker, which owns the connection.

use std::{collections::BTreeMap, path::Path};

use habits_core::effects::{Snapshot, StoreOperation, StoreResult};
use habits_store::DeviceStore;

/// The device database, or why it couldn't be opened. An unusable database
/// answers every operation with `StoreResult::Error`; the core then runs
/// unpersisted.
pub struct Store {
    db: Result<DeviceStore, String>,
}

impl Store {
    /// Open (creating if needed, parent directories included) the database at
    /// `path`.
    pub fn open(path: &Path) -> Self {
        let db = (|| {
            if let Some(dir) = path.parent() {
                std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
            }
            DeviceStore::open(path).map_err(|e| e.to_string())
        })()
        .map_err(|e| format!("open {}: {e}", path.display()));
        Store { db }
    }

    /// Perform one operation.
    pub fn execute(&mut self, operation: &StoreOperation) -> StoreResult {
        let db = match &mut self.db {
            Ok(db) => db,
            Err(message) => return StoreResult::Error(message.clone()),
        };
        let result = match operation {
            StoreOperation::Load { pref_keys } => load(db, pref_keys),
            StoreOperation::ApplyLocal { changes, last_hlc } => db
                .apply_local(changes, *last_hlc)
                .map(|()| StoreResult::Done),
            StoreOperation::Outbox { limit } => db.outbox(*limit).map(StoreResult::Outbox),
            StoreOperation::Ack { up_to } => db.ack(*up_to).map(|()| StoreResult::Done),
            StoreOperation::ApplyRemote {
                changes,
                cursor,
                last_hlc,
            } => db
                .apply_remote(changes, *cursor, *last_hlc)
                .map(|()| StoreResult::Done),
            StoreOperation::ApplyResponse {
                server_id,
                changes,
                cursor,
                last_hlc,
            } => db
                .apply_response(server_id, changes, *cursor, *last_hlc)
                .map(|_| StoreResult::Done),
            StoreOperation::SetPref { key, value } => {
                db.set_pref(key, value).map(|()| StoreResult::Done)
            }
            StoreOperation::Reset { pref_keys } => db.reset().and_then(|()| load(db, pref_keys)),
        };
        result.unwrap_or_else(|e| StoreResult::Error(e.to_string()))
    }
}

fn load(db: &DeviceStore, pref_keys: &[String]) -> habits_store::Result<StoreResult> {
    let snapshot = db.load()?;
    let mut prefs = BTreeMap::new();
    for key in pref_keys {
        if let Some(value) = db.pref(key)? {
            prefs.insert(key.clone(), value);
        }
    }
    Ok(StoreResult::Loaded(Box::new(Snapshot {
        node: snapshot.node,
        last_hlc: snapshot.last_hlc,
        cursor: snapshot.cursor,
        server_id: db.server_id()?,
        state: snapshot.state,
        outbox_len: snapshot.outbox_len,
        prefs,
    })))
}

#[cfg(test)]
mod tests {
    use habits_sync::{Change, HabitField, Hlc};

    use super::*;

    fn keys() -> Vec<String> {
        vec!["pref_theme".to_owned(), "missing".to_owned()]
    }

    fn loaded(result: StoreResult) -> Snapshot {
        match result {
            StoreResult::Loaded(s) => *s,
            other => panic!("expected a snapshot, got {other:?}"),
        }
    }

    #[test]
    fn every_operation_reaches_the_device_store() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("nested/dir/habits.db");
        let mut store = Store::open(&path);
        let first = loaded(store.execute(&StoreOperation::Load { pref_keys: keys() }));
        assert_ne!(first.node, 0);
        assert!(first.prefs.is_empty());

        let hlc = Hlc {
            wall_ms: 1_000,
            counter: 0,
            node: first.node,
        };
        let change = Change::Habit {
            habit: "abc".to_owned(),
            field: HabitField::Name("Read".to_owned()),
            hlc,
        };
        assert_eq!(
            store.execute(&StoreOperation::ApplyLocal {
                changes: vec![change.clone()],
                last_hlc: hlc,
            }),
            StoreResult::Done
        );
        assert_eq!(
            store.execute(&StoreOperation::SetPref {
                key: "pref_theme".to_owned(),
                value: "1".to_owned(),
            }),
            StoreResult::Done
        );
        let StoreResult::Outbox(outbox) = store.execute(&StoreOperation::Outbox { limit: 10 })
        else {
            panic!("an outbox");
        };
        assert_eq!(outbox.len(), 1);
        assert_eq!(outbox[0].1, change);
        store.execute(&StoreOperation::Ack { up_to: outbox[0].0 });
        store.execute(&StoreOperation::ApplyRemote {
            changes: Vec::new(),
            cursor: 9,
            last_hlc: hlc,
        });
        drop(store);

        let mut reopened = Store::open(&path);
        let again = loaded(reopened.execute(&StoreOperation::Load { pref_keys: keys() }));
        assert_eq!(again.node, first.node);
        assert_eq!(again.cursor, 9);
        assert_eq!(again.outbox_len, 0);
        assert_eq!(again.state.habit("abc").unwrap().name.value, "Read");
        assert_eq!(again.prefs.get("pref_theme").map(String::as_str), Some("1"));

        // Reset: a new node, empty state, prefs kept.
        let reset = loaded(reopened.execute(&StoreOperation::Reset { pref_keys: keys() }));
        assert_ne!(reset.node, first.node);
        assert!(reset.state.habit("abc").is_none());
        assert_eq!(reset.prefs.get("pref_theme").map(String::as_str), Some("1"));
    }

    #[test]
    fn apply_response_tracks_the_server_and_requeues_for_a_new_one() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("habits.db");
        let mut store = Store::open(&path);
        let first = loaded(store.execute(&StoreOperation::Load { pref_keys: keys() }));
        assert_eq!(first.server_id, "");
        let hlc = Hlc {
            wall_ms: 1_000,
            counter: 0,
            node: first.node,
        };
        let change = Change::Habit {
            habit: "abc".to_owned(),
            field: HabitField::Name("Read".to_owned()),
            hlc,
        };
        store.execute(&StoreOperation::ApplyLocal {
            changes: vec![change.clone()],
            last_hlc: hlc,
        });
        store.execute(&StoreOperation::Ack { up_to: i64::MAX });
        let respond = |store: &mut Store, server_id: &str, cursor| {
            store.execute(&StoreOperation::ApplyResponse {
                server_id: server_id.to_owned(),
                changes: Vec::new(),
                cursor,
                last_hlc: hlc,
            })
        };
        assert_eq!(respond(&mut store, "srv-a", 4), StoreResult::Done);
        let snap = loaded(store.execute(&StoreOperation::Load { pref_keys: keys() }));
        assert_eq!((snap.server_id.as_str(), snap.cursor), ("srv-a", 4));
        assert_eq!(snap.outbox_len, 0);

        // Another server database: cursor 0, everything queued again.
        assert_eq!(respond(&mut store, "srv-b", 9), StoreResult::Done);
        drop(store);
        let mut store = Store::open(&path);
        let snap = loaded(store.execute(&StoreOperation::Load { pref_keys: keys() }));
        assert_eq!((snap.server_id.as_str(), snap.cursor), ("srv-b", 0));
        let StoreResult::Outbox(outbox) = store.execute(&StoreOperation::Outbox { limit: 10 })
        else {
            panic!("an outbox");
        };
        assert_eq!(
            outbox.into_iter().map(|(_, c)| c).collect::<Vec<_>>(),
            [change]
        );

        // Reset forgets it.
        let reset = loaded(store.execute(&StoreOperation::Reset { pref_keys: keys() }));
        assert_eq!(reset.server_id, "");
    }

    #[test]
    fn unopenable_store_answers_errors() {
        let dir = tempfile::tempdir().unwrap();
        // A directory where the database file should be.
        let mut store = Store::open(dir.path());
        assert!(matches!(
            store.execute(&StoreOperation::Load {
                pref_keys: Vec::new()
            }),
            StoreResult::Error(_)
        ));
        assert!(matches!(
            store.execute(&StoreOperation::SetPref {
                key: "k".to_owned(),
                value: "v".to_owned()
            }),
            StoreResult::Error(_)
        ));
    }
}
