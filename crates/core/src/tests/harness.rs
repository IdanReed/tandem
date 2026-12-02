//! A fake shell that drives the core end to end in tests: it runs every
//! command, answers Store with an in-memory device store, Time with a fixed
//! clock and Auth from a script, records fire-and-forget effects, and parks
//! timers, HTTP and (by default) imports for the test to resolve.

use std::collections::BTreeMap;

use crux_core::{App, Command, Request};
use crux_http::protocol::{HttpRequest, HttpResponse, HttpResult};
use habits_domain::testing::FixtureHabit;
use habits_domain::{Entry, Habit, LocalDate};
use habits_sync::{Change, HabitField, Hlc, ReplicaState, habit_changes, spread_keys};

use crate::Habits;
use crate::effects::{
    AuthOperation, AuthResult, AuthSession, Effect, IoOperation, IoResult, NotifyOperation,
    PlatformOperation, PlatformResult, Snapshot, StoreOperation, StoreResult, TimeOperation,
    TimeResult, WidgetsOperation,
};
use crate::event::{AppEvent, Event, PlatformInfo, PlatformKind};
use crate::model::Model;
use crate::view_model::ViewModel;

pub const DAY_MS: i64 = 86_400_000;
/// The node id of fixture data (another device).
pub const FIXTURE_NODE: u64 = 99;

/// Noon UTC on `date`.
pub fn noon(date: LocalDate) -> i64 {
    date.unix_time_ms() + DAY_MS / 2
}

/// Upstream tests' "today": 2015-01-25.
pub fn upstream_today() -> LocalDate {
    LocalDate::from_ymd(2015, 1, 25)
}

/// An in-memory `DeviceStore`.
#[derive(Clone, Debug)]
pub struct FakeStore {
    pub node: u64,
    pub last_hlc: Hlc,
    pub cursor: u64,
    pub server_id: String,
    pub state: ReplicaState,
    pub outbox: Vec<(i64, Change)>,
    pub next_id: i64,
    pub prefs: BTreeMap<String, String>,
    /// Every operation fails (an unusable database).
    pub broken: bool,
}

impl Default for FakeStore {
    fn default() -> Self {
        FakeStore {
            node: 0x0123_4567_89ab_cdef,
            last_hlc: Hlc::ZERO,
            cursor: 0,
            server_id: String::new(),
            state: ReplicaState::new(),
            outbox: Vec::new(),
            next_id: 1,
            prefs: BTreeMap::new(),
            broken: false,
        }
    }
}

impl FakeStore {
    pub fn handle(&mut self, op: &StoreOperation) -> StoreResult {
        if self.broken {
            return StoreResult::Error("broken".to_owned());
        }
        match op {
            StoreOperation::Load { pref_keys } => self.load(pref_keys),
            StoreOperation::ApplyLocal { changes, last_hlc } => {
                self.state.apply_all(changes);
                for c in changes {
                    self.outbox.push((self.next_id, c.clone()));
                    self.next_id += 1;
                }
                self.last_hlc = *last_hlc;
                StoreResult::Done
            }
            StoreOperation::Outbox { limit } => {
                StoreResult::Outbox(self.outbox.iter().take(*limit).cloned().collect())
            }
            StoreOperation::Ack { up_to } => {
                self.outbox.retain(|(id, _)| id > up_to);
                StoreResult::Done
            }
            StoreOperation::ApplyRemote {
                changes,
                cursor,
                last_hlc,
            } => {
                self.state.apply_all(changes);
                self.cursor = *cursor;
                self.last_hlc = *last_hlc;
                StoreResult::Done
            }
            // `DeviceStore::apply_response`.
            StoreOperation::ApplyResponse {
                server_id,
                changes,
                cursor,
                last_hlc,
            } => {
                self.state.apply_all(changes);
                if habits_sync::server_changed(&self.server_id, server_id) {
                    self.cursor = 0;
                    for c in self.state.to_changes() {
                        self.outbox.push((self.next_id, c));
                        self.next_id += 1;
                    }
                } else {
                    self.cursor = *cursor;
                }
                if !server_id.is_empty() {
                    self.server_id = server_id.clone();
                }
                self.last_hlc = *last_hlc;
                StoreResult::Done
            }
            StoreOperation::SetPref { key, value } => {
                self.prefs.insert(key.clone(), value.clone());
                StoreResult::Done
            }
            StoreOperation::Reset { pref_keys } => {
                self.state = ReplicaState::new();
                self.outbox.clear();
                self.cursor = 0;
                self.server_id.clear();
                self.last_hlc = Hlc::ZERO;
                self.node += 1;
                self.load(pref_keys)
            }
        }
    }

    fn load(&self, pref_keys: &[String]) -> StoreResult {
        StoreResult::Loaded(Box::new(Snapshot {
            node: self.node,
            last_hlc: self.last_hlc,
            cursor: self.cursor,
            server_id: self.server_id.clone(),
            state: self.state.clone(),
            outbox_len: self.outbox.len(),
            prefs: pref_keys
                .iter()
                .filter_map(|k| self.prefs.get(k).map(|v| (k.clone(), v.clone())))
                .collect(),
        }))
    }

    /// Writes habits (in this order) with their original entries, as another
    /// device would have.
    pub fn seed(&mut self, habits: &[(Habit, Vec<Entry>)], wall_ms: i64) {
        let keys = spread_keys(habits.len());
        for (i, ((habit, entries), key)) in habits.iter().zip(keys).enumerate() {
            let hlc = Hlc {
                wall_ms,
                counter: i as u32,
                node: FIXTURE_NODE,
            };
            let mut changes = habit_changes(None, habit, hlc);
            changes.push(Change::Habit {
                habit: habit.uuid.clone(),
                field: HabitField::OrderKey(key),
                hlc,
            });
            for e in entries {
                changes.push(Change::EntryValue {
                    habit: habit.uuid.clone(),
                    day: e.date,
                    value: e.value,
                    hlc,
                });
                if !e.notes.is_empty() {
                    changes.push(Change::EntryNotes {
                        habit: habit.uuid.clone(),
                        day: e.date,
                        notes: e.notes.clone(),
                        hlc,
                    });
                }
            }
            self.state.apply_all(&changes);
        }
    }
}

type IoHandler = Box<dyn FnMut(&IoOperation) -> Option<IoResult>>;

/// The default Io answers: no backups yet, writes succeed, deletes succeed;
/// imports are parked.
pub fn default_io(op: &IoOperation) -> Option<IoResult> {
    match op {
        IoOperation::ListBackups { .. } => Some(IoResult::Backups(Vec::new())),
        IoOperation::Delete { .. } => Some(IoResult::Done),
        IoOperation::ExportLoopDb { path, .. } | IoOperation::ExportCsv { path, .. } => {
            Some(IoResult::Written { path: path.clone() })
        }
        IoOperation::ImportLoopDb { .. } => None,
    }
}

type FolderHandler = Box<dyn FnMut(&PlatformOperation) -> Option<PlatformResult>>;

/// The default public-folder answers: the picker is cancelled, the folder is
/// empty, writes and deletes succeed.
pub fn default_folder(op: &PlatformOperation) -> Option<PlatformResult> {
    Some(match op {
        PlatformOperation::PickFolder => PlatformResult::Picked { folder: None },
        PlatformOperation::ListFolder { .. } => PlatformResult::Files { files: Vec::new() },
        _ => PlatformResult::Done,
    })
}

/// The platform operations the shell answers.
fn is_platform_request(op: &PlatformOperation) -> bool {
    matches!(
        op,
        PlatformOperation::PickFolder
            | PlatformOperation::ListFolder { .. }
            | PlatformOperation::WriteToFolder { .. }
            | PlatformOperation::DeleteFromFolder { .. }
    )
}

pub struct Shell {
    pub app: Habits,
    pub model: Model,
    pub now_ms: i64,
    pub utc_offset_ms: i32,
    pub platform: PlatformInfo,
    pub store: FakeStore,
    /// Every Store operation, in the order the core issued them.
    pub store_log: Vec<StoreOperation>,
    commands: Vec<Command<Effect, Event>>,
    pub timers: Vec<(u64, Request<TimeOperation>)>,
    pub http: Vec<Request<HttpRequest>>,
    pub io: Vec<Request<IoOperation>>,
    pub io_log: Vec<IoOperation>,
    pub io_handler: IoHandler,
    /// What `Auth::Load` answers.
    pub stored_session: Option<AuthSession>,
    /// What `Auth::SignIn` answers.
    pub sign_in_result: AuthResult,
    pub auth_log: Vec<AuthOperation>,
    /// Park `Auth::SignOut` instead of answering it (a slow keystore).
    pub park_sign_out: bool,
    /// Park `Auth::Load` instead of answering it (a slow keystore at start).
    pub park_auth_load: bool,
    pub parked_auth: Vec<Request<AuthOperation>>,
    /// Every platform operation, answered ones included.
    pub platform_log: Vec<PlatformOperation>,
    /// Answers the folder requests; `None` parks one in `parked_platform`.
    pub folder_handler: FolderHandler,
    pub parked_platform: Vec<Request<PlatformOperation>>,
    pub notify_log: Vec<NotifyOperation>,
    pub widgets_log: Vec<WidgetsOperation>,
    pub renders: usize,
}

impl Default for Shell {
    fn default() -> Self {
        Self::new()
    }
}

impl Shell {
    pub fn new() -> Self {
        Shell {
            app: Habits,
            model: Model::default(),
            now_ms: noon(upstream_today()),
            utc_offset_ms: 0,
            platform: PlatformInfo {
                kind: PlatformKind::Android,
                files_dir: "/data/files".to_owned(),
                cache_dir: "/data/cache".to_owned(),
                system_dark: false,
                is_24_hour: false,
                locale_first_weekday: 1,
                app_version: "0.1.0".to_owned(),
                debug_build: false,
            },
            store: FakeStore::default(),
            store_log: Vec::new(),
            commands: Vec::new(),
            timers: Vec::new(),
            http: Vec::new(),
            io: Vec::new(),
            io_log: Vec::new(),
            io_handler: Box::new(default_io),
            stored_session: None,
            sign_in_result: AuthResult::Cancelled,
            auth_log: Vec::new(),
            park_sign_out: false,
            park_auth_load: false,
            parked_auth: Vec::new(),
            platform_log: Vec::new(),
            folder_handler: Box::new(default_folder),
            parked_platform: Vec::new(),
            notify_log: Vec::new(),
            widgets_log: Vec::new(),
            renders: 0,
        }
    }

    /// Seeds fixture habits (upstream `habitList.add`, in order).
    pub fn with_fixtures(mut self, habits: &[&FixtureHabit]) -> Self {
        let data: Vec<(Habit, Vec<Entry>)> = habits
            .iter()
            .map(|h| (h.habit.clone(), h.original_entries.get_known()))
            .collect();
        self.store.seed(&data, self.now_ms - DAY_MS);
        self
    }

    pub fn with_pref(mut self, key: &str, value: &str) -> Self {
        self.store.prefs.insert(key.to_owned(), value.to_owned());
        self
    }

    /// A launch that isn't the first (no intro, no first-run hint reset).
    pub fn not_first_run(self) -> Self {
        self.with_pref(crate::prefs::keys::FIRST_RUN, "false")
    }

    /// `App(Start)`, with everything that follows settled.
    pub fn start(mut self) -> Self {
        let platform = self.platform.clone();
        self.send(Event::App(AppEvent::Start { platform }));
        self
    }

    pub fn send(&mut self, event: Event) {
        let command = self.app.update(event, &mut self.model);
        self.commands.push(command);
        self.settle();
    }

    /// Sends every event before running any command: they all arrive
    /// before the first effect is answered (e.g. `Foreground` while the
    /// store is still loading).
    pub fn send_together(&mut self, events: Vec<Event>) {
        for event in events {
            let command = self.app.update(event, &mut self.model);
            self.commands.push(command);
        }
        self.settle();
    }

    /// A launch with UI: `Start`, then the `Foreground` both shells send
    /// when the app comes to the screen.
    pub fn launch(mut self) -> Self {
        let platform = self.platform.clone();
        self.send_together(vec![
            Event::App(AppEvent::Start { platform }),
            Event::App(AppEvent::Foreground),
        ]);
        self
    }

    pub fn view(&self) -> ViewModel {
        self.app.view(&self.model)
    }

    /// Runs every command until nothing but parked requests remain.
    pub fn settle(&mut self) {
        for _ in 0..10_000 {
            let mut effects = Vec::new();
            let mut events = Vec::new();
            for command in &mut self.commands {
                effects.extend(command.effects());
                events.extend(command.events());
            }
            self.commands.retain_mut(|c| !c.is_done());
            if effects.is_empty() && events.is_empty() {
                return;
            }
            for effect in effects {
                self.handle(effect);
            }
            for event in events {
                let command = self.app.update(event, &mut self.model);
                self.commands.push(command);
            }
        }
        panic!("the core did not settle");
    }

    fn handle(&mut self, effect: Effect) {
        match effect {
            Effect::Render(_) => self.renders += 1,
            Effect::Store(mut request) => {
                self.store_log.push(request.operation.clone());
                let output = self.store.handle(&request.operation);
                request.resolve(output).expect("store request resolves");
            }
            Effect::Time(mut request) => match request.operation {
                TimeOperation::Now => request
                    .resolve(TimeResult::Now {
                        epoch_ms: self.now_ms,
                        utc_offset_ms: self.utc_offset_ms,
                    })
                    .expect("time request resolves"),
                TimeOperation::After { millis } => self.timers.push((millis, request)),
            },
            Effect::Http(request) => self.http.push(request),
            Effect::Io(mut request) => {
                self.io_log.push(request.operation.clone());
                match (self.io_handler)(&request.operation) {
                    Some(output) => request.resolve(output).expect("io request resolves"),
                    None => self.io.push(request),
                }
            }
            Effect::Auth(mut request) => {
                self.auth_log.push(request.operation.clone());
                if (self.park_sign_out && request.operation == AuthOperation::SignOut)
                    || (self.park_auth_load && request.operation == AuthOperation::Load)
                {
                    self.parked_auth.push(request);
                    return;
                }
                let output = match &request.operation {
                    AuthOperation::Load => AuthResult::Session {
                        session: self.stored_session.clone(),
                    },
                    AuthOperation::SignIn { .. } => {
                        if let AuthResult::Session { session } = &self.sign_in_result {
                            self.stored_session.clone_from(session);
                        }
                        self.sign_in_result.clone()
                    }
                    AuthOperation::Store { session } => {
                        self.stored_session = Some(session.clone());
                        AuthResult::Done
                    }
                    AuthOperation::SignOut => {
                        self.stored_session = None;
                        AuthResult::Done
                    }
                };
                request.resolve(output).expect("auth request resolves");
            }
            Effect::Notify(request) => self.notify_log.push(request.operation),
            Effect::Platform(mut request) => {
                self.platform_log.push(request.operation.clone());
                if is_platform_request(&request.operation) {
                    match (self.folder_handler)(&request.operation) {
                        Some(output) => request.resolve(output).expect("platform request resolves"),
                        None => self.parked_platform.push(request),
                    }
                }
            }
            Effect::Widgets(request) => self.widgets_log.push(request.operation),
        }
    }

    /// Fires every pending timer (all elapse), then settles.
    pub fn fire_timers(&mut self) {
        for (_, mut request) in std::mem::take(&mut self.timers) {
            request
                .resolve(TimeResult::Elapsed)
                .expect("timer resolves");
        }
        self.settle();
    }

    /// Fires the pending timers with exactly this duration.
    pub fn fire_timers_of(&mut self, millis: u64) {
        let (due, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut self.timers)
            .into_iter()
            .partition(|(m, _)| *m == millis);
        self.timers = rest;
        for (_, mut request) in due {
            request
                .resolve(TimeResult::Elapsed)
                .expect("timer resolves");
        }
        self.settle();
    }

    /// Answers every parked HTTP request with `respond`, then settles.
    pub fn resolve_http(&mut self, mut respond: impl FnMut(&HttpRequest) -> HttpResult) {
        for mut request in std::mem::take(&mut self.http) {
            let output = respond(&request.operation);
            request.resolve(output).expect("http request resolves");
        }
        self.settle();
    }

    /// Answers the parked `Auth::SignOut` requests, then settles.
    pub fn finish_sign_out(&mut self) {
        for mut request in std::mem::take(&mut self.parked_auth) {
            self.stored_session = None;
            request
                .resolve(AuthResult::Done)
                .expect("auth request resolves");
        }
        self.settle();
    }

    /// Answers the parked `Auth::Load` requests with the stored session,
    /// then settles.
    pub fn finish_auth_load(&mut self) {
        self.park_auth_load = false;
        for mut request in std::mem::take(&mut self.parked_auth) {
            assert_eq!(request.operation, AuthOperation::Load);
            request
                .resolve(AuthResult::Session {
                    session: self.stored_session.clone(),
                })
                .expect("auth request resolves");
        }
        self.settle();
    }

    /// Answers every parked Io request with `respond`, then settles.
    pub fn resolve_io(&mut self, mut respond: impl FnMut(&IoOperation) -> IoResult) {
        for mut request in std::mem::take(&mut self.io) {
            let output = respond(&request.operation);
            request.resolve(output).expect("io request resolves");
        }
        self.settle();
    }

    /// Answers every parked platform request with `respond`, then settles.
    pub fn resolve_platform(
        &mut self,
        mut respond: impl FnMut(&PlatformOperation) -> PlatformResult,
    ) {
        for mut request in std::mem::take(&mut self.parked_platform) {
            let output = respond(&request.operation);
            request.resolve(output).expect("platform request resolves");
        }
        self.settle();
    }

    // ── queries ──

    pub fn uuid_of(&self, name: &str) -> String {
        self.model
            .cache
            .habits
            .iter()
            .find(|h| h.name == name)
            .unwrap_or_else(|| panic!("no habit named {name:?}"))
            .uuid
            .clone()
    }

    pub fn habit(&self, uuid: &str) -> Habit {
        self.model
            .cache
            .habit(uuid)
            .unwrap_or_else(|| panic!("no live habit {uuid}"))
            .clone()
    }

    pub fn computed(&self, uuid: &str, date: LocalDate) -> Entry {
        self.model
            .cache
            .data(uuid)
            .expect("habit data")
            .computed
            .computed_entries
            .get(date)
    }

    pub fn original(&self, uuid: &str, date: LocalDate) -> Entry {
        self.model
            .cache
            .data(uuid)
            .expect("habit data")
            .entries
            .get(date)
    }

    pub fn today(&self) -> LocalDate {
        self.model.today
    }

    /// Habit names in manual (position) order.
    pub fn names_by_position(&self) -> Vec<String> {
        self.model
            .cache
            .habits
            .iter()
            .map(|h| h.name.clone())
            .collect()
    }

    pub fn messages(&self) -> Vec<String> {
        self.platform_log
            .iter()
            .filter_map(|p| match p {
                PlatformOperation::ShowMessage { text } => Some(text.clone()),
                _ => None,
            })
            .collect()
    }

    pub fn take_platform(&mut self) -> Vec<PlatformOperation> {
        std::mem::take(&mut self.platform_log)
    }
}

/// An HTTP response with a JSON body.
pub fn json_response(status: u16, body: &impl serde::Serialize) -> HttpResult {
    HttpResult::Ok(HttpResponse::status(status).json(body).build())
}

/// An HTTP response with a text body.
pub fn status_response(status: u16) -> HttpResult {
    HttpResult::Ok(HttpResponse::status(status).build())
}
