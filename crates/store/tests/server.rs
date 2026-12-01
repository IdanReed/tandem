//! `ServerStore`: users, sync transaction semantics, compacted log.

use habits_domain::{Entry, Habit, LocalDate};
use habits_store::{SERVER_SCHEMA_VERSION, ServerStore, User};
use habits_sync::{API_VERSION, Change, HabitField, Hlc, ReplicaState, SyncRequest, habit_changes};
use rusqlite::Connection;

fn hlc(wall_ms: i64, node: u64) -> Hlc {
    Hlc {
        wall_ms,
        counter: 0,
        node,
    }
}

fn req(cursor: u64, changes: Vec<Change>) -> SyncRequest {
    SyncRequest {
        api_version: API_VERSION,
        node: 1,
        cursor,
        changes,
        server_id: String::new(),
    }
}

/// `req` from a device that last synced with server `id`.
fn req_from(id: &str, cursor: u64, changes: Vec<Change>) -> SyncRequest {
    SyncRequest {
        server_id: id.to_owned(),
        ..req(cursor, changes)
    }
}

fn name(habit: &str, name: &str, at: Hlc) -> Change {
    Change::Habit {
        habit: habit.into(),
        field: HabitField::Name(name.into()),
        hlc: at,
    }
}

#[test]
fn upsert_user_creates_once_and_refreshes_profile() {
    let store = ServerStore::open_in_memory().unwrap();
    let a = store.upsert_user("sub-a", "alice", "a@x").unwrap();
    let again = store.upsert_user("sub-a", "alice", "a@x").unwrap();
    assert_eq!(a, again);
    let renamed = store.upsert_user("sub-a", "alice2", "a2@x").unwrap();
    assert_eq!(renamed.id, a.id);
    let b = store.upsert_user("sub-b", "bob", "b@x").unwrap();
    assert_ne!(a.id, b.id);
    assert_eq!(
        store.users().unwrap(),
        vec![
            User {
                id: a.id,
                sub: "sub-a".into(),
                username: "alice2".into(),
                email: "a2@x".into()
            },
            b
        ]
    );
}

#[test]
fn sync_returns_own_changes_then_only_newer_ones() {
    let store = ServerStore::open_in_memory().unwrap();
    let u = store.upsert_user("s", "u", "e").unwrap();
    let mut h = Habit::new("aa");
    h.name = "Run".into();
    let changes = habit_changes(None, &h, hlc(10, 1));
    let r1 = store.sync(u.id, &req(0, changes.clone())).unwrap();
    assert_eq!(r1.cursor, changes.len() as u64);
    assert_eq!(
        r1.changes, changes,
        "the caller's own winning writes come back"
    );

    let r2 = store.sync(u.id, &req(r1.cursor, vec![])).unwrap();
    assert_eq!(r2.cursor, r1.cursor);
    assert!(r2.changes.is_empty());

    let edit = name("aa", "Run far", hlc(11, 2));
    let r3 = store
        .sync(u.id, &req(r1.cursor, vec![edit.clone()]))
        .unwrap();
    assert_eq!(r3.cursor, r1.cursor + 1);
    assert_eq!(r3.changes, vec![edit]);
}

#[test]
fn resending_is_idempotent_and_losers_are_not_logged() {
    let store = ServerStore::open_in_memory().unwrap();
    let u = store.upsert_user("s", "u", "e").unwrap();
    let batch = vec![
        name("aa", "new", hlc(20, 1)),
        name("aa", "old", hlc(10, 2)),
        Change::EntryValue {
            habit: "aa".into(),
            day: LocalDate(3),
            value: Entry::YES_MANUAL,
            hlc: hlc(20, 1),
        },
    ];
    let r1 = store.sync(u.id, &req(0, batch.clone())).unwrap();
    assert_eq!(r1.cursor, 2, "the older name lost and was not logged");
    let state = store.load_state(u.id).unwrap();

    // The response was lost; the device re-sends the same outbox.
    let r2 = store.sync(u.id, &req(0, batch.clone())).unwrap();
    assert_eq!(r2.cursor, 2, "nothing new won");
    assert_eq!(r2.changes, r1.changes);
    assert_eq!(store.load_state(u.id).unwrap(), state);
    assert_eq!(store.log_len(u.id).unwrap(), 2);
}

#[test]
fn log_is_compacted_to_the_newest_change_per_register() {
    let store = ServerStore::open_in_memory().unwrap();
    let u = store.upsert_user("s", "u", "e").unwrap();
    let r = store
        .sync(
            u.id,
            &req(
                0,
                vec![
                    name("aa", "v1", hlc(1, 1)),
                    name("aa", "v2", hlc(2, 1)),
                    name("bb", "x", hlc(1, 1)),
                    name("aa", "v3", hlc(3, 1)),
                ],
            ),
        )
        .unwrap();
    assert_eq!(r.cursor, 4, "seq counts every winning write");
    assert_eq!(
        r.changes,
        vec![name("bb", "x", hlc(1, 1)), name("aa", "v3", hlc(3, 1))]
    );
    assert_eq!(store.log_len(u.id).unwrap(), 2);

    // A device at cursor 1 (it saw v1) still gets the latest of both.
    let r = store.sync(u.id, &req(1, vec![])).unwrap();
    assert_eq!(r.changes.len(), 2);

    // A full pull is exactly the state.
    let mut rebuilt = ReplicaState::new();
    rebuilt.apply_all(&store.sync(u.id, &req(0, vec![])).unwrap().changes);
    assert_eq!(rebuilt, store.load_state(u.id).unwrap());
}

#[test]
fn cursor_beyond_the_log_means_full_resend() {
    let store = ServerStore::open_in_memory().unwrap();
    let u = store.upsert_user("s", "u", "e").unwrap();
    store
        .sync(u.id, &req(0, vec![name("aa", "x", hlc(1, 1))]))
        .unwrap();
    let r = store.sync(u.id, &req(500, vec![])).unwrap();
    assert_eq!(r.cursor, 1);
    assert_eq!(r.changes, vec![name("aa", "x", hlc(1, 1))]);
    let r = store.sync(u.id, &req(u64::MAX, vec![])).unwrap();
    assert_eq!(r.changes.len(), 1);
}

#[test]
fn unknown_user_is_an_error_and_writes_nothing() {
    let store = ServerStore::open_in_memory().unwrap();
    assert!(
        store
            .sync(42, &req(0, vec![name("aa", "x", hlc(1, 1))]))
            .is_err()
    );
    let u = store.upsert_user("s", "u", "e").unwrap();
    assert_eq!(store.load_state(u.id).unwrap(), ReplicaState::new());
}

#[test]
fn invalid_change_rolls_back_the_whole_request() {
    let store = ServerStore::open_in_memory().unwrap();
    let u = store.upsert_user("s", "u", "e").unwrap();
    let bad = Change::Habit {
        habit: "aa".into(),
        field: HabitField::TargetValue(f64::INFINITY),
        hlc: hlc(2, 1),
    };
    assert!(
        store
            .sync(u.id, &req(0, vec![name("aa", "x", hlc(1, 1)), bad]))
            .is_err()
    );
    assert_eq!(store.load_state(u.id).unwrap(), ReplicaState::new());
    assert_eq!(store.sync(u.id, &req(0, vec![])).unwrap().cursor, 0);
}

#[test]
fn zero_hlc_never_wins() {
    let store = ServerStore::open_in_memory().unwrap();
    let u = store.upsert_user("s", "u", "e").unwrap();
    let r = store
        .sync(u.id, &req(0, vec![name("aa", "x", Hlc::ZERO)]))
        .unwrap();
    assert_eq!(r.cursor, 0);
    assert_eq!(store.load_state(u.id).unwrap(), ReplicaState::new());
}

#[test]
fn file_database_persists_and_uses_wal() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("server.db");
    let store = ServerStore::open(&path).unwrap();
    let u = store.upsert_user("s", "u", "e").unwrap();
    store
        .sync(u.id, &req(0, vec![name("aa", "x", hlc(1, 1))]))
        .unwrap();
    let state = store.load_state(u.id).unwrap();
    drop(store);

    let store = ServerStore::open(&path).unwrap();
    assert_eq!(store.load_state(u.id).unwrap(), state);
    assert_eq!(store.sync(u.id, &req(0, vec![])).unwrap().cursor, 1);
    store.health_check().unwrap();
    drop(store);

    let conn = Connection::open(&path).unwrap();
    let mode: String = conn
        .query_row("PRAGMA journal_mode", [], |r| r.get(0))
        .unwrap();
    assert_eq!(mode.to_lowercase(), "wal");
    let version: i64 = conn
        .query_row("PRAGMA user_version", [], |r| r.get(0))
        .unwrap();
    assert_eq!(version, SERVER_SCHEMA_VERSION);
}

#[test]
fn store_is_shareable_across_threads() {
    let store = std::sync::Arc::new(ServerStore::open_in_memory().unwrap());
    let u = store.upsert_user("s", "u", "e").unwrap();
    let handles: Vec<_> = (0..8u64)
        .map(|t| {
            let store = store.clone();
            std::thread::spawn(move || {
                for i in 0..25i64 {
                    let c = Change::EntryValue {
                        habit: format!("h{t}"),
                        day: LocalDate(i as i32),
                        value: Entry::YES_MANUAL,
                        hlc: hlc(i + 1, t + 1),
                    };
                    store.sync(u.id, &req(0, vec![c])).unwrap();
                }
            })
        })
        .collect();
    for h in handles {
        h.join().unwrap();
    }
    let r = store.sync(u.id, &req(0, vec![])).unwrap();
    assert_eq!(r.cursor, 200);
    assert_eq!(r.changes.len(), 200);
}

// ── server identity (ADR 0004 amendment) ──

fn is_server_id(id: &str) -> bool {
    id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit())
}

#[test]
fn every_database_gets_its_own_id_and_keeps_it() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("server.db");
    let store = ServerStore::open(&path).unwrap();
    let id = store.server_id().unwrap();
    assert!(is_server_id(&id), "{id}");
    assert_ne!(
        ServerStore::open_in_memory().unwrap().server_id().unwrap(),
        id
    );
    let u = store.upsert_user("s", "u", "e").unwrap();
    let r = store
        .sync(u.id, &req(0, vec![name("aa", "x", hlc(1, 1))]))
        .unwrap();
    assert_eq!(r.server_id, id, "every response names the database");
    drop(store);
    assert_eq!(ServerStore::open(&path).unwrap().server_id().unwrap(), id);
}

#[test]
fn rotate_server_id_issues_a_new_one() {
    let store = ServerStore::open_in_memory().unwrap();
    let before = store.server_id().unwrap();
    let after = store.rotate_server_id().unwrap();
    assert!(is_server_id(&after));
    assert_ne!(after, before);
    assert_eq!(store.server_id().unwrap(), after);
}

#[test]
fn begin_serving_rotates_after_an_unclean_stop_or_for_an_online_copy() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("server.db");
    let copy = dir.path().join("backup.db");
    let store = ServerStore::open(&path).unwrap();
    let id = store.server_id().unwrap();
    assert!(!store.begin_serving().unwrap(), "a new database");
    let u = store.upsert_user("s", "u", "e").unwrap();
    store
        .sync(u.id, &req(0, vec![name("aa", "x", hlc(1, 1))]))
        .unwrap();
    // The nightly backup runs while the server is up.
    store.backup_to(&copy).unwrap();
    store.end_serving().unwrap();
    drop(store);

    // A clean restart keeps the id.
    let store = ServerStore::open(&path).unwrap();
    assert!(!store.begin_serving().unwrap());
    assert_eq!(store.server_id().unwrap(), id);
    // A crash (no end_serving) rotates it at the next start.
    drop(store);
    let store = ServerStore::open(&path).unwrap();
    assert!(store.begin_serving().unwrap());
    let after_crash = store.server_id().unwrap();
    assert_ne!(after_crash, id);
    drop(store);

    // Restoring the online backup rotates it too: the copy still says it is
    // being served, and its data is older than what devices were told.
    let restored = ServerStore::open(&copy).unwrap();
    assert_eq!(restored.server_id().unwrap(), id, "a copy carries the id");
    assert_eq!(
        restored
            .load_state(u.id)
            .unwrap()
            .habit("aa")
            .unwrap()
            .name
            .value,
        "x"
    );
    assert!(restored.begin_serving().unwrap());
    let fresh = restored.server_id().unwrap();
    assert!(is_server_id(&fresh));
    assert_ne!(fresh, id);
    assert_ne!(fresh, after_crash);
}

#[test]
fn a_cursor_past_the_log_rotates_the_id_and_counts_from_zero() {
    let dir = tempfile::tempdir().unwrap();
    let store = ServerStore::open(&dir.path().join("server.db")).unwrap();
    let id = store.server_id().unwrap();
    let u = store.upsert_user("s", "u", "e").unwrap();
    let first = vec![name("aa", "x", hlc(1, 1)), name("bb", "y", hlc(1, 1))];
    store.sync(u.id, &req_from(&id, 0, first.clone())).unwrap();
    let copy = dir.path().join("copy.db");
    store.backup_to(&copy).unwrap();
    // After the copy: a device pushes more and stores cursor 4.
    let later = vec![name("aa", "x2", hlc(2, 1)), name("cc", "z", hlc(2, 1))];
    let r = store.sync(u.id, &req_from(&id, 2, later.clone())).unwrap();
    assert_eq!((r.cursor, r.server_id.as_str()), (4, id.as_str()));
    drop(store);

    // The copy comes back (its serving mark is not consulted here). The
    // device's next request shows the log went back: it pushes one more
    // winner, so the cursor (4) is only past the log as it was before this
    // request (2), which is what counts.
    let restored = ServerStore::open(&copy).unwrap();
    let more = name("dd", "w", hlc(3, 1));
    let r = restored
        .sync(u.id, &req_from(&id, 4, vec![more.clone()]))
        .unwrap();
    assert!(is_server_id(&r.server_id));
    assert_ne!(r.server_id, id, "the device learns the database changed");
    assert_eq!(restored.server_id().unwrap(), r.server_id);
    let mut expected = first.clone();
    expected.push(more);
    assert_eq!(r.changes, expected, "everything, from cursor 0");
    assert_eq!(r.cursor, 3);

    // A device that already knows the new id is served normally…
    let new_id = r.server_id.clone();
    let r = restored.sync(u.id, &req_from(&new_id, 3, vec![])).unwrap();
    assert!(r.changes.is_empty());
    assert_eq!(r.server_id, new_id);
    // …and one still naming the old id gets everything but rotates nothing:
    // it re-sends its state on its own when it sees the new id.
    let r = restored.sync(u.id, &req_from(&id, 1, vec![])).unwrap();
    assert_eq!(r.changes.len(), 3);
    assert_eq!(r.server_id, new_id);
    let r = restored.sync(u.id, &req_from(&id, 99, vec![])).unwrap();
    assert_eq!(r.changes.len(), 3);
    assert_eq!(r.server_id, new_id, "no rotation for a foreign cursor");
    // An invalid request rotates nothing either (one transaction).
    let bad = Change::Habit {
        habit: "aa".into(),
        field: HabitField::TargetValue(f64::NAN),
        hlc: hlc(9, 1),
    };
    assert!(
        restored
            .sync(u.id, &req_from(&new_id, 99, vec![bad]))
            .is_err()
    );
    assert_eq!(restored.server_id().unwrap(), new_id);
}

#[test]
fn migrating_a_v1_database_gives_it_an_id() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("server.db");
    let store = ServerStore::open(&path).unwrap();
    let u = store.upsert_user("s", "u", "e").unwrap();
    store
        .sync(u.id, &req(0, vec![name("aa", "x", hlc(1, 1))]))
        .unwrap();
    drop(store);
    // Back to the v1 schema.
    Connection::open(&path)
        .unwrap()
        .execute_batch("DROP TABLE meta; PRAGMA user_version = 1;")
        .unwrap();
    let store = ServerStore::open(&path).unwrap();
    assert!(is_server_id(&store.server_id().unwrap()));
    assert!(
        !store.begin_serving().unwrap(),
        "a migrated file is not marked"
    );
    assert_eq!(store.sync(u.id, &req(0, vec![])).unwrap().cursor, 1);
}
