//! The core's effects and their operations (ADR 0005).
//!
//! `Store` and `Io` are handled in Rust by `habits-ffi`'s `EffectRouter`, so
//! their payloads are plain Rust types (domain and sync types included). The
//! shell-bound operations (`Time`, `Auth`, `Notify`, `Platform`, `Widgets`,
//! plus crux_http's `HttpRequest`) derive `Facet` and serde: `habits-ffi`
//! re-exports them in the FFI-level effect that gets foreign types.

use std::collections::BTreeMap;

use crux_core::{capability::Operation, macros::effect, render::RenderOperation};
use crux_http::protocol::HttpRequest;
use facet::Facet;
use habits_domain::{Clock, Entry, Habit};
use habits_sync::{Change, Hlc, ReplicaState};
use serde::{Deserialize, Serialize};

use crate::views::reminders::{ReminderNotification, ReminderSchedule};
use crate::views::widgets::WidgetViewModel;

#[effect]
#[derive(Debug)]
pub enum Effect {
    Render(RenderOperation),
    Store(StoreOperation),
    Io(IoOperation),
    Http(HttpRequest),
    Time(TimeOperation),
    Auth(AuthOperation),
    Notify(NotifyOperation),
    Platform(PlatformOperation),
    Widgets(WidgetsOperation),
}

// ───────────────────────────── Store (Rust) ─────────────────────────────

/// A request to the device database (`habits_store::DeviceStore`).
#[derive(Clone, Debug, PartialEq)]
pub enum StoreOperation {
    /// `DeviceStore::load` plus `pref(key)` for each key.
    Load { pref_keys: Vec<String> },
    /// `DeviceStore::apply_local`.
    ApplyLocal { changes: Vec<Change>, last_hlc: Hlc },
    /// `DeviceStore::outbox`.
    Outbox { limit: usize },
    /// `DeviceStore::ack`.
    Ack { up_to: i64 },
    /// `DeviceStore::apply_remote`.
    ApplyRemote {
        changes: Vec<Change>,
        cursor: u64,
        last_hlc: Hlc,
    },
    /// `DeviceStore::apply_response`: `ApplyRemote` for a sync response from
    /// the server database `server_id`. If that is another database than the
    /// stored cursor's, the store resets the cursor to 0 and queues the whole
    /// state in the outbox instead (ADR 0004 amendment).
    ApplyResponse {
        server_id: String,
        changes: Vec<Change>,
        cursor: u64,
        last_hlc: Hlc,
    },
    /// `DeviceStore::set_pref`.
    SetPref { key: String, value: String },
    /// `DeviceStore::reset`, then a fresh `Load`.
    Reset { pref_keys: Vec<String> },
}

/// What `DeviceStore::load` returns (`habits_store::DeviceSnapshot`), plus
/// the requested preferences.
#[derive(Clone, Debug, PartialEq)]
pub struct Snapshot {
    pub node: u64,
    pub last_hlc: Hlc,
    pub cursor: u64,
    /// `DeviceStore::server_id`: the server database `cursor` belongs to.
    pub server_id: String,
    pub state: ReplicaState,
    pub outbox_len: usize,
    pub prefs: BTreeMap<String, String>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum StoreResult {
    Loaded(Box<Snapshot>),
    Outbox(Vec<(i64, Change)>),
    Done,
    Error(String),
}

impl Operation for StoreOperation {
    type Output = StoreResult;
}

// ────────────────────────────── Io (Rust) ───────────────────────────────

/// A habit with its original entries, as file formats need them.
pub type HabitWithEntries = (Habit, Vec<Entry>);

/// A request to `habits-io`.
#[derive(Clone, Debug, PartialEq)]
pub enum IoOperation {
    /// `habits_io::import_loop_db(path, existing)`.
    ImportLoopDb {
        path: String,
        existing: Vec<HabitWithEntries>,
    },
    /// `habits_io::export_loop_db(path, habits)`.
    ExportLoopDb {
        path: String,
        habits: Vec<HabitWithEntries>,
    },
    /// `habits_io::write_csv_archive`, written to `path`. `habits` are in
    /// list order; the writer recomputes them with `clock`.
    ExportCsv {
        path: String,
        habits: Vec<HabitWithEntries>,
        selected: Vec<usize>,
        clock: Clock,
    },
    /// Files in `dir` whose names match `Loop Habits Backup *.db`, with their
    /// modification times (epoch ms).
    ListBackups { dir: String },
    /// Deletes files (missing ones are ignored).
    Delete { paths: Vec<String> },
}

/// One step of an import, `habits_io::HabitImport` in core types.
#[derive(Clone, Debug, PartialEq)]
pub struct ImportStep {
    /// `false`: `HabitChange::Create`; `true`: `HabitChange::Update`.
    pub update: bool,
    pub habit: Habit,
    pub entries: Vec<Entry>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum IoResult {
    Imported(Vec<ImportStep>),
    /// `habits_io::Error::NotLoopDatabase` (upstream "file not recognized").
    NotRecognized,
    Written {
        path: String,
    },
    Backups(Vec<BackupFile>),
    Done,
    Failed(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BackupFile {
    pub path: String,
    pub modified_ms: i64,
}

/// Upstream `AutoBackup`'s `^Loop Habits Backup .+\.db$`: the files
/// automatic backups count and prune, in the app's directory
/// (`IoOperation::ListBackups`) and in a public folder.
pub fn is_backup_name(name: &str) -> bool {
    name.strip_prefix("Loop Habits Backup ")
        .and_then(|rest| rest.strip_suffix(".db"))
        .is_some_and(|middle| !middle.is_empty())
}

impl Operation for IoOperation {
    type Output = IoResult;
}

// ────────────────────────────── Time (shell) ─────────────────────────────

/// Wall-clock time and timers. See ADR 0005 for why this is not crux_time.
#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[repr(C)]
pub enum TimeOperation {
    /// The current instant and the local UTC offset at that instant.
    Now,
    /// Reply after `millis` milliseconds (best effort; never cancelled).
    After { millis: u64 },
}

#[derive(Facet, Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C)]
pub enum TimeResult {
    Now { epoch_ms: i64, utc_offset_ms: i32 },
    Elapsed,
}

impl Operation for TimeOperation {
    type Output = TimeResult;
}

// ────────────────────────────── Auth (shell) ─────────────────────────────

/// OIDC tokens the shell keeps in secure storage (Keystore / Keychain).
#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct AuthSession {
    pub access_token: String,
    pub refresh_token: String,
    /// When the access token expires (epoch ms).
    pub expires_at_ms: i64,
    /// The issuer's token endpoint, used to refresh.
    pub token_endpoint: String,
    pub username: String,
    pub email: String,
}

#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[repr(C)]
pub enum AuthOperation {
    /// The stored session, if any.
    Load,
    /// Run the browser sign-in (Auth Code + PKCE) and store the session.
    SignIn {
        issuer: String,
        client_id: String,
        redirect_uri: String,
        scopes: Vec<String>,
    },
    /// Replace the stored session (after a token refresh).
    Store { session: AuthSession },
    /// Forget the stored session.
    SignOut,
}

#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[repr(C)]
pub enum AuthResult {
    Session { session: Option<AuthSession> },
    Cancelled,
    Failed { message: String },
    Done,
}

impl Operation for AuthOperation {
    type Output = AuthResult;
}

// ───────────────────────────── Notify (shell) ────────────────────────────

/// Reminders and notifications. Payloads are B4's view models
/// (`views::reminders`, `docs/core-views.md`).
#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[repr(C)]
pub enum NotifyOperation {
    /// Replace every scheduled reminder: Android sets an exact alarm per
    /// `schedule.fires`; iOS replaces its pending requests with
    /// `schedule.ios.requests`. When an alarm fires, the shell sends
    /// `Event::Notification(ReminderDue)`.
    Schedule { schedule: ReminderSchedule },
    /// Post (or re-post) a habit's reminder notification now.
    Show { notification: ReminderNotification },
    /// Remove a habit's notification (`NotificationTray.cancel`).
    Cancel { habit: String },
}

impl Operation for NotifyOperation {
    type Output = ();
}

// ──────────────────────────── Platform (shell) ───────────────────────────

#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq)]
#[repr(C)]
pub enum PlatformOperation {
    /// Let the user pick a file to import; the shell copies it to a readable
    /// path and answers with `Event::ImportData(ImportEvent::FilePicked)`.
    PickFile {
        mime_types: Vec<String>,
    },
    /// Offer a file to other apps (upstream `showSendFileScreen`).
    ShareFile {
        path: String,
        mime_type: String,
    },
    OpenUrl {
        url: String,
    },
    /// A transient message (upstream `showMessage`, a snackbar).
    ShowMessage {
        text: String,
    },
    /// Upstream `showConfetti`: window coordinates, palette colour.
    Confetti {
        color: i32,
        x: f32,
        y: f32,
    },
    /// Upstream `showFeedback` (haptic tick).
    Haptic,
    /// Android: the reminder channel's system settings.
    OpenNotificationSettings,

    // The public backup folder (upstream's `publicBackupFolder`). Unlike the
    // operations above, these four are requests: answer each with a
    // `PlatformResult`. `folder` is the token `PickFolder` answered with,
    // opaque to the core.
    /// The system folder picker. Keep access to the picked folder across
    /// restarts (Android: a persisted tree URI permission; iOS: a
    /// security-scoped bookmark), then answer `Picked` (`folder: None` when
    /// cancelled).
    PickFolder,
    /// The folder's files: `Files`, or `Failed` when the folder can't be read
    /// (permission revoked, folder gone).
    ListFolder {
        folder: String,
    },
    /// Copy the file at `source_path` into the folder as `name`: `Done`, or
    /// `Failed`.
    WriteToFolder {
        folder: String,
        source_path: String,
        name: String,
        mime_type: String,
    },
    /// Delete files from the folder by name (missing ones are ignored):
    /// `Done`, or `Failed`.
    DeleteFromFolder {
        folder: String,
        names: Vec<String>,
    },
}

/// A folder the user picked: `token` is how the shell finds it again
/// (Android: the tree URI; iOS: a bookmark), `label` what Settings shows
/// (upstream: the folder's path).
#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct PickedFolder {
    pub token: String,
    pub label: String,
}

/// A file in a picked folder.
#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct FolderFile {
    pub name: String,
    /// Last modified (epoch ms).
    pub modified_ms: i64,
}

/// The answer to the folder requests (`PickFolder`, `ListFolder`,
/// `WriteToFolder`, `DeleteFromFolder`). The other platform operations are
/// never answered.
#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[repr(C)]
pub enum PlatformResult {
    Picked { folder: Option<PickedFolder> },
    Files { files: Vec<FolderFile> },
    Done,
    Failed { message: String },
}

impl Operation for PlatformOperation {
    type Output = PlatformResult;
}

// ──────────────────────────── Widgets (shell) ────────────────────────────

/// One placed home-screen widget and what it shows (B4's
/// `views::widgets::build_widget`).
#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct WidgetData {
    /// The platform's widget id, as configured (`WidgetEvent::Picked`).
    pub widget_id: i32,
    pub view: WidgetViewModel,
}

#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq)]
#[repr(C)]
pub enum WidgetsOperation {
    /// Redraw every configured widget (`WidgetUpdater.updateWidgets`).
    Update { widgets: Vec<WidgetData> },
}

impl Operation for WidgetsOperation {
    type Output = ();
}
