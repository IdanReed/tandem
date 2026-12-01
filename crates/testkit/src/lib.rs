//! Headless sync clients for multi-device tests (PLAN.md §2 "testkit").
//!
//! - [`TestEnv`] runs a real `habits-server` (temp database) and a
//!   `dev-oidc` issuer in-process, plus a shared simulated wall clock.
//! - [`SimDevice`] is one app install without the UI: a [`DeviceStore`]
//!   file, the in-memory [`ReplicaState`] and [`HlcClock`] the core keeps,
//!   and an HTTP client that syncs over `/api/v1/sync` with a dev-oidc
//!   token, following the device flow of ADR 0004 exactly (outbox batch →
//!   POST → `apply_response` + `ack`, observing every received HLC; a new
//!   server id resets the cursor and re-sends the whole state).
//! - [`TestEnv::snapshot_server`] and [`TestEnv::swap_server`] back up the
//!   server database and restore it (or replace it with an empty one) under
//!   the devices' feet.
//! - [`oidc::NativeClient`] signs in the way the apps do (Authorization Code
//!   + PKCE against the issuer's discovery document) and refreshes tokens.
//!
//! A Crux-core-driven device can reuse [`post_sync`] and [`TestEnv`].

pub mod oidc;

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicI64, Ordering};

use habits_dev_oidc::{Alg, TokenSpec};
use habits_domain::{Habit, LocalDate};
use habits_server::Config;
use habits_store::DeviceStore;
use habits_sync::{
    API_VERSION, Change, HabitField, Hlc, HlcClock, ReplicaState, SyncRequest, SyncResponse,
    habit_changes, plan_move,
};

/// A wall clock shared by every device of a test, advanced explicitly.
/// Starts at the real time, so the server's HLC drift check passes.
#[derive(Clone, Debug)]
pub struct SimClock(Arc<AtomicI64>);

impl SimClock {
    pub fn starting_now() -> Self {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock after 1970")
            .as_millis() as i64;
        SimClock(Arc::new(AtomicI64::new(now)))
    }

    pub fn now_ms(&self) -> i64 {
        self.0.load(Ordering::SeqCst)
    }

    pub fn advance_ms(&self, ms: i64) {
        self.0.fetch_add(ms, Ordering::SeqCst);
    }
}

#[derive(Debug, thiserror::Error)]
pub enum SyncError {
    #[error("device is offline")]
    Offline,
    #[error("HTTP {status}: {body}")]
    Http {
        status: reqwest::StatusCode,
        body: String,
    },
    #[error("transport: {0}")]
    Transport(String),
}

/// One `POST /api/v1/sync`.
pub async fn post_sync(
    http: &reqwest::Client,
    base_url: &str,
    token: &str,
    req: &SyncRequest,
) -> Result<SyncResponse, SyncError> {
    let resp = http
        .post(format!("{base_url}/api/v1/sync"))
        .bearer_auth(token)
        .json(req)
        .send()
        .await
        .map_err(|e| SyncError::Transport(e.to_string()))?;
    let status = resp.status();
    let body = resp
        .bytes()
        .await
        .map_err(|e| SyncError::Transport(e.to_string()))?;
    if !status.is_success() {
        return Err(SyncError::Http {
            status,
            body: String::from_utf8_lossy(&body).into_owned(),
        });
    }
    serde_json::from_slice(&body).map_err(|e| SyncError::Transport(format!("bad response: {e}")))
}

/// Server + issuer + clock for one test.
pub struct TestEnv {
    pub oidc: habits_dev_oidc::Running,
    pub server: habits_server::Running,
    pub clock: SimClock,
    pub http: reqwest::Client,
    dir: tempfile::TempDir,
    /// The server's configuration, for [`TestEnv::swap_server`].
    config: Config,
    /// Server databases created so far (names the next one).
    databases: usize,
}

impl TestEnv {
    pub async fn start() -> TestEnv {
        Self::start_with(|_| {}).await
    }

    /// Like [`TestEnv::start`], with the server configuration adjusted
    /// (e.g. `c.oidc.leeway = Duration::ZERO` to see expiry promptly).
    pub async fn start_with(tweak: impl FnOnce(&mut Config)) -> TestEnv {
        let oidc = habits_dev_oidc::spawn(Alg::RS256)
            .await
            .expect("dev-oidc starts");
        let dir = tempfile::tempdir().expect("temp dir");
        let db = dir.path().join("server.db");
        let issuer = oidc.url().to_owned();
        let audience = oidc.issuer.audience().to_owned();
        let mut config = Config::from_lookup(|k| match k {
            "HABITS_OIDC_ISSUER" => Some(issuer.clone()),
            "HABITS_OIDC_AUDIENCE" => Some(audience.clone()),
            "HABITS_LISTEN" => Some("127.0.0.1:0".into()),
            "HABITS_DB" => Some(db.to_string_lossy().into_owned()),
            _ => None,
        })
        .expect("test config");
        tweak(&mut config);
        let server = habits_server::start(config.clone())
            .await
            .expect("server starts");
        TestEnv {
            oidc,
            server,
            clock: SimClock::starting_now(),
            http: reqwest::Client::new(),
            dir,
            config,
            databases: 0,
        }
    }

    /// A backup of the server database, taken while it serves (as the
    /// nightly `sqlite3 .backup` is). Returns the copy's path.
    pub fn snapshot_server(&mut self) -> PathBuf {
        self.databases += 1;
        let path = self
            .dir
            .path()
            .join(format!("server-{}.db", self.databases));
        self.server.store.backup_to(&path).expect("server backup");
        path
    }

    /// Stops the server cleanly and starts it again at the same address on
    /// a copy of `snapshot` (a restore), or on an empty database (`None`, a
    /// replacement). Devices notice only through the protocol.
    pub async fn swap_server(&mut self, snapshot: Option<&std::path::Path>) {
        self.databases += 1;
        let db = self
            .dir
            .path()
            .join(format!("server-{}.db", self.databases));
        if let Some(from) = snapshot {
            std::fs::copy(from, &db).expect("copy the snapshot");
        }
        self.server.stop().await.expect("server stops");
        let mut config = self.config.clone();
        config.db_path = db;
        config.listen = self.server.addr;
        self.server = habits_server::start(config).await.expect("server restarts");
    }

    pub fn base_url(&self) -> String {
        self.server.base_url()
    }

    /// An access token for `user` (used as both `sub` and username), valid
    /// for an hour.
    pub fn token(&self, user: &str) -> String {
        self.oidc.issuer.mint(
            &TokenSpec::new(user)
                .username(user)
                .email(format!("{user}@example.com"))
                .ttl_secs(3600),
        )
    }

    /// The app's OIDC client against this env's issuer (client id and
    /// redirect URI as the apps register them).
    pub async fn native_client(&self) -> oidc::NativeClient {
        oidc::NativeClient::discover(
            self.oidc.url(),
            self.oidc.issuer.audience(),
            habits_dev_oidc::DEFAULT_REDIRECT_URI,
        )
        .await
        .expect("dev-oidc discovery")
    }

    /// A fresh install of the app for `user`, with its own database file.
    pub fn device(&self, user: &str, name: &str) -> SimDevice {
        let path = self.dir.path().join(format!("{user}-{name}.db"));
        SimDevice::open(
            name,
            path,
            self.clock.clone(),
            self.http.clone(),
            self.base_url(),
            self.token(user),
        )
    }

    /// The server's state for `user` (empty if it never synced).
    pub fn server_state(&self, user: &str) -> ReplicaState {
        let store = &self.server.store;
        match store.users().unwrap().into_iter().find(|u| u.sub == user) {
            Some(u) => store.load_state(u.id).unwrap(),
            None => ReplicaState::new(),
        }
    }

    /// Every device equals the server — in memory and reloaded from disk —
    /// with nothing left to push, and knows the server's id.
    pub fn assert_converged(&self, user: &str, devices: &[&SimDevice]) {
        let server = self.server_state(user);
        let server_id = self.server.store.server_id().unwrap();
        for d in devices {
            assert_eq!(
                d.store.server_id().unwrap(),
                server_id,
                "{user}/{}: synced with another server",
                d.name
            );
            assert_eq!(
                d.state, server,
                "{user}/{}: memory differs from server",
                d.name
            );
            let snap = d.store.load().unwrap();
            assert_eq!(
                snap.state, server,
                "{user}/{}: disk differs from server",
                d.name
            );
            assert_eq!(snap.outbox_len, 0, "{user}/{}: unsent changes", d.name);
            assert_eq!(
                snap.cursor, d.cursor,
                "{user}/{}: cursor not persisted",
                d.name
            );
        }
    }
}

/// What one [`SimDevice::sync`] did.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SyncReport {
    pub round_trips: usize,
    pub pushed: usize,
    pub pulled: usize,
}

/// One app install, headless.
pub struct SimDevice {
    pub name: String,
    path: PathBuf,
    store: DeviceStore,
    state: ReplicaState,
    hlc: HlcClock,
    cursor: u64,
    /// The server id `cursor` belongs to.
    server_id: String,
    /// Rounds in which a new server id made this device re-send its state.
    resends: usize,
    clock: SimClock,
    http: reqwest::Client,
    base_url: String,
    token: String,
    /// Added to the shared clock (a wrong device clock).
    pub skew_ms: i64,
    /// When false, syncs fail with [`SyncError::Offline`].
    pub online: bool,
    /// Outbox rows pushed per request.
    pub batch: usize,
    created: u32,
}

impl SimDevice {
    pub fn open(
        name: &str,
        path: PathBuf,
        clock: SimClock,
        http: reqwest::Client,
        base_url: String,
        token: String,
    ) -> SimDevice {
        let store = DeviceStore::open(&path).expect("device database opens");
        let snap = store.load().expect("device database loads");
        let server_id = store.server_id().expect("device database loads");
        SimDevice {
            name: name.to_owned(),
            path,
            store,
            state: snap.state,
            hlc: HlcClock::restore(snap.last_hlc),
            cursor: snap.cursor,
            server_id,
            resends: 0,
            clock,
            http,
            base_url,
            token,
            skew_ms: 0,
            online: true,
            batch: 500,
            created: 0,
        }
    }

    pub fn state(&self) -> &ReplicaState {
        &self.state
    }

    pub fn node(&self) -> u64 {
        self.hlc.node()
    }

    pub fn cursor(&self) -> u64 {
        self.cursor
    }

    /// The server id the cursor belongs to.
    pub fn server_id(&self) -> &str {
        &self.server_id
    }

    /// How often a new server id made this device re-send its whole state.
    pub fn resends(&self) -> usize {
        self.resends
    }

    pub fn now_ms(&self) -> i64 {
        self.clock.now_ms() + self.skew_ms
    }

    pub fn set_token(&mut self, token: String) {
        self.token = token;
    }

    /// Live habits in manual order.
    pub fn habits(&self) -> Vec<Habit> {
        self.state.habits()
    }

    /// Uuids of the live habits in manual order.
    pub fn order(&self) -> Vec<String> {
        self.habits().into_iter().map(|h| h.uuid).collect()
    }

    pub fn habit(&self, uuid: &str) -> Option<Habit> {
        self.habits().into_iter().find(|h| h.uuid == uuid)
    }

    pub fn outbox_len(&self) -> usize {
        self.store.load().unwrap().outbox_len
    }

    /// One local edit batch: a single HLC tick, applied in memory and
    /// persisted with the outbox, as the core does.
    pub fn edit(&mut self, make: impl FnOnce(&ReplicaState, Hlc) -> Vec<Change>) -> Vec<Change> {
        let hlc = self.hlc.tick(self.now_ms());
        let changes = make(&self.state, hlc);
        for c in &changes {
            if let Err(e) = c.validate(self.now_ms()) {
                panic!("{}: produced an invalid change {c:?}: {e}", self.name);
            }
        }
        self.state.apply_all(&changes);
        self.store
            .apply_local(&changes, self.hlc.last())
            .expect("apply_local");
        changes
    }

    /// Creates a habit at the end of the list; returns its uuid.
    pub fn create_habit(&mut self, name: &str) -> String {
        self.created += 1;
        let uuid = format!("{:016x}{:016x}", self.node(), self.created);
        let mut habit = Habit::new(uuid.clone());
        habit.name = name.to_owned();
        let at = self.habits().len();
        self.edit(|state, hlc| {
            let mut out = habit_changes(None, &habit, hlc);
            out.extend(order_writes(state, &habit.uuid, at, hlc));
            out
        });
        uuid
    }

    pub fn set(&mut self, uuid: &str, field: HabitField) {
        self.edit(|_, hlc| {
            vec![Change::Habit {
                habit: uuid.to_owned(),
                field,
                hlc,
            }]
        });
    }

    pub fn rename(&mut self, uuid: &str, name: &str) {
        self.set(uuid, HabitField::Name(name.to_owned()));
    }

    pub fn archive(&mut self, uuid: &str, archived: bool) {
        self.set(uuid, HabitField::Archived(archived));
    }

    pub fn delete(&mut self, uuid: &str) {
        self.set(uuid, HabitField::Deleted(true));
    }

    pub fn toggle(&mut self, uuid: &str, day: LocalDate, value: i32) {
        self.edit(|_, hlc| {
            vec![Change::EntryValue {
                habit: uuid.to_owned(),
                day,
                value,
                hlc,
            }]
        });
    }

    pub fn set_notes(&mut self, uuid: &str, day: LocalDate, notes: &str) {
        self.edit(|_, hlc| {
            vec![Change::EntryNotes {
                habit: uuid.to_owned(),
                day,
                notes: notes.to_owned(),
                hlc,
            }]
        });
    }

    /// Drag-and-drop: puts the habit at display position `to`.
    pub fn move_habit(&mut self, uuid: &str, to: usize) {
        self.edit(|state, hlc| order_writes(state, uuid, to, hlc));
    }

    /// Syncs until the outbox is empty (at least one round trip, which also
    /// pulls).
    pub async fn sync(&mut self) -> Result<SyncReport, SyncError> {
        let mut report = SyncReport::default();
        loop {
            let (pushed, pulled) = self.round_trip(true).await?;
            report.round_trips += 1;
            report.pushed += pushed;
            report.pulled += pulled;
            if self.store.outbox(1).expect("outbox").is_empty() {
                return Ok(report);
            }
        }
    }

    /// One round trip whose response is lost on the way back: the server
    /// commits the request, the device learns nothing and keeps its outbox.
    pub async fn sync_losing_response(&mut self) -> Result<(), SyncError> {
        self.round_trip(false).await.map(|_| ())
    }

    async fn round_trip(&mut self, deliver: bool) -> Result<(usize, usize), SyncError> {
        if !self.online {
            return Err(SyncError::Offline);
        }
        let batch = self.store.outbox(self.batch).expect("outbox");
        let req = SyncRequest {
            api_version: API_VERSION,
            node: self.node(),
            cursor: self.cursor,
            changes: batch.iter().map(|(_, c)| c.clone()).collect(),
            server_id: self.server_id.clone(),
        };
        let resp = post_sync(&self.http, &self.base_url, &self.token, &req).await?;
        if !deliver {
            return Ok((0, 0));
        }
        let now = self.now_ms();
        for c in &resp.changes {
            self.hlc.observe(c.hlc(), now);
        }
        self.state.apply_all(&resp.changes);
        let done = self
            .store
            .apply_response(&resp.server_id, &resp.changes, resp.cursor, self.hlc.last())
            .expect("apply_response");
        if let Some((id, _)) = batch.last() {
            self.store.ack(*id).expect("ack");
        }
        // ADR 0004 amendment: another server database. Its cursor means
        // nothing here, and the store queued the whole state for re-sending.
        if done.server_changed {
            self.resends += 1;
            self.cursor = 0;
        } else {
            self.cursor = resp.cursor;
        }
        if !resp.server_id.is_empty() {
            self.server_id = resp.server_id.clone();
        }
        Ok((batch.len(), resp.changes.len()))
    }

    /// App restart: reopens the database and checks nothing was lost.
    pub fn restart(&mut self) {
        let created = self.created;
        self.store = DeviceStore::open_in_memory().expect("placeholder");
        let reopened = SimDevice::open(
            &self.name,
            self.path.clone(),
            self.clock.clone(),
            self.http.clone(),
            self.base_url.clone(),
            self.token.clone(),
        );
        assert_eq!(
            reopened.state, self.state,
            "{}: state lost on restart",
            self.name
        );
        assert_eq!(
            reopened.cursor, self.cursor,
            "{}: cursor lost on restart",
            self.name
        );
        assert_eq!(
            reopened.server_id, self.server_id,
            "{}: server id lost on restart",
            self.name
        );
        let (skew, online, batch, resends) = (self.skew_ms, self.online, self.batch, self.resends);
        *self = reopened;
        self.skew_ms = skew;
        self.online = online;
        self.batch = batch;
        self.created = created;
        self.resends = resends;
    }
}

/// `OrderKey` writes (one HLC) that put `uuid` at display slot `to`.
fn order_writes(state: &ReplicaState, uuid: &str, to: usize, hlc: Hlc) -> Vec<Change> {
    let ordered: Vec<(String, String)> = state
        .habits()
        .iter()
        .map(|h| {
            let key = state
                .habit(&h.uuid)
                .expect("live habit")
                .order_key
                .value
                .clone();
            (h.uuid.clone(), key)
        })
        .collect();
    plan_move(&ordered, uuid, to)
        .into_iter()
        .map(|(habit, key)| Change::Habit {
            habit,
            field: HabitField::OrderKey(key),
            hlc,
        })
        .collect()
}
