//! Multi-replica simulation: N devices (each a `DeviceStore` file, an
//! in-memory `ReplicaState` and an `HlcClock` with its own skew) per account,
//! one `ServerStore`, random local edits and random sync schedules with
//! lost requests and lost responses.
#![allow(dead_code)]

use std::collections::HashSet;
use std::path::PathBuf;

use habits_domain::{
    Entry, Frequency, Habit, HabitType, LocalDate, PaletteColor, Reminder, TargetType, WeekdayList,
};
use habits_store::{DeviceStore, ServerStore};
use habits_sync::{
    API_VERSION, Change, HabitField, Hlc, HlcClock, ReplicaState, SyncRequest, habit_changes,
    plan_move,
};
use proptest::prelude::*;

/// Chooses one of `n` things (a device, a habit, a slot); shrinks towards 0.
#[derive(Clone, Copy, Debug)]
pub struct Pick(pub u32);

impl Pick {
    pub fn index(self, n: usize) -> usize {
        self.0 as usize % n
    }
}

pub fn pick() -> impl Strategy<Value = Pick> {
    any::<u32>().prop_map(Pick)
}

#[derive(Clone, Copy, Debug)]
pub enum Fate {
    Delivered,
    /// The server committed the request but the device never saw the reply.
    LostResponse,
    /// The request never reached the server.
    LostRequest,
}

#[derive(Clone, Debug)]
pub enum LocalOp {
    Create(String, HabitType),
    Edit(Pick, HabitField),
    Toggle(Pick, i32, i32),
    Note(Pick, i32, String),
    Reorder(Pick, Pick),
    Archive(Pick, bool),
    Delete(Pick),
}

#[derive(Clone, Debug)]
pub enum Op {
    Local(Pick, LocalOp),
    /// Device, fate, outbox batch limit (`None` = everything).
    Sync(Pick, Fate, Option<usize>),
    /// App restart: rebuild the device from its database.
    Reopen(Pick),
    /// Sign out and back in (only when the outbox is empty).
    Reset(Pick),
    Advance(i64),
    /// The device's wall clock jumps (possibly backwards).
    Skew(Pick, i64),
    /// The nightly backup: a copy of the server database, taken while it
    /// serves.
    ServerSnapshot,
    /// The server is stopped and one of the snapshots restored (an empty
    /// database if there is none yet).
    ServerRestore(Pick),
    /// The server is stopped and replaced by an empty database.
    ServerReplace,
}

fn text() -> impl Strategy<Value = String> {
    prop_oneof![Just(String::new()), "[a-d]{1,4}", Just("ğüş ✓".to_owned())]
}

/// Edits a user can make to an existing habit (not order, not delete).
pub fn edit_field() -> impl Strategy<Value = HabitField> {
    prop_oneof![
        text().prop_map(HabitField::Name),
        text().prop_map(HabitField::Question),
        text().prop_map(HabitField::Description),
        text().prop_map(HabitField::Category),
        (0i32..20).prop_map(|c| HabitField::Color(PaletteColor(c))),
        (1i32..8, 1i32..8).prop_map(|(n, d)| HabitField::Frequency(Frequency::new(n, d))),
        prop_oneof![Just(HabitType::YesNo), Just(HabitType::Numerical)]
            .prop_map(HabitField::HabitType),
        prop_oneof![Just(TargetType::AtLeast), Just(TargetType::AtMost)]
            .prop_map(HabitField::TargetType),
        (0.0f64..1.0e4).prop_map(HabitField::TargetValue),
        text().prop_map(HabitField::Unit),
        proptest::option::of(
            (0i32..24, 0i32..60, 1i32..128).prop_map(|(hour, minute, d)| {
                Reminder {
                    hour,
                    minute,
                    days: WeekdayList::from_packed(d),
                }
            })
        )
        .prop_map(HabitField::Reminder),
    ]
}

fn entry_value() -> impl Strategy<Value = i32> {
    prop_oneof![
        Just(Entry::UNKNOWN),
        Just(Entry::NO),
        Just(Entry::YES_MANUAL),
        Just(Entry::SKIP),
        0i32..50_000,
    ]
}

pub fn local_op() -> impl Strategy<Value = LocalOp> {
    prop_oneof![
        2 => (text(), prop_oneof![Just(HabitType::YesNo), Just(HabitType::Numerical)])
            .prop_map(|(n, t)| LocalOp::Create(n, t)),
        3 => (pick(), edit_field()).prop_map(|(i, f)| LocalOp::Edit(i, f)),
        4 => (pick(), 0i32..8, entry_value()).prop_map(|(i, d, v)| LocalOp::Toggle(i, d, v)),
        1 => (pick(), 0i32..8, text()).prop_map(|(i, d, s)| LocalOp::Note(i, d, s)),
        2 => (pick(), pick()).prop_map(|(i, j)| LocalOp::Reorder(i, j)),
        1 => (pick(), any::<bool>()).prop_map(|(i, a)| LocalOp::Archive(i, a)),
        1 => pick().prop_map(LocalOp::Delete),
    ]
}

/// [`op`] without sign-outs, plus server snapshots, restores and
/// replacements. Without sign-outs every write stays on the device that made
/// it, so even after the server lost data, a final round must bring back
/// every write.
pub fn op_with_restores() -> impl Strategy<Value = Op> {
    let fate = prop_oneof![
        6 => Just(Fate::Delivered),
        2 => Just(Fate::LostResponse),
        1 => Just(Fate::LostRequest),
    ];
    prop_oneof![
        10 => (pick(), local_op()).prop_map(|(d, o)| Op::Local(d, o)),
        5 => (pick(), fate, proptest::option::of(1usize..6))
            .prop_map(|(d, f, l)| Op::Sync(d, f, l)),
        1 => pick().prop_map(Op::Reopen),
        2 => (0i64..5_000).prop_map(Op::Advance),
        1 => (pick(), -120_000i64..120_000).prop_map(|(d, s)| Op::Skew(d, s)),
        1 => Just(Op::ServerSnapshot),
        1 => pick().prop_map(Op::ServerRestore),
        1 => Just(Op::ServerReplace),
    ]
}

pub fn op() -> impl Strategy<Value = Op> {
    let fate = prop_oneof![
        6 => Just(Fate::Delivered),
        2 => Just(Fate::LostResponse),
        1 => Just(Fate::LostRequest),
    ];
    prop_oneof![
        10 => (pick(), local_op()).prop_map(|(d, o)| Op::Local(d, o)),
        5 => (pick(), fate, proptest::option::of(1usize..6))
            .prop_map(|(d, f, l)| Op::Sync(d, f, l)),
        1 => pick().prop_map(Op::Reopen),
        1 => pick().prop_map(Op::Reset),
        2 => (0i64..5_000).prop_map(Op::Advance),
        1 => (pick(), -120_000i64..120_000).prop_map(|(d, s)| Op::Skew(d, s)),
    ]
}

/// Order-key writes that put `uuid` (existing or new) at display slot `to`
/// among the device's live habits, via `plan_move` (which re-spreads every
/// key when neighbours tie or a key has not arrived yet).
pub fn move_to(state: &ReplicaState, uuid: &str, to: usize) -> Vec<(String, String)> {
    let ordered: Vec<(String, String)> = state
        .habits()
        .iter()
        .map(|h| {
            let key = state.habit(&h.uuid).unwrap().order_key.value.clone();
            (h.uuid.clone(), key)
        })
        .collect();
    plan_move(&ordered, uuid, to)
}

pub struct Device {
    pub account: usize,
    pub path: PathBuf,
    pub store: DeviceStore,
    pub state: ReplicaState,
    pub clock: HlcClock,
    pub cursor: u64,
    /// The server id `cursor` belongs to.
    pub server_id: String,
    pub skew: i64,
    pub created: u32,
    pub tag: usize,
}

impl Device {
    fn open(account: usize, tag: usize, path: PathBuf, skew: i64) -> Device {
        let store = DeviceStore::open(&path).unwrap();
        let snap = store.load().unwrap();
        let server_id = store.server_id().unwrap();
        Device {
            account,
            path,
            store,
            state: snap.state,
            clock: HlcClock::restore(snap.last_hlc),
            cursor: snap.cursor,
            server_id,
            skew,
            created: 0,
            tag,
        }
    }
}

pub struct Account {
    pub user_id: i64,
    /// Every change any of this account's devices wrote.
    pub log: Vec<Change>,
    /// JSON of `log`, to check that responses only carry this account's data.
    pub own: HashSet<String>,
}

pub struct World {
    pub dir: tempfile::TempDir,
    pub server_path: PathBuf,
    pub server: ServerStore,
    pub accounts: Vec<Account>,
    pub devices: Vec<Device>,
    pub now: i64,
    /// Server backups taken so far ([`Op::ServerSnapshot`]).
    pub snapshots: Vec<PathBuf>,
    /// Server databases swapped in so far.
    pub swaps: usize,
    /// Rounds in which a device saw a new server id and re-sent its state.
    pub resends: usize,
}

impl World {
    /// `layout[a]` lists the clock skews of account `a`'s devices.
    pub fn new(layout: &[Vec<i64>]) -> World {
        let dir = scratch_dir();
        let server_path = dir.path().join("server.db");
        let server = ServerStore::open(&server_path).unwrap();
        assert!(!server.begin_serving().unwrap());
        let mut accounts = Vec::new();
        let mut devices = Vec::new();
        for (a, skews) in layout.iter().enumerate() {
            let user = server
                .upsert_user(&format!("sub-{a}"), &format!("user{a}"), "")
                .unwrap();
            accounts.push(Account {
                user_id: user.id,
                log: Vec::new(),
                own: HashSet::new(),
            });
            for &skew in skews {
                let tag = devices.len();
                let path = dir.path().join(format!("device-{tag}.db"));
                devices.push(Device::open(a, tag, path, skew));
            }
        }
        World {
            dir,
            server_path,
            server,
            accounts,
            devices,
            now: 1_700_000_000_000,
            snapshots: Vec::new(),
            swaps: 0,
            resends: 0,
        }
    }

    /// Stops the server cleanly and starts one on a copy of `from` (a
    /// snapshot), or on an empty database. Users are upserted again, as the
    /// HTTP server does on every sync.
    pub fn swap_server(&mut self, from: Option<PathBuf>) {
        self.server.end_serving().unwrap();
        self.swaps += 1;
        let path = self.dir.path().join(format!("server-{}.db", self.swaps));
        if let Some(from) = from {
            std::fs::copy(from, &path).unwrap();
        }
        let old_id = self.server.server_id().unwrap();
        self.server = ServerStore::open(&path).unwrap();
        self.server_path = path;
        self.server.begin_serving().unwrap();
        assert_ne!(
            self.server.server_id().unwrap(),
            old_id,
            "devices must be able to tell"
        );
        for (a, account) in self.accounts.iter_mut().enumerate() {
            account.user_id = self
                .server
                .upsert_user(&format!("sub-{a}"), &format!("user{a}"), "")
                .unwrap()
                .id;
        }
    }

    pub fn run(&mut self, op: &Op) {
        match op {
            Op::Local(d, o) => {
                let d = d.index(self.devices.len());
                self.local(d, o);
            }
            Op::Sync(d, fate, limit) => {
                let d = d.index(self.devices.len());
                self.sync(d, *fate, limit.unwrap_or(usize::MAX));
            }
            Op::Reopen(d) => {
                let d = d.index(self.devices.len());
                self.reopen(d);
            }
            Op::Reset(d) => {
                let d = d.index(self.devices.len());
                let dev = &mut self.devices[d];
                if dev.store.outbox(1).unwrap().is_empty() {
                    let old = dev.store.load().unwrap().node;
                    dev.store.reset().unwrap();
                    let snap = dev.store.load().unwrap();
                    assert_ne!(snap.node, old);
                    assert_eq!(snap.state, ReplicaState::new());
                    dev.state = snap.state;
                    dev.clock = HlcClock::restore(snap.last_hlc);
                    dev.cursor = 0;
                    dev.server_id = dev.store.server_id().unwrap();
                    assert_eq!(dev.server_id, "");
                }
            }
            Op::ServerSnapshot => {
                let path = self
                    .dir
                    .path()
                    .join(format!("snapshot-{}.db", self.snapshots.len()));
                self.server.backup_to(&path).unwrap();
                self.snapshots.push(path);
            }
            Op::ServerRestore(i) => {
                let from = (!self.snapshots.is_empty())
                    .then(|| self.snapshots[i.index(self.snapshots.len())].clone());
                self.swap_server(from);
            }
            Op::ServerReplace => self.swap_server(None),
            Op::Advance(ms) => self.now += ms,
            Op::Skew(d, s) => {
                let d = d.index(self.devices.len());
                self.devices[d].skew = *s;
            }
        }
    }

    fn local(&mut self, d: usize, op: &LocalOp) {
        let now = self.now;
        let dev = &mut self.devices[d];
        let live = dev.state.habits();
        let pick = |i: &Pick| (!live.is_empty()).then(|| &live[i.index(live.len())]);
        let hlc = dev.clock.tick(now + dev.skew);
        let field = |habit: &Habit, field: HabitField| Change::Habit {
            habit: habit.uuid.clone(),
            field,
            hlc,
        };
        let order_writes = |writes: Vec<(String, String)>| -> Vec<Change> {
            writes
                .into_iter()
                .map(|(habit, key)| Change::Habit {
                    habit,
                    field: HabitField::OrderKey(key),
                    hlc,
                })
                .collect()
        };
        let changes: Vec<Change> = match op {
            LocalOp::Create(name, habit_type) => {
                dev.created += 1;
                let mut h = Habit::new(format!("{:08x}{:024x}", dev.tag, dev.created));
                h.name = name.clone();
                h.habit_type = *habit_type;
                let mut out = habit_changes(None, &h, hlc);
                out.extend(order_writes(move_to(&dev.state, &h.uuid, live.len())));
                out
            }
            LocalOp::Edit(i, f) => pick(i)
                .map(|h| vec![field(h, f.clone())])
                .unwrap_or_default(),
            LocalOp::Toggle(i, day, value) => pick(i)
                .map(|h| {
                    vec![Change::EntryValue {
                        habit: h.uuid.clone(),
                        day: LocalDate(*day),
                        value: *value,
                        hlc,
                    }]
                })
                .unwrap_or_default(),
            LocalOp::Note(i, day, notes) => pick(i)
                .map(|h| {
                    vec![Change::EntryNotes {
                        habit: h.uuid.clone(),
                        day: LocalDate(*day),
                        notes: notes.clone(),
                        hlc,
                    }]
                })
                .unwrap_or_default(),
            LocalOp::Reorder(i, to) => pick(i)
                .map(|h| order_writes(move_to(&dev.state, &h.uuid, to.index(live.len()))))
                .unwrap_or_default(),
            LocalOp::Archive(i, a) => pick(i)
                .map(|h| vec![field(h, HabitField::Archived(*a))])
                .unwrap_or_default(),
            LocalOp::Delete(i) => pick(i)
                .map(|h| vec![field(h, HabitField::Deleted(true))])
                .unwrap_or_default(),
        };
        if changes.is_empty() {
            return;
        }
        for c in &changes {
            // What a device writes must pass the server's validation.
            assert_eq!(c.validate(now + dev.skew), Ok(()), "{c:?}");
        }
        dev.state.apply_all(&changes);
        dev.store.apply_local(&changes, dev.clock.last()).unwrap();
        let account = &mut self.accounts[dev.account];
        for c in &changes {
            account.own.insert(serde_json::to_string(c).unwrap());
        }
        account.log.extend(changes);
    }

    /// One sync round trip for device `d`.
    pub fn sync(&mut self, d: usize, fate: Fate, limit: usize) {
        let now = self.now;
        let dev = &mut self.devices[d];
        let account = &self.accounts[dev.account];
        let batch = dev.store.outbox(limit).unwrap();
        let req = SyncRequest {
            api_version: API_VERSION,
            node: dev.clock.node(),
            cursor: dev.cursor,
            changes: batch.iter().map(|(_, c)| c.clone()).collect(),
            server_id: dev.server_id.clone(),
        };
        if let Fate::LostRequest = fate {
            return;
        }
        let resp = self.server.sync(account.user_id, &req).unwrap();
        for c in &resp.changes {
            assert!(
                account.own.contains(&serde_json::to_string(c).unwrap()),
                "account {} received a change it never wrote: {c:?}",
                dev.account
            );
        }
        if let Fate::LostResponse = fate {
            return;
        }
        for c in &resp.changes {
            dev.clock.observe(c.hlc(), now + dev.skew);
        }
        dev.state.apply_all(&resp.changes);
        // ADR 0004 amendment: a response from another server database resets
        // the cursor and queues the whole state again.
        let done = dev
            .store
            .apply_response(
                &resp.server_id,
                &resp.changes,
                resp.cursor,
                dev.clock.last(),
            )
            .unwrap();
        assert_eq!(
            done.server_changed,
            habits_sync::server_changed(&dev.server_id, &resp.server_id)
        );
        if let Some((id, _)) = batch.last() {
            dev.store.ack(*id).unwrap();
        }
        if done.server_changed {
            self.resends += 1;
            assert_eq!(done.requeued, dev.state.to_changes().len());
            dev.cursor = 0;
        } else {
            dev.cursor = resp.cursor;
        }
        assert!(!resp.server_id.is_empty());
        dev.server_id = resp.server_id;
    }

    fn reopen(&mut self, d: usize) {
        let dev = &mut self.devices[d];
        // Close the database before reopening the file.
        dev.store = DeviceStore::open_in_memory().unwrap();
        let mut reopened = Device::open(dev.account, dev.tag, dev.path.clone(), dev.skew);
        reopened.created = dev.created;
        assert_eq!(
            reopened.state, dev.state,
            "device {d}: state lost across restart"
        );
        assert_eq!(reopened.cursor, dev.cursor);
        assert_eq!(reopened.server_id, dev.server_id);
        assert_eq!(reopened.clock.node(), dev.clock.node());
        // The restored clock may lag the in-memory one (ticks that wrote
        // nothing are not persisted) but never re-issues a stamp in use.
        let next = reopened.clock.clone().tick(i64::MIN);
        assert!(
            next > reopened.state.max_hlc(),
            "restored clock is behind the state"
        );
        *dev = reopened;
    }

    /// Every device pushes everything, then every device pulls.
    pub fn final_round(&mut self) {
        for _ in 0..2 {
            for d in 0..self.devices.len() {
                self.sync(d, Fate::Delivered, usize::MAX);
            }
        }
    }

    /// [`final_round`](World::final_round) after the server may have been
    /// swapped: one more pass, because a device that sees a new server id in
    /// its first pass only re-sends its state in the second.
    pub fn final_round_after_restores(&mut self) {
        for _ in 0..3 {
            for d in 0..self.devices.len() {
                self.sync(d, Fate::Delivered, usize::MAX);
            }
        }
    }

    /// Server, every device in memory, every device reloaded from disk, a
    /// fresh full pull and the union of everything written all agree, per
    /// account.
    pub fn assert_converged(&self) {
        for (a, account) in self.accounts.iter().enumerate() {
            let server = self.server.load_state(account.user_id).unwrap();
            let mut oracle = ReplicaState::new();
            oracle.apply_all(&account.log);
            assert_eq!(
                server, oracle,
                "account {a}: server lost or invented writes"
            );

            let full = self
                .server
                .sync(
                    account.user_id,
                    &SyncRequest {
                        api_version: API_VERSION,
                        node: 0,
                        cursor: 0,
                        changes: vec![],
                        server_id: String::new(),
                    },
                )
                .unwrap();
            let mut pulled = ReplicaState::new();
            pulled.apply_all(&full.changes);
            assert_eq!(pulled, server, "account {a}: full pull differs from state");

            for (d, dev) in self
                .devices
                .iter()
                .enumerate()
                .filter(|(_, d)| d.account == a)
            {
                assert_eq!(dev.state, server, "device {d} (memory) diverged");
                let snap = dev.store.load().unwrap();
                assert_eq!(snap.state, server, "device {d} (disk) diverged");
                assert_eq!(snap.outbox_len, 0, "device {d} outbox not drained");
                assert_eq!(snap.cursor, full.cursor);
                assert_eq!(dev.state.habits(), server.habits());
            }
        }
        let reopened = ServerStore::open(&self.server_path).unwrap();
        for account in &self.accounts {
            assert_eq!(
                reopened.load_state(account.user_id).unwrap(),
                self.server.load_state(account.user_id).unwrap(),
                "server state lost across restart"
            );
        }
    }
}

/// A temporary directory for real database files, on tmpfs when there is one
/// (`/dev/shm`, also present in the Nix build sandbox): the simulation
/// creates thousands of files, and fsync on a real disk would dominate it.
pub fn scratch_dir() -> tempfile::TempDir {
    let shm = std::path::Path::new("/dev/shm");
    if shm.is_dir()
        && let Ok(dir) = tempfile::tempdir_in(shm)
    {
        return dir;
    }
    tempfile::tempdir().unwrap()
}

pub fn skew() -> impl Strategy<Value = i64> {
    -60_000i64..60_000
}

/// Total number of local changes written across accounts.
pub fn total_writes(world: &World) -> usize {
    world.accounts.iter().map(|a| a.log.len()).sum()
}

/// Sanity: the simulation exercised the interesting paths at all.
pub fn hlc_of(c: &Change) -> Hlc {
    c.hlc()
}
