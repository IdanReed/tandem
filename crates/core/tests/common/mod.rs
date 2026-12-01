//! A fake shell driving the core through its public API only (`update`,
//! `view` and the effects), for the M4 time and performance tests.
//!
//! - Time comes from a simulated clock in a simulated [`tz::Zone`]: `Now` is
//!   answered with the zone's UTC offset at that instant, as the Android
//!   shell does with `TimeZone.getDefault().getOffset(now)`.
//! - Timers (`Time::After`) are parked and fire when [`Shell::advance_to`]
//!   moves the clock past them.
//! - `Notify::Schedule` becomes alarms the way `docs/core.md` asks a shell to
//!   resolve them (gap → end of the gap, overlap → first occurrence); an
//!   alarm that comes due sends `ReminderDue`, and `Notify::Show` is a
//!   notification the user sees.
//! - Store is an in-memory replica; Io answers as an empty backup folder.

#![allow(dead_code)]

pub mod perf;
pub mod tz;

#[path = "../../../domain/tests/dataset/mod.rs"]
pub mod dataset;

use std::collections::BTreeMap;

use crux_core::{App, Command, Request};
use habits_core::effects::{
    AuthOperation, AuthResult, Effect, IoOperation, IoResult, NotifyOperation, PlatformOperation,
    Snapshot, StoreOperation, StoreResult, TimeOperation, TimeResult, WidgetsOperation,
};
use habits_core::event::{AppEvent, NotificationEvent, PlatformInfo, PlatformKind};
use habits_core::model::Phase;
use habits_core::view_model::{HabitRowVm, ListRowVm};
use habits_core::views::reminders::ReminderSchedule;
use habits_core::{Event, Habits, Model, ViewModel};
use habits_domain::{Entry, Habit, LocalDate};
use habits_sync::{Change, HabitField, Hlc, ReplicaState, habit_changes, spread_keys};

use tz::Zone;

/// Another device's node id (seeded data).
pub const FIXTURE_NODE: u64 = 99;
/// How long the shell takes to deliver an alarm to the core.
pub const ALARM_LATENCY_MS: i64 = 50;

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
    /// What the next `Load` answers, prepared ahead (so timing a startup
    /// doesn't time the fake store copying its replica).
    pub preloaded: Option<Snapshot>,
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
            preloaded: None,
        }
    }
}

impl FakeStore {
    pub fn handle(&mut self, op: &StoreOperation) -> StoreResult {
        match op {
            StoreOperation::Load { pref_keys } | StoreOperation::Reset { pref_keys } => {
                let snapshot = match self.preloaded.take() {
                    Some(snapshot) => snapshot,
                    None => self.snapshot(pref_keys),
                };
                StoreResult::Loaded(Box::new(snapshot))
            }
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
            StoreOperation::ApplyResponse {
                server_id,
                changes,
                cursor,
                last_hlc,
            } => {
                self.state.apply_all(changes);
                self.cursor = *cursor;
                self.server_id.clone_from(server_id);
                self.last_hlc = *last_hlc;
                StoreResult::Done
            }
            StoreOperation::SetPref { key, value } => {
                self.prefs.insert(key.clone(), value.clone());
                StoreResult::Done
            }
        }
    }

    pub fn snapshot(&self, pref_keys: &[String]) -> Snapshot {
        Snapshot {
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
        }
    }

    /// Habits (in this order) with their original entries, written by
    /// another device.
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

/// What the shell does with an alarm whose instant is already past when the
/// schedule arrives.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PastAlarms {
    /// `docs/core.md`: drop it.
    Drop,
    /// What `AlarmManager` does with a past trigger time: fire right away.
    FireNow,
}

/// An exact alarm the shell set from `Notify::Schedule`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Alarm {
    pub at_ms: i64,
    pub uuid: String,
    pub day: i32,
    pub snoozed: bool,
}

/// A notification the user saw (`Notify::Show`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shown {
    pub uuid: String,
    pub day: i32,
    pub at_ms: i64,
}

pub struct Timer {
    pub due_ms: i64,
    pub millis: u64,
    request: Request<TimeOperation>,
}

pub struct Shell {
    pub app: Habits,
    pub model: Model,
    pub now_ms: i64,
    pub zone: Zone,
    pub platform: PlatformInfo,
    pub store: FakeStore,
    commands: Vec<Command<Effect, Event>>,
    pub timers: Vec<Timer>,
    pub alarms: Vec<Alarm>,
    pub past_alarms: PastAlarms,
    pub shown: Vec<Shown>,
    pub schedules: Vec<ReminderSchedule>,
    pub store_log: Vec<StoreOperation>,
    pub platform_log: Vec<PlatformOperation>,
    /// Widget updates received (payloads are dropped).
    pub widget_updates: usize,
    pub renders: usize,
    /// Keep every `Notify::Schedule` (off for perf runs).
    pub keep_schedules: bool,
    /// Keep every Store operation (off for perf runs).
    pub keep_store_log: bool,
}

impl Shell {
    pub fn new(zone: Zone, now_ms: i64) -> Self {
        Shell {
            app: Habits,
            model: Model::default(),
            now_ms,
            zone,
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
            commands: Vec::new(),
            timers: Vec::new(),
            alarms: Vec::new(),
            past_alarms: PastAlarms::Drop,
            shown: Vec::new(),
            schedules: Vec::new(),
            store_log: Vec::new(),
            platform_log: Vec::new(),
            widget_updates: 0,
            renders: 0,
            keep_schedules: true,
            keep_store_log: true,
        }
    }

    /// At the local wall-clock time `date` `hour:minute` in `zone`.
    pub fn at_local(zone: Zone, date: LocalDate, hour: i32, minute: i32) -> Self {
        Self::new(zone, zone.instant(date, hour, minute))
    }

    pub fn with_habits(mut self, habits: &[(Habit, Vec<Entry>)]) -> Self {
        self.store.seed(habits, self.now_ms - tz::DAY);
        self
    }

    pub fn with_pref(mut self, key: &str, value: &str) -> Self {
        self.store.prefs.insert(key.to_owned(), value.to_owned());
        self
    }

    /// A launch that isn't the first (no intro).
    pub fn not_first_run(self) -> Self {
        self.with_pref(habits_core::prefs::keys::FIRST_RUN, "false")
    }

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

    /// Sends `event` and runs its effects only until the core is ready (the
    /// first real ViewModel); the rest stays queued for [`Shell::settle`].
    pub fn send_until_ready(&mut self, event: Event) {
        let command = self.app.update(event, &mut self.model);
        self.commands.push(command);
        self.run(|model| model.phase == Phase::Ready);
    }

    pub fn view(&self) -> ViewModel {
        self.app.view(&self.model)
    }

    /// Runs every command until nothing but parked requests remain.
    pub fn settle(&mut self) {
        self.run(|_| false);
    }

    fn run(&mut self, stop: impl Fn(&Model) -> bool) {
        for _ in 0..100_000 {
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
                if stop(&self.model) {
                    return;
                }
            }
        }
        panic!("the core did not settle");
    }

    fn handle(&mut self, effect: Effect) {
        match effect {
            Effect::Render(_) => self.renders += 1,
            Effect::Store(mut request) => {
                if self.keep_store_log {
                    self.store_log.push(request.operation.clone());
                }
                let output = self.store.handle(&request.operation);
                request.resolve(output).expect("store request resolves");
            }
            Effect::Time(mut request) => match request.operation {
                TimeOperation::Now => request
                    .resolve(TimeResult::Now {
                        epoch_ms: self.now_ms,
                        utc_offset_ms: self.zone.offset_at(self.now_ms),
                    })
                    .expect("time request resolves"),
                TimeOperation::After { millis } => self.timers.push(Timer {
                    due_ms: self.now_ms + millis as i64,
                    millis,
                    request,
                }),
            },
            Effect::Http(_) => {}
            Effect::Io(mut request) => {
                let output = match &request.operation {
                    IoOperation::ListBackups { .. } => IoResult::Backups(Vec::new()),
                    IoOperation::ExportLoopDb { path, .. }
                    | IoOperation::ExportCsv { path, .. } => {
                        IoResult::Written { path: path.clone() }
                    }
                    IoOperation::Delete { .. } => IoResult::Done,
                    IoOperation::ImportLoopDb { .. } => IoResult::Failed("no files".to_owned()),
                };
                request.resolve(output).expect("io request resolves");
            }
            Effect::Auth(mut request) => {
                let output = match request.operation {
                    AuthOperation::Load => AuthResult::Session { session: None },
                    AuthOperation::SignIn { .. } => AuthResult::Cancelled,
                    AuthOperation::Store { .. } | AuthOperation::SignOut => AuthResult::Done,
                };
                request.resolve(output).expect("auth request resolves");
            }
            Effect::Notify(request) => match request.operation {
                NotifyOperation::Schedule { schedule } => {
                    self.set_alarms(&schedule);
                    if self.keep_schedules {
                        self.schedules.push(schedule);
                    }
                }
                NotifyOperation::Show { notification } => self.shown.push(Shown {
                    uuid: notification.uuid,
                    day: notification.day,
                    at_ms: self.now_ms,
                }),
                NotifyOperation::Cancel { .. } => {}
            },
            Effect::Platform(request) => self.platform_log.push(request.operation),
            Effect::Widgets(request) => {
                let WidgetsOperation::Update { .. } = request.operation;
                self.widget_updates += 1;
            }
        }
    }

    /// Replaces every alarm with the schedule's fires (Android).
    fn set_alarms(&mut self, schedule: &ReminderSchedule) {
        self.alarms = schedule
            .fires
            .iter()
            .filter_map(|f| {
                let at_ms = self
                    .zone
                    .instant(LocalDate(f.at.day), f.at.hour, f.at.minute);
                let at_ms = if at_ms > self.now_ms {
                    at_ms
                } else {
                    match self.past_alarms {
                        PastAlarms::Drop => return None,
                        PastAlarms::FireNow => self.now_ms,
                    }
                };
                Some(Alarm {
                    at_ms,
                    uuid: f.uuid.clone(),
                    day: f.at.day,
                    snoozed: f.snoozed,
                })
            })
            .collect();
    }

    /// Moves the clock to `target_ms`, firing every timer and alarm that comes
    /// due on the way, in time order.
    pub fn advance_to(&mut self, target_ms: i64) {
        for _ in 0..1_000_000 {
            let timer = self
                .timers
                .iter()
                .enumerate()
                .min_by_key(|(_, t)| t.due_ms)
                .map(|(i, t)| (t.due_ms, i));
            let alarm = self
                .alarms
                .iter()
                .enumerate()
                .min_by_key(|(_, a)| a.at_ms)
                .map(|(i, a)| (a.at_ms, i));
            match (timer, alarm) {
                (Some((due, i)), a) if due <= target_ms && a.is_none_or(|(at, _)| due <= at) => {
                    self.now_ms = self.now_ms.max(due);
                    let mut timer = self.timers.remove(i);
                    timer
                        .request
                        .resolve(TimeResult::Elapsed)
                        .expect("timer resolves");
                    self.settle();
                }
                (_, Some((at, i))) if at <= target_ms => {
                    self.now_ms = self.now_ms.max(at) + ALARM_LATENCY_MS;
                    let alarm = self.alarms.remove(i);
                    self.send(Event::Notification(NotificationEvent::ReminderDue {
                        habit: alarm.uuid,
                        date: alarm.day,
                    }));
                }
                _ => {
                    self.now_ms = self.now_ms.max(target_ms);
                    return;
                }
            }
        }
        panic!("timers or alarms keep firing without the clock moving");
    }

    pub fn advance_by(&mut self, millis: i64) {
        self.advance_to(self.now_ms + millis);
    }

    /// Jumps the clock without firing anything (the phone slept, or the
    /// user changed the time zone), then tells the core the app is in front.
    pub fn foreground_at(&mut self, now_ms: i64) {
        self.now_ms = now_ms;
        self.send(Event::App(AppEvent::Foreground));
    }

    // ── queries ──

    pub fn today(&self) -> LocalDate {
        self.model.today
    }

    /// The local wall-clock ms of the simulated clock.
    pub fn local_ms(&self) -> i64 {
        self.zone.local(self.now_ms)
    }

    pub fn habit_rows(&self) -> Vec<HabitRowVm> {
        self.view()
            .list
            .rows
            .into_iter()
            .filter_map(|r| match r {
                ListRowVm::Habit(h) => Some(h),
                ListRowVm::Category { .. } => None,
            })
            .collect()
    }

    pub fn row(&self, uuid: &str) -> Option<HabitRowVm> {
        self.habit_rows().into_iter().find(|r| r.uuid == uuid)
    }

    /// Notifications shown for `uuid`, by local date of their day.
    pub fn shown_for(&self, uuid: &str) -> Vec<&Shown> {
        self.shown.iter().filter(|s| s.uuid == uuid).collect()
    }

    /// The local entries the core stored for `uuid` (`Store::ApplyLocal`).
    pub fn local_entry_changes(&self, uuid: &str) -> Vec<(LocalDate, i32)> {
        self.store
            .outbox
            .iter()
            .filter_map(|(_, c)| match c {
                Change::EntryValue {
                    habit, day, value, ..
                } if habit == uuid => Some((*day, *value)),
                _ => None,
            })
            .collect()
    }
}
