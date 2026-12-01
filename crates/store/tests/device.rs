//! `DeviceStore`: persistence, outbox, cursor, prefs, reset, migrations.

use habits_domain::{Entry, Frequency, Habit, LocalDate, PaletteColor, Reminder, WeekdayList};
use habits_store::{DEVICE_SCHEMA_VERSION, DeviceStore, Error, ServerStore};
use habits_sync::{Change, HabitField, Hlc, HlcClock, ReplicaState, habit_changes, key_between};
use rusqlite::Connection;

fn hlc(wall_ms: i64, counter: u32, node: u64) -> Hlc {
    Hlc {
        wall_ms,
        counter,
        node,
    }
}

/// A habit with every field off its default, so every register round-trips.
fn full_habit(uuid: &str) -> Habit {
    let mut h = Habit::new(uuid);
    h.name = "Meditate — 冥想".into();
    h.question = "Did you meditate today?".into();
    h.description = "10 minutes\nmorning".into();
    h.category = "Mind".into();
    h.color = PaletteColor(11);
    h.frequency = Frequency::new(3, 7);
    h.habit_type = habits_domain::HabitType::Numerical;
    h.target_type = habits_domain::TargetType::AtMost;
    h.target_value = 12.345_678_9;
    h.unit = "min".into();
    h.archived = true;
    h.reminder = Some(Reminder {
        hour: 7,
        minute: 30,
        days: WeekdayList::from_packed(0b0101_0101),
    });
    h
}

fn sample_changes(node: u64) -> Vec<Change> {
    let mut out = habit_changes(None, &full_habit("aa"), hlc(100, 0, node));
    out.push(Change::Habit {
        habit: "aa".into(),
        field: HabitField::OrderKey(key_between(None, None).unwrap()),
        hlc: hlc(100, 0, node),
    });
    out.push(Change::EntryValue {
        habit: "aa".into(),
        day: LocalDate(9000),
        value: Entry::YES_MANUAL,
        hlc: hlc(101, 0, node),
    });
    out.push(Change::EntryNotes {
        habit: "aa".into(),
        day: LocalDate(9001),
        notes: "only a note".into(),
        hlc: hlc(102, 0, node),
    });
    out.push(Change::EntryValue {
        habit: "aa".into(),
        day: LocalDate(-5),
        value: 2500,
        hlc: hlc(103, 0, node),
    });
    out
}

#[test]
fn first_open_issues_a_random_node_and_empty_state() {
    let a = DeviceStore::open_in_memory().unwrap().load().unwrap();
    let b = DeviceStore::open_in_memory().unwrap().load().unwrap();
    assert_ne!(a.node, 0);
    assert_ne!(a.node, b.node, "node ids are random per install");
    assert!(a.node < 1 << 63);
    assert_eq!(a.cursor, 0);
    assert_eq!(a.outbox_len, 0);
    assert_eq!(a.state, ReplicaState::new());
    assert_eq!(a.last_hlc, hlc(0, 0, a.node));
}

#[test]
fn state_outbox_and_meta_survive_reopen() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("device.db");
    let mut store = DeviceStore::open(&path).unwrap();
    let node = store.load().unwrap().node;
    let changes = sample_changes(node);
    let mut expected = ReplicaState::new();
    expected.apply_all(&changes);
    store.apply_local(&changes, hlc(103, 0, node)).unwrap();
    store.set_pref("theme", "dark").unwrap();
    drop(store);

    let store = DeviceStore::open(&path).unwrap();
    let snap = store.load().unwrap();
    assert_eq!(snap.node, node);
    assert_eq!(snap.state, expected);
    assert_eq!(snap.outbox_len, changes.len());
    assert_eq!(snap.last_hlc, hlc(103, 0, node));
    assert_eq!(store.pref("theme").unwrap().as_deref(), Some("dark"));
    let outbox: Vec<Change> = store
        .outbox(usize::MAX)
        .unwrap()
        .into_iter()
        .map(|(_, c)| c)
        .collect();
    assert_eq!(
        outbox, changes,
        "outbox keeps changes verbatim and in order"
    );
    assert_eq!(snap.state.habits()[0], {
        let mut h = full_habit("aa");
        h.position = 0;
        h
    });
}

#[test]
fn database_is_in_wal_mode() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("device.db");
    drop(DeviceStore::open(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    let mode: String = conn
        .query_row("PRAGMA journal_mode", [], |r| r.get(0))
        .unwrap();
    assert_eq!(mode.to_lowercase(), "wal");
    let version: i64 = conn
        .query_row("PRAGMA user_version", [], |r| r.get(0))
        .unwrap();
    assert_eq!(version, DEVICE_SCHEMA_VERSION);
}

#[test]
fn local_writes_merge_by_lww() {
    let mut store = DeviceStore::open_in_memory().unwrap();
    let node = store.load().unwrap().node;
    let newer = Change::Habit {
        habit: "aa".into(),
        field: HabitField::Name("newer".into()),
        hlc: hlc(20, 0, node),
    };
    let older = Change::Habit {
        habit: "aa".into(),
        field: HabitField::Name("older".into()),
        hlc: hlc(10, 0, node),
    };
    store
        .apply_local(std::slice::from_ref(&newer), newer.hlc())
        .unwrap();
    store
        .apply_local(std::slice::from_ref(&older), newer.hlc())
        .unwrap();
    let snap = store.load().unwrap();
    assert_eq!(snap.state.habit("aa").unwrap().name.value, "newer");
    // Both are in the outbox: the server applies the same LWW rule.
    assert_eq!(snap.outbox_len, 2);
}

#[test]
fn outbox_limit_ack_and_ids_are_never_reused() {
    let mut store = DeviceStore::open_in_memory().unwrap();
    let node = store.load().unwrap().node;
    let changes = sample_changes(node);
    store.apply_local(&changes, hlc(103, 0, node)).unwrap();

    let first = store.outbox(3).unwrap();
    assert_eq!(first.len(), 3);
    assert!(first.windows(2).all(|w| w[0].0 < w[1].0));
    store.ack(first[2].0).unwrap();
    let rest = store.outbox(100).unwrap();
    assert_eq!(rest.len(), changes.len() - 3);
    assert!(rest[0].0 > first[2].0);

    let last_id = rest.last().unwrap().0;
    store.ack(last_id).unwrap();
    assert!(store.outbox(100).unwrap().is_empty());

    // After emptying (and after a reset) new rows still get fresh ids, so a
    // stale ack cannot drop them.
    store.reset().unwrap();
    let node = store.load().unwrap().node;
    store
        .apply_local(&sample_changes(node)[..1], hlc(200, 0, node))
        .unwrap();
    store.ack(last_id).unwrap();
    let after = store.outbox(100).unwrap();
    assert_eq!(after.len(), 1);
    assert!(after[0].0 > last_id);
}

#[test]
fn apply_remote_stores_cursor_and_does_not_touch_outbox() {
    let mut store = DeviceStore::open_in_memory().unwrap();
    let node = store.load().unwrap().node;
    let remote = sample_changes(42);
    store.apply_remote(&remote, 17, hlc(103, 1, node)).unwrap();
    let snap = store.load().unwrap();
    assert_eq!(snap.cursor, 17);
    assert_eq!(snap.outbox_len, 0);
    let mut expected = ReplicaState::new();
    expected.apply_all(&remote);
    assert_eq!(snap.state, expected);
    assert_eq!(snap.last_hlc, hlc(103, 1, node));

    // The cursor is stored as given, even backwards (server restored).
    store.apply_remote(&[], 3, hlc(0, 0, node)).unwrap();
    assert_eq!(store.load().unwrap().cursor, 3);
}

#[test]
fn last_hlc_only_moves_forward_and_keeps_the_device_node() {
    let mut store = DeviceStore::open_in_memory().unwrap();
    let node = store.load().unwrap().node;
    store.apply_local(&[], hlc(500, 3, node)).unwrap();
    store.apply_local(&[], hlc(400, 9, node)).unwrap();
    store.apply_remote(&[], 0, hlc(500, 1, 77)).unwrap();
    assert_eq!(store.load().unwrap().last_hlc, hlc(500, 3, node));
}

#[test]
fn load_never_returns_a_clock_behind_the_state() {
    // A remote change far ahead of the stored clock: the restored clock must
    // still stamp strictly newer timestamps.
    let mut store = DeviceStore::open_in_memory().unwrap();
    let node = store.load().unwrap().node;
    let remote = Change::Habit {
        habit: "aa".into(),
        field: HabitField::Name("from the future".into()),
        hlc: hlc(9_000, 4, u64::MAX),
    };
    store
        .apply_remote(std::slice::from_ref(&remote), 1, hlc(10, 0, node))
        .unwrap();
    let snap = store.load().unwrap();
    assert_eq!(snap.last_hlc, hlc(9_000, 4, node));
    let mut clock = HlcClock::restore(snap.last_hlc);
    assert!(clock.tick(10) > remote.hlc());
}

#[test]
fn reset_wipes_replica_but_keeps_prefs_and_issues_a_new_node() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("device.db");
    let mut store = DeviceStore::open(&path).unwrap();
    let before = store.load().unwrap();
    store
        .apply_local(&sample_changes(before.node), hlc(103, 0, before.node))
        .unwrap();
    store
        .apply_remote(&[], 12, hlc(103, 0, before.node))
        .unwrap();
    store.set_pref("first_weekday", "1").unwrap();
    store.reset().unwrap();
    drop(store);

    let store = DeviceStore::open(&path).unwrap();
    let after = store.load().unwrap();
    assert_ne!(after.node, before.node);
    assert_ne!(after.node, 0);
    assert_eq!(after.state, ReplicaState::new());
    assert_eq!(after.outbox_len, 0);
    assert_eq!(after.cursor, 0);
    assert_eq!(
        after.last_hlc,
        hlc(103, 0, after.node),
        "clock keeps its time"
    );
    assert_eq!(store.pref("first_weekday").unwrap().as_deref(), Some("1"));
}

#[test]
fn prefs_overwrite_and_missing() {
    let mut store = DeviceStore::open_in_memory().unwrap();
    assert_eq!(store.pref("x").unwrap(), None);
    store.set_pref("x", "1").unwrap();
    store.set_pref("x", "2").unwrap();
    assert_eq!(store.pref("x").unwrap().as_deref(), Some("2"));
}

#[test]
fn non_finite_target_value_is_rejected_atomically() {
    let mut store = DeviceStore::open_in_memory().unwrap();
    let node = store.load().unwrap().node;
    let good = Change::Habit {
        habit: "aa".into(),
        field: HabitField::Name("ok".into()),
        hlc: hlc(1, 0, node),
    };
    let bad = Change::Habit {
        habit: "aa".into(),
        field: HabitField::TargetValue(f64::NAN),
        hlc: hlc(1, 0, node),
    };
    let err = store
        .apply_local(&[good, bad], hlc(1, 0, node))
        .unwrap_err();
    assert!(matches!(err, Error::Invalid(_)), "{err}");
    let snap = store.load().unwrap();
    assert_eq!(snap.state, ReplicaState::new(), "transaction rolled back");
    assert_eq!(snap.outbox_len, 0);
}

#[test]
fn newer_schema_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("device.db");
    drop(DeviceStore::open(&path).unwrap());
    Connection::open(&path)
        .unwrap()
        .execute_batch("PRAGMA user_version = 99")
        .unwrap();
    let err = DeviceStore::open(&path).err().expect("must refuse");
    assert!(err.to_string().contains("newer"), "{err}");
}

#[test]
fn device_and_server_files_are_not_interchangeable() {
    let dir = tempfile::tempdir().unwrap();
    let device = dir.path().join("device.db");
    let server = dir.path().join("server.db");
    drop(DeviceStore::open(&device).unwrap());
    drop(ServerStore::open(&server).unwrap());
    assert!(ServerStore::open(&device).is_err());
    assert!(DeviceStore::open(&server).is_err());

    // Some other SQLite file (e.g. a Loop backup) is refused, not migrated.
    let other = dir.path().join("other.db");
    Connection::open(&other)
        .unwrap()
        .execute_batch("CREATE TABLE Habits (id INTEGER); PRAGMA user_version = 24;")
        .unwrap();
    assert!(DeviceStore::open(&other).is_err());
}

#[test]
fn clock_restored_from_snapshot_never_reissues_a_stamp() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("device.db");
    let mut store = DeviceStore::open(&path).unwrap();
    let snap = store.load().unwrap();
    let mut clock = HlcClock::restore(snap.last_hlc);
    let t1 = clock.tick(1_000);
    let change = Change::EntryValue {
        habit: "aa".into(),
        day: LocalDate(1),
        value: Entry::YES_MANUAL,
        hlc: t1,
    };
    store.apply_local(&[change], clock.last()).unwrap();
    drop(store);
    let snap = DeviceStore::open(&path).unwrap().load().unwrap();
    let mut clock = HlcClock::restore(snap.last_hlc);
    assert_eq!(clock.node(), snap.node);
    assert!(
        clock.tick(500) > t1,
        "wall clock went backwards across restart"
    );
}
