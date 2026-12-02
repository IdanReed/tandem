//! The core's state (ADR 0005 "Model").

use std::collections::{BTreeSet, HashMap};

use habits_domain::list::SortOrder;
use habits_domain::{
    Clock, ComputedHabit, DayOfWeek, EntryList, Habit, HabitType, LocalDate, PaletteColor,
    TargetType, WeekdayList, recompute,
};
use habits_sync::{HlcClock, ReplicaState};

use crate::effects::{AuthSession, ImportStep};
use crate::event::{Event, PlatformInfo, PlatformKind, SettingKey, TimerKind};
use crate::prefs::Prefs;

/// Upstream `MAX_CHECKMARK_COUNT`: days per list row.
pub const MAX_CHECKMARK_COUNT: i32 = 60;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Phase {
    /// Waiting for `App(Start)`.
    #[default]
    Booting,
    /// Loading the replica, preferences and the time.
    Loading,
    Ready,
}

/// The last wall-clock reading from the shell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Now {
    pub epoch_ms: i64,
    pub utc_offset_ms: i32,
}

impl Now {
    /// Upstream `computeToday(hourOffset = midnightDelayHours)`.
    pub fn today(self, midnight_delay_hours: i32) -> LocalDate {
        let local = self.epoch_ms + i64::from(self.utc_offset_ms)
            - i64::from(midnight_delay_hours) * 3_600_000;
        LocalDate::from_unix_time_ms(local)
    }

    /// Milliseconds until the next day starts (with the delay), plus upstream
    /// `MidnightTimer`'s one-second margin.
    pub fn millis_until_tomorrow(self, midnight_delay_hours: i32) -> u64 {
        let local = self.epoch_ms + i64::from(self.utc_offset_ms)
            - i64::from(midnight_delay_hours) * 3_600_000;
        let tomorrow = LocalDate::from_unix_time_ms(local).plus(1).unix_time_ms();
        (tomorrow - local).max(0) as u64 + 1_000
    }
}

/// This install's replica (ADR 0004).
#[derive(Clone, Debug, PartialEq)]
pub struct Replica {
    pub state: ReplicaState,
    pub clock: HlcClock,
    pub cursor: u64,
    /// The server database `cursor` belongs to (empty before the first
    /// response that named one).
    pub server_id: String,
    /// Unacknowledged local changes in the outbox.
    pub outbox_len: usize,
}

impl Default for Replica {
    fn default() -> Self {
        Replica {
            state: ReplicaState::new(),
            clock: HlcClock::new(0),
            cursor: 0,
            server_id: String::new(),
            outbox_len: 0,
        }
    }
}

/// Derived data of one habit (never stored).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HabitData {
    /// Upstream `originalEntries`.
    pub entries: EntryList,
    pub computed: ComputedHabit,
}

/// Live habits in manual order, with their derived data. Rebuilt for the
/// habits a change touched; fully when the clock (today, first weekday)
/// changes.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HabitCache {
    /// Live habits by `(order_key, uuid)`, `position` = index.
    pub habits: Vec<Habit>,
    pub data: HashMap<String, HabitData>,
    pub clock: Option<Clock>,
}

impl HabitCache {
    /// Recompute everything.
    pub fn rebuild(&mut self, state: &ReplicaState, clock: Clock) {
        self.clock = Some(clock);
        self.habits = state.habits();
        self.data = self
            .habits
            .iter()
            .map(|h| (h.uuid.clone(), compute(state, h, clock)))
            .collect();
    }

    /// Refresh the order and recompute `touched` habits.
    pub fn refresh(&mut self, state: &ReplicaState, touched: &BTreeSet<String>) {
        let Some(clock) = self.clock else {
            return;
        };
        self.habits = state.habits();
        let live: BTreeSet<&str> = self.habits.iter().map(|h| h.uuid.as_str()).collect();
        self.data.retain(|uuid, _| live.contains(uuid.as_str()));
        for habit in &self.habits {
            if touched.contains(&habit.uuid) || !self.data.contains_key(&habit.uuid) {
                self.data
                    .insert(habit.uuid.clone(), compute(state, habit, clock));
            }
        }
    }

    pub fn habit(&self, uuid: &str) -> Option<&Habit> {
        self.habits.iter().find(|h| h.uuid == uuid)
    }

    pub fn data(&self, uuid: &str) -> Option<&HabitData> {
        self.data.get(uuid)
    }

    /// Every live habit with its computed data, in manual order.
    pub fn items(&self) -> Vec<(&Habit, &ComputedHabit)> {
        self.habits
            .iter()
            .filter_map(|h| self.data.get(&h.uuid).map(|d| (h, &d.computed)))
            .collect()
    }

    /// Every live habit with its original entries, in manual order.
    pub fn with_entries(&self) -> Vec<(Habit, EntryList)> {
        self.habits
            .iter()
            .map(|h| {
                let entries = self
                    .data
                    .get(&h.uuid)
                    .map(|d| d.entries.clone())
                    .unwrap_or_default();
                (h.clone(), entries)
            })
            .collect()
    }
}

fn compute(state: &ReplicaState, habit: &Habit, clock: Clock) -> HabitData {
    let entries = state.entries(&habit.uuid);
    let computed = recompute(habit, &entries, clock);
    HabitData { entries, computed }
}

/// A screen on the navigation stack.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Route {
    List,
    Detail { uuid: String },
    Edit,
    Settings,
    Intro,
    About,
}

/// A placed widget whose habits are being picked. Not a route: the picker
/// belongs to the launcher's configure step (Android's configure activity,
/// an iOS sheet), which runs beside the app's own screens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WidgetConfiguring {
    pub widget_id: i32,
    pub kind: crate::views::widgets::WidgetKind,
}

/// The list screen's own state (upstream adapter + menu behaviour).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ListState {
    pub sort: SortOrder,
    /// `Some` while the search bar is open.
    pub search: Option<String>,
    /// Selected habits, in selection order (upstream `LinkedList<Long>`).
    pub selection: Vec<String>,
    /// The intro hint on screen, if any.
    pub hint: Option<String>,
}

impl ListState {
    pub fn query(&self) -> &str {
        self.search.as_deref().unwrap_or("")
    }
}

/// The create/edit form (upstream `EditHabitActivity` fields).
#[derive(Clone, Debug, PartialEq)]
pub struct EditForm {
    /// Bumped whenever the form is (re)opened, so shells reset their fields.
    pub form_id: u32,
    /// The habit being edited; `None` when creating.
    pub habit: Option<String>,
    /// The edited habit as the form opened it. Saving writes only the fields
    /// the user changed from it, so another device's edits to the other
    /// fields while the form was open survive.
    pub baseline: Option<Box<Habit>>,
    pub habit_type: HabitType,
    pub color: PaletteColor,
    pub freq_num: i32,
    pub freq_den: i32,
    /// `(hour, minute)`; `None` is upstream's `reminderHour = -1`.
    pub reminder: Option<(i32, i32)>,
    pub reminder_days: WeekdayList,
    pub target_type: TargetType,
    /// Initial text of the fields.
    pub name: String,
    pub question: String,
    pub notes: String,
    pub category: String,
    pub unit: String,
    pub target: String,
    pub name_error: Option<String>,
    pub target_error: Option<String>,
}

/// Who a colour, category or delete dialog applies to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    /// The list selection at the time the dialog opened.
    Habits(Vec<String>),
    /// The edit form.
    EditForm,
}

/// The open dialog (one at a time, like upstream's `dismissCurrentAndShow`).
#[derive(Clone, Debug, PartialEq)]
pub enum Dialog {
    HabitType,
    Checkmark {
        habit: String,
        date: LocalDate,
        value: i32,
        notes: String,
        /// Confetti position of the tap that opened it.
        origin: (f32, f32),
    },
    Number {
        habit: String,
        date: LocalDate,
        /// Upstream `originalValue` (the stored amount / 1000).
        value: f64,
        notes: String,
        /// Confetti position of the tap that opened it.
        origin: (f32, f32),
    },
    Color {
        target: Target,
        selected: PaletteColor,
    },
    Category {
        target: Target,
        current: String,
    },
    RenameCategory {
        old: String,
    },
    ConfirmDelete {
        habits: Vec<String>,
        /// Deleting from the detail screen closes it.
        from_detail: bool,
    },
    Frequency {
        num: i32,
        den: i32,
    },
    NumericalFrequency,
    TargetType,
    Time {
        hour: i32,
        minute: i32,
    },
    Weekdays {
        days: WeekdayList,
    },
    Choice {
        setting: SettingKey,
    },
    /// The sync server URL. `rejected` is the text Save last refused
    /// (shown again, with the reason).
    ServerUrl {
        rejected: Option<String>,
    },
    /// Debug builds: the sign-in server.
    AuthServer,
    ConfirmSignOut,
    /// `SnoozeDelayPickerActivity`.
    SnoozePicker {
        habit: String,
    },
    /// Its "custom" option's time picker.
    SnoozeTime {
        habit: String,
    },
}

/// Values a local edit sets, computed when the event arrives and turned into
/// HLC-stamped changes when the time comes back (ADR 0005).
#[derive(Clone, Debug, PartialEq)]
pub enum Mutation {
    /// Upstream `CreateRepetitionCommand`.
    SetEntry {
        habit: String,
        date: LocalDate,
        value: i32,
        notes: String,
    },
    /// A popup closed with only its notes changed (dismissed, or "Done" on
    /// the notes keyboard): upstream `CreateRepetitionCommand` with the value
    /// the popup opened with. Only the notes register is written, so a value
    /// another device set while the popup was open survives (deviation
    /// core-10).
    SetEntryNotes {
        habit: String,
        date: LocalDate,
        notes: String,
    },
    /// Upstream `CreateHabitCommand`; the uuid is assigned when stamped.
    CreateHabit {
        habit: Box<Habit>,
    },
    /// Upstream `EditHabitCommand`: the fields of `habit` (by uuid). With a
    /// `baseline` (the habit as the edit form opened it), only the fields
    /// where `habit` differs from it are applied to the live habit, so a
    /// field the user left alone keeps any value another device set since;
    /// without one, every field.
    EditHabit {
        habit: Box<Habit>,
        baseline: Option<Box<Habit>>,
    },
    SetArchived {
        habits: Vec<String>,
        archived: bool,
    },
    SetColor {
        habits: Vec<String>,
        color: PaletteColor,
    },
    SetCategory {
        habits: Vec<String>,
        category: String,
    },
    RenameCategory {
        old: String,
        new: String,
    },
    Delete {
        habits: Vec<String>,
    },
    /// Upstream `ReorderHabitCommand`.
    Reorder {
        habit: String,
        reference: Option<String>,
        before: bool,
        category: String,
    },
    Import {
        steps: Vec<ImportStep>,
    },
}

/// One user action's mutations plus what to show once they're applied.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LocalEdit {
    pub mutations: Vec<Mutation>,
    /// Upstream `onCommandFinished` message.
    pub message: Option<String>,
}

impl LocalEdit {
    pub fn new(mutation: Mutation) -> Self {
        LocalEdit {
            mutations: vec![mutation],
            message: None,
        }
    }

    pub fn with_message(mut self, message: impl Into<String>) -> Self {
        self.message = Some(message.into());
        self
    }
}

/// What to do once `Time::Now` answers.
#[derive(Clone, Debug, PartialEq)]
pub enum Pending {
    Startup,
    Refresh,
    Midnight,
    Edit(Box<LocalEdit>),
    ExportDb,
    ExportCsv {
        selected: Vec<String>,
    },
    AutoBackup,
    /// Start this round (dropped if it is no longer the running one).
    Sync(RoundTag),
    /// Reminders are planned from the current wall-clock time.
    Reschedule,
    /// Snooze a reminder for `minutes`, or until the next `at` (hour, minute).
    Snooze {
        habit: String,
        minutes: Option<i32>,
        at: Option<(i32, i32)>,
    },
}

/// Why a `.db` backup goes to the public backup folder.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BackupPurpose {
    /// Upstream `AutoBackup`: on start and resume.
    Auto,
    /// Settings → "Export full backup" (upstream `ExportDBTask`): shared
    /// afterwards.
    Export,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AccountState {
    /// The stored session was read (`Auth::Load` answered).
    pub loaded: bool,
    pub session: Option<AuthSession>,
    pub signing_in: bool,
    /// Between sign-out and the wiped replica's reload: no sign-in may start,
    /// or the old replica's outbox could be pushed to the new account.
    pub signing_out: bool,
    /// Bumped whenever the session changes hands (sign-in, sign-out, expiry,
    /// load); a token refresh keeps it. Sync rounds carry it in their tag.
    pub epoch: u64,
}

/// Why the last sync didn't complete.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SyncProblem {
    /// Transport failure: the server was unreachable.
    Offline,
    /// The server (or the token endpoint) answered with an error.
    Failed(String),
    /// The refresh token was rejected; the user must sign in again.
    SessionExpired,
}

/// Which sync round a reply belongs to. Every step of a round (time, token
/// refresh, outbox read, POST, `ApplyResponse`, `Ack`) carries its round's tag,
/// and a reply is acted on only while that round is still the running one
/// for the same account. A round can end before its replies come back
/// (sign-out, expiry, a failure); a late reply must not merge into, persist
/// to, or end the next round, least of all another account's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RoundTag {
    /// Unique for the core's lifetime (`Model::sync_rounds`).
    pub round: u64,
    /// `AccountState::epoch` when the round started.
    pub account: u64,
}

/// A sync round in progress (ADR 0004 device flow).
#[derive(Clone, Debug, PartialEq)]
pub struct SyncRound {
    pub tag: RoundTag,
    /// The outbox batch being pushed.
    pub batch: Vec<(i64, habits_sync::Change)>,
    /// A 401 already led to a refresh and retry in this round.
    pub retried: bool,
    /// The response's `cursor` as stored (0 when it came from another
    /// server database), between `ApplyResponse` and `Ack`.
    pub cursor: u64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SyncState {
    pub round: Option<SyncRound>,
    /// A trigger arrived while a round was running: run again after it.
    pub again: bool,
    pub problem: Option<SyncProblem>,
    /// Consecutive failed rounds (backoff exponent).
    pub failures: u32,
    pub last_synced_ms: Option<i64>,
}

/// Generation counters for timers (stale expiries are ignored).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Timers {
    pub sync_debounce: u64,
    pub sync_retry: u64,
    pub sync_periodic: u64,
    pub midnight: u64,
}

impl Timers {
    pub fn bump(&mut self, kind: TimerKind) -> u64 {
        let g = self.slot(kind);
        *g += 1;
        *g
    }

    pub fn current(&self, kind: TimerKind) -> u64 {
        match kind {
            TimerKind::SyncDebounce => self.sync_debounce,
            TimerKind::SyncRetry => self.sync_retry,
            TimerKind::SyncPeriodic => self.sync_periodic,
            TimerKind::Midnight => self.midnight,
        }
    }

    fn slot(&mut self, kind: TimerKind) -> &mut u64 {
        match kind {
            TimerKind::SyncDebounce => &mut self.sync_debounce,
            TimerKind::SyncRetry => &mut self.sync_retry,
            TimerKind::SyncPeriodic => &mut self.sync_periodic,
            TimerKind::Midnight => &mut self.midnight,
        }
    }
}

#[derive(Debug)]
pub struct Model {
    pub phase: Phase,
    /// Shell events that arrived before `Ready` (widget and notification
    /// actions on a cold start); replayed once loaded.
    pub queued: Vec<Event>,
    pub platform: Option<PlatformInfo>,
    pub system_dark: bool,
    pub now: Option<Now>,
    pub today: LocalDate,
    pub replica: Replica,
    pub cache: HabitCache,
    pub prefs: Prefs,
    pub nav: Vec<Route>,
    pub list: ListState,
    pub edit: Option<EditForm>,
    pub next_form_id: u32,
    pub dialog: Option<Dialog>,
    /// The detail screen's history editor is open.
    pub history_editor: bool,
    /// The widget whose habit picker is open, if any.
    pub widget_config: Option<WidgetConfiguring>,
    /// The temporary copy of a file being imported.
    pub import_path: Option<String>,
    /// An automatic backup is running (`io_flows::auto_backup`): another
    /// trigger is skipped until its last step answers.
    pub auto_backup_running: bool,
    pub account: AccountState,
    pub sync: SyncState,
    /// Sync rounds started so far. Never reset (sign-out resets `sync`), so a
    /// round id is never reused while a reply to an older round may be out.
    pub sync_rounds: u64,
    pub timers: Timers,
}

impl Default for Model {
    fn default() -> Self {
        Model {
            phase: Phase::default(),
            queued: Vec::new(),
            platform: None,
            system_dark: false,
            now: None,
            today: LocalDate(0),
            replica: Replica::default(),
            cache: HabitCache::default(),
            prefs: Prefs::default(),
            nav: Vec::new(),
            list: ListState::default(),
            edit: None,
            next_form_id: 0,
            dialog: None,
            history_editor: false,
            widget_config: None,
            import_path: None,
            auto_backup_running: false,
            account: AccountState::default(),
            sync: SyncState::default(),
            sync_rounds: 0,
            timers: Timers::default(),
        }
    }
}

impl Model {
    pub fn platform_kind(&self) -> PlatformKind {
        self.platform
            .as_ref()
            .map_or(PlatformKind::Other, |p| p.kind)
    }

    /// A debug build of the shell (`PlatformInfo::debug_build`).
    pub fn is_debug_build(&self) -> bool {
        self.platform.as_ref().is_some_and(|p| p.debug_build)
    }

    pub fn is_24_hour(&self) -> bool {
        self.platform.as_ref().is_some_and(|p| p.is_24_hour)
    }

    pub fn first_weekday(&self) -> DayOfWeek {
        self.prefs.first_weekday()
    }

    /// The preferences B4's view builders read.
    pub fn view_prefs(&self) -> crate::views::ViewPrefs {
        let p = &self.prefs;
        crate::views::ViewPrefs {
            score_spinner_position: p.score_card_spinner_position(),
            bar_bool_spinner_position: p.bar_card_bool_spinner_position(),
            bar_numerical_spinner_position: p.bar_card_numerical_spinner_position(),
            skip_enabled: p.is_skip_enabled(),
            question_marks_enabled: p.are_question_marks_enabled(),
            short_toggle_enabled: p.is_short_toggle_enabled(),
            widget_opacity: p.widget_opacity(),
            use_24_hour_time: self.is_24_hour(),
            sticky_notifications: p.should_make_notifications_sticky(),
            midnight_delay_enabled: p.is_midnight_delay_enabled(),
        }
    }

    /// The local wall-clock time of the last clock reading.
    pub fn now_local(&self) -> Option<crate::views::reminders::LocalDateTime> {
        self.now.map(|n| {
            let t = crate::format::local_date_time(n.epoch_ms, n.utc_offset_ms);
            crate::views::reminders::LocalDateTime::new(t.date, t.hour, t.minute)
        })
    }

    /// The day context for `recompute`.
    pub fn clock(&self) -> Clock {
        Clock::new(self.today, self.first_weekday())
    }

    pub fn top(&self) -> &Route {
        self.nav.last().unwrap_or(&Route::List)
    }

    /// Upstream `ThemeSwitcher.isNightMode`.
    pub fn is_night_mode(&self) -> bool {
        let theme = self.prefs.theme();
        theme == crate::prefs::THEME_DARK
            || (self.system_dark && theme == crate::prefs::THEME_AUTOMATIC)
    }
}
