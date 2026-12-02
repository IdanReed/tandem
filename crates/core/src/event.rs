//! Events: what the shell sends (grouped per screen), plus internal events
//! the core sends itself while a multi-step flow progresses (ADR 0005).
//!
//! Text the user types stays in the shell until an action: forms and dialogs
//! send their text with the button that submits it. Dates are days since
//! 2000-01-01 (`LocalDate`), habits are uuids.

use facet::Facet;
use serde::{Deserialize, Serialize};

use crate::effects::{AuthResult, IoResult, PlatformResult, StoreResult, TimeResult};
use crate::model::{BackupPurpose, Pending, RoundTag};
use crate::sync::{HttpOutcome, TokenResponse};
use crate::views::show::ShowMenuAction;
use crate::views::widgets::WidgetKind;

#[derive(Facet, Serialize, Deserialize, Debug)]
#[repr(C)]
pub enum Event {
    App(AppEvent),
    List(ListEvent),
    Dialog(DialogEvent),
    Edit(EditEvent),
    Detail(DetailEvent),
    Settings(SettingsEvent),
    /// The file picker's answer (`Import` is a Swift keyword).
    ImportData(ImportEvent),
    Notification(NotificationEvent),
    Widget(WidgetEvent),
    Intro(IntroEvent),

    // ── internal: last, so shell-visible variant indices never shift ──
    #[serde(skip)]
    #[facet(skip)]
    Internal(#[facet(opaque)] Box<Internal>),
}

impl Event {
    pub(crate) fn internal(internal: Internal) -> Self {
        Event::Internal(Box::new(internal))
    }
}

/// What the shell knows about its platform, sent once with `Start`.
#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct PlatformInfo {
    pub kind: PlatformKind,
    /// App-private directory for backups (`<files>/Backups`) and exports.
    pub files_dir: String,
    /// App cache directory (import copies, shared exports).
    pub cache_dir: String,
    pub system_dark: bool,
    /// The device's 24-hour clock setting.
    pub is_24_hour: bool,
    /// The locale's first day of the week: 1 = Sunday … 7 = Saturday.
    pub locale_first_weekday: i32,
    /// The app's version name, for the About screen.
    pub app_version: String,
    /// A debug build: Settings offers the sign-in server (for dev-oidc and
    /// the end-to-end tests, PLAN §4's debug issuer override).
    pub debug_build: bool,
}

#[derive(Facet, Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C)]
pub enum PlatformKind {
    Android,
    Ios,
    Other,
}

#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq)]
#[repr(C)]
pub enum AppEvent {
    /// Sent once when the shell creates the core.
    Start {
        platform: PlatformInfo,
    },
    /// The app came to the foreground (upstream `onResume`).
    Foreground,
    SystemThemeChanged {
        dark: bool,
    },
    /// System back: closes the dialog, search or selection, else pops a
    /// screen. Ignored at the root (the shell exits when
    /// `ViewModel.back_exits_app`).
    Back,
    /// Manual or background (WorkManager / BGAppRefresh) sync. Before the
    /// core has loaded it is queued; the round starts once the account has
    /// loaded (`SyncStateVm::Loading` until then), if signed in.
    SyncRequested,
}

#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq)]
#[repr(C)]
pub enum ListEvent {
    HabitClicked {
        uuid: String,
    },
    HabitLongPressed {
        uuid: String,
    },
    CategoryLongPressed {
        name: String,
    },
    /// A checkmark or number button tapped; `x`, `y` are window coordinates
    /// for the confetti (0, 0 when unknown).
    CellTapped {
        uuid: String,
        date: i32,
        x: f32,
        y: f32,
    },
    CellLongPressed {
        uuid: String,
        date: i32,
        x: f32,
        y: f32,
    },
    /// Drag-and-drop finished: the row at `from` (index into
    /// `ListVm.rows`) was dropped at `to`.
    Reorder {
        from: u32,
        to: u32,
    },
    CreateHabit,
    OpenSettings,
    OpenHelp,
    OpenAbout,
    ToggleNightMode,
    ToggleShowArchived,
    ToggleShowCompleted,
    SortManually,
    SortByName,
    SortByColor,
    SortByScore,
    SortByStatus,
    OpenSearch,
    SearchChanged {
        query: String,
    },
    CloseSearch,
    EditSelected,
    ArchiveSelected,
    UnarchiveSelected,
    ChangeColorOfSelected,
    CategorizeSelected,
    DeleteSelected,
    /// Developer mode: show the reminder of each selected habit now.
    NotifySelected,
    ClearSelection,
    HintDismissed,
}

/// The checkmark popup's buttons (`CheckmarkDialog`).
#[derive(Facet, Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C)]
pub enum CheckmarkChoice {
    Yes,
    No,
    Skip,
    Unknown,
    /// "Done" on the notes keyboard: keeps the value, saves the notes.
    KeepValue,
}

/// The frequency picker's radio buttons (`FrequencyPickerDialog`).
#[derive(Facet, Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C)]
pub enum FrequencyChoice {
    EveryDay,
    EveryXDays,
    XTimesPerWeek,
    XTimesPerMonth,
    XTimesPerYDays,
}

/// Answers to the dialog currently open (`ViewModel.dialog`).
#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq)]
#[repr(C)]
pub enum DialogEvent {
    /// Closed without its action. Popups with a notes field pass the notes
    /// as edited, so changed notes are saved (upstream `onDismiss`).
    Dismissed {
        notes: Option<String>,
    },
    HabitTypePicked {
        numerical: bool,
    },
    CheckmarkPicked {
        choice: CheckmarkChoice,
        notes: String,
    },
    NumberSaved {
        text: String,
        notes: String,
    },
    NumberSkipped {
        notes: String,
    },
    NumberUnknown {
        notes: String,
    },
    ColorPicked {
        color: i32,
    },
    /// The confirmation dialog's positive button.
    Confirmed,
    FrequencySaved {
        choice: FrequencyChoice,
        every_x_days: String,
        x_times_per_week: String,
        x_times_per_month: String,
        x_times: String,
        y_days: String,
    },
    /// A choice from a list dialog (measurable frequency, target type, theme,
    /// first weekday, widget opacity), by index.
    OptionPicked {
        index: u32,
    },
    TimeSet {
        hour: i32,
        minute: i32,
    },
    TimeCleared,
    /// Seven flags, Saturday first.
    WeekdaysPicked {
        days: Vec<bool>,
    },
    TextConfirmed {
        text: String,
    },
    /// `DialogVm::AuthServer`'s save button: the issuer URL and client id
    /// as typed (blank: the default).
    AuthServerSaved {
        issuer: String,
        client_id: String,
    },
    /// A snooze picker option's `minutes` (`-1`: pick a time).
    SnoozePicked {
        minutes: i32,
    },
}

#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq)]
#[repr(C)]
pub enum EditEvent {
    PickColor,
    PickFrequency,
    PickTargetType,
    PickReminderTime,
    PickReminderDays,
    /// The save button, with every text field as typed.
    Save {
        name: String,
        question: String,
        notes: String,
        category: String,
        unit: String,
        target: String,
    },
}

#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq)]
#[repr(C)]
pub enum DetailEvent {
    /// A toolbar menu item (`ShowHabitViewModel.menu`).
    Menu {
        action: ShowMenuAction,
    },
    /// The history card's edit button (`HistoryEditorDialog`).
    OpenHistoryEditor,
    /// History editor: a day tapped / long-pressed.
    HistoryTapped {
        date: i32,
    },
    HistoryLongPressed {
        date: i32,
    },
    ScoreSpinnerChanged {
        position: i32,
    },
    BarSpinnerChanged {
        position: i32,
    },
}

/// Every row of the settings screen.
#[derive(Facet, Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C)]
pub enum SettingKey {
    ShortToggle,
    MidnightDelay,
    SkipEnabled,
    QuestionMarks,
    ReverseDays,
    Theme,
    PureBlack,
    DisableAnimations,
    WidgetOpacity,
    FirstWeekday,
    StickyNotifications,
    CustomizeNotifications,
    ExportDb,
    ExportCsv,
    ImportData,
    Help,
    /// Upstream's Links › About (opens the About screen).
    About,
    ServerUrl,
    /// Debug builds: the OIDC issuer and client id (`DialogVm::AuthServer`).
    AuthServer,
    SignIn,
    SignOut,
    SyncNow,
    /// Upstream's Database › "Select public backup folder"
    /// (`publicBackupFolder`). Last, so the other keys keep their indices.
    PublicBackupFolder,
}

#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq)]
#[repr(C)]
pub enum SettingsEvent {
    Tapped { key: SettingKey },
}

#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq)]
#[repr(C)]
pub enum ImportEvent {
    /// The file picker's result: a readable copy of the picked file, or
    /// `None` when cancelled.
    FilePicked { path: Option<String> },
}

/// Reminder notifications (`ReminderController`); `date` is the
/// notification's `day`.
#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq)]
#[repr(C)]
pub enum NotificationEvent {
    /// A scheduled alarm fired (a `ReminderFire`); the core decides whether
    /// to show it (`ReminderController.onShowReminder`).
    ReminderDue {
        habit: String,
        date: i32,
    },
    Yes {
        habit: String,
        date: i32,
    },
    No {
        habit: String,
        date: i32,
    },
    /// Opens the number popup for the day.
    Enter {
        habit: String,
        date: i32,
    },
    /// A value typed into the notification itself (iOS's text-input
    /// action): saved for the day as the number popup's Save would save it
    /// (the same parsing, after trimming; the day's notes are kept), without
    /// opening the app.
    EnterValue {
        habit: String,
        date: i32,
        text: String,
    },
    /// "Later": opens the snooze picker.
    Snooze {
        habit: String,
    },
    /// The notification body was tapped.
    Opened {
        habit: String,
    },
    Dismissed {
        habit: String,
    },
}

/// Home-screen widgets: upstream `WidgetBehavior` and the widget
/// configuration (`WidgetPreferences`).
#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq)]
#[repr(C)]
pub enum WidgetEvent {
    AddRepetition {
        habit: String,
        date: i32,
    },
    RemoveRepetition {
        habit: String,
        date: i32,
    },
    /// `WidgetTap::ToggleToday`.
    ToggleRepetition {
        habit: String,
        date: i32,
    },
    Increment {
        habit: String,
        date: i32,
        amount: i32,
    },
    Decrement {
        habit: String,
        date: i32,
        amount: i32,
    },
    /// `WidgetTap::EditToday`: the app's value popup for the day.
    EditToday {
        habit: String,
        date: i32,
    },
    /// `WidgetTap::OpenHabit`.
    OpenHabit {
        habit: String,
    },
    /// A widget was placed: show the habit picker for it
    /// (`ViewModel.widget_config`).
    Configure {
        widget_id: i32,
        kind: WidgetKind,
    },
    /// The habits picked for a widget (one, or several for a stack); closes
    /// the picker.
    Picked {
        widget_id: i32,
        habits: Vec<String>,
    },
    /// The picker was closed without a pick (the configure activity's back,
    /// the sheet swiped away).
    ConfigureCancelled {
        widget_id: i32,
    },
    Removed {
        widget_id: i32,
    },
    /// The shell wants fresh widget data.
    Refresh,
}

#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq)]
#[repr(C)]
pub enum IntroEvent {
    Done,
}

/// Timers armed by the core. Each expiry carries the generation it was armed
/// with; a stale one is ignored (no cancellation, ADR 0005).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimerKind {
    SyncDebounce,
    SyncRetry,
    SyncPeriodic,
    Midnight,
}

/// Internal events: replies of multi-step flows.
#[derive(Clone, Debug, PartialEq)]
pub enum Internal {
    Loaded(StoreResult),
    Now(TimeResult, Pending),
    LocalSaved(StoreResult),
    PrefSaved(StoreResult),
    Timer(TimerKind, u64),
    AuthLoaded(AuthResult),
    SignedIn(AuthResult),
    SessionStored(AuthResult),
    SignedOut(AuthResult),
    ResetDone(StoreResult),
    // Sync round steps, tagged with their round (stale ones are dropped).
    OutboxRead(RoundTag, StoreResult),
    SyncResponse(RoundTag, HttpOutcome<habits_sync::SyncResponse>),
    RemoteApplied(RoundTag, StoreResult),
    Acked(RoundTag, StoreResult),
    TokenRefreshed(RoundTag, HttpOutcome<TokenResponse>),
    Imported(IoResult),
    ImportFileDeleted(IoResult),
    Exported(IoResult),
    // Automatic backups (one run at a time, `Model::auto_backup_running`).
    BackupsListed(IoResult),
    /// The oldest backups are deleted; `write`: a new one is due.
    BackupPruned {
        write: bool,
    },
    /// The run's backup in the app's directory is written (or failed).
    BackupWritten(IoResult),
    // The public backup folder.
    BackupFolderPicked(PlatformResult),
    BackupFolderListed {
        folder: String,
        result: PlatformResult,
    },
    BackupFolderPruned {
        folder: String,
        write: bool,
    },
    /// A backup written to the cache, to be copied into `folder`.
    BackupStaged {
        purpose: BackupPurpose,
        folder: String,
        result: IoResult,
    },
    /// The staged copy at `staged`, copied (or not) into the folder.
    BackupCopied {
        purpose: BackupPurpose,
        staged: String,
        result: PlatformResult,
    },
    /// The staged copy is deleted; `copied`: it reached the folder.
    StagedBackupDeleted {
        purpose: BackupPurpose,
        copied: bool,
    },
}
