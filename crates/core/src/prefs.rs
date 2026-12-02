//! Device-local preferences: upstream's `Preferences` (same keys, defaults
//! and clamping) over a string key-value map persisted one key at a time
//! with `Store::SetPref` (`DeviceStore::set_pref`). Never synced (PLAN §3).
//!
//! Setters record the write in [`Prefs::take_writes`]; the app turns those
//! into `Store::SetPref` requests after every update.

use std::collections::BTreeMap;

use habits_domain::list::Order;
use habits_domain::{DayOfWeek, LocalDate};
use serde::{Deserialize, Serialize};

use crate::views::reminders::LocalDateTime;
use crate::views::widgets::WidgetKind;

/// A placed widget and the habits it shows (upstream
/// `WidgetPreferences.addWidget(widgetId, habitIds)`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WidgetConfig {
    pub widget_id: i32,
    pub kind: WidgetKind,
    pub habits: Vec<String>,
}

/// Upstream `ThemeSwitcher.THEME_AUTOMATIC`.
pub const THEME_AUTOMATIC: i32 = 0;
/// Upstream `ThemeSwitcher.THEME_DARK`.
pub const THEME_DARK: i32 = 1;
/// Upstream `ThemeSwitcher.THEME_LIGHT`.
pub const THEME_LIGHT: i32 = 2;

/// Upstream `Preferences.MIDNIGHT_DELAY_HOURS`.
pub const MIDNIGHT_DELAY_HOURS: i32 = 3;

/// Defaults for the sync and sign-in configuration (beyond upstream). The
/// debug override of PLAN §4 is just a different value for these keys, set
/// in a debug build's Settings (`SettingKey::AuthServer`).
pub const DEFAULT_SERVER_URL: &str = "https://tandem.svc.idanreed.com";
pub const DEFAULT_AUTH_ISSUER: &str = "https://auth.idanreed.com/application/o/tandem/";
pub const DEFAULT_AUTH_CLIENT_ID: &str = "tandem";
pub const AUTH_REDIRECT_URI: &str = "com.idanreed.tandem:/oauth2redirect";
pub const AUTH_SCOPES: [&str; 4] = ["openid", "profile", "email", "offline_access"];

pub mod keys {
    pub const DEFAULT_HABIT_COLOR: &str = "pref_default_habit_palette_color";
    pub const DEFAULT_ORDER: &str = "pref_default_order";
    pub const DEFAULT_SECONDARY_ORDER: &str = "pref_default_secondary_order";
    pub const SCORE_VIEW_INTERVAL: &str = "pref_score_view_interval";
    pub const BAR_CARD_BOOL_SPINNER: &str = "pref_bar_card_bool_spinner";
    pub const BAR_CARD_NUMERICAL_SPINNER: &str = "pref_bar_card_numerical_spinner";
    pub const LAST_HINT_NUMBER: &str = "last_hint_number";
    pub const LAST_HINT_TIMESTAMP: &str = "last_hint_timestamp";
    pub const SHOW_ARCHIVED: &str = "pref_show_archived";
    pub const SHOW_COMPLETED: &str = "pref_show_completed";
    pub const THEME: &str = "pref_theme";
    pub const LAUNCH_COUNT: &str = "launch_count";
    pub const DEVELOPER: &str = "pref_developer";
    pub const FIRST_RUN: &str = "pref_first_run";
    pub const PURE_BLACK: &str = "pref_pure_black";
    pub const SHORT_TOGGLE: &str = "pref_short_toggle";
    pub const DISABLE_ANIMATION: &str = "pref_disable_animation";
    pub const STICKY_NOTIFICATIONS: &str = "pref_sticky_notifications";
    pub const CHECKMARK_REVERSE_ORDER: &str = "pref_checkmark_reverse_order";
    pub const MIDNIGHT_DELAY: &str = "pref_midnight_delay";
    pub const LAST_VERSION: &str = "last_version";
    pub const WIDGET_OPACITY: &str = "pref_widget_opacity";
    pub const SKIP_ENABLED: &str = "pref_skip_enabled";
    pub const UNKNOWN_ENABLED: &str = "pref_unknown_enabled";
    pub const FIRST_WEEKDAY: &str = "pref_first_weekday";
    pub const SNOOZE_INTERVAL: &str = "pref_snooze_interval";
    /// Upstream `SettingsFragment`'s key: the picked folder's token (on
    /// Android, the tree URI string, as upstream stores it).
    pub const PUBLIC_BACKUP_FOLDER: &str = "publicBackupFolder";
    // Beyond upstream.
    /// The picked folder's display name (upstream derives it from the URI
    /// each time; here the shell names it when picked).
    pub const PUBLIC_BACKUP_FOLDER_LABEL: &str = "publicBackupFolderLabel";
    pub const SYNC_SERVER_URL: &str = "pref_sync_server_url";
    pub const AUTH_ISSUER: &str = "pref_auth_issuer";
    pub const AUTH_CLIENT_ID: &str = "pref_auth_client_id";
    pub const LAST_SYNC_MS: &str = "last_sync_ms";
    /// Upstream `WidgetPreferences` (`snooze-%06d` and `widget-%06d-habit`
    /// per id), as one JSON value each.
    pub const SNOOZES: &str = "pref_snoozes";
    pub const WIDGETS: &str = "pref_widgets";

    /// Every key the core reads at startup (`Store::Load { pref_keys }`).
    pub const ALL: [&str; 34] = [
        DEFAULT_HABIT_COLOR,
        DEFAULT_ORDER,
        DEFAULT_SECONDARY_ORDER,
        SCORE_VIEW_INTERVAL,
        BAR_CARD_BOOL_SPINNER,
        BAR_CARD_NUMERICAL_SPINNER,
        LAST_HINT_NUMBER,
        LAST_HINT_TIMESTAMP,
        SHOW_ARCHIVED,
        SHOW_COMPLETED,
        THEME,
        LAUNCH_COUNT,
        DEVELOPER,
        FIRST_RUN,
        PURE_BLACK,
        SHORT_TOGGLE,
        DISABLE_ANIMATION,
        STICKY_NOTIFICATIONS,
        CHECKMARK_REVERSE_ORDER,
        MIDNIGHT_DELAY,
        LAST_VERSION,
        WIDGET_OPACITY,
        SKIP_ENABLED,
        UNKNOWN_ENABLED,
        FIRST_WEEKDAY,
        SNOOZE_INTERVAL,
        PUBLIC_BACKUP_FOLDER,
        PUBLIC_BACKUP_FOLDER_LABEL,
        SYNC_SERVER_URL,
        AUTH_ISSUER,
        AUTH_CLIENT_ID,
        LAST_SYNC_MS,
        SNOOZES,
        WIDGETS,
    ];
}

/// Upstream `HabitList.Order.name`.
pub fn order_name(order: Order) -> &'static str {
    match order {
        Order::ByNameAsc => "BY_NAME_ASC",
        Order::ByNameDesc => "BY_NAME_DESC",
        Order::ByColorAsc => "BY_COLOR_ASC",
        Order::ByColorDesc => "BY_COLOR_DESC",
        Order::ByScoreAsc => "BY_SCORE_ASC",
        Order::ByScoreDesc => "BY_SCORE_DESC",
        Order::ByStatusAsc => "BY_STATUS_ASC",
        Order::ByStatusDesc => "BY_STATUS_DESC",
        Order::ByPosition => "BY_POSITION",
    }
}

/// Upstream `HabitList.Order.valueOf`.
pub fn order_from_name(name: &str) -> Option<Order> {
    Some(match name {
        "BY_NAME_ASC" => Order::ByNameAsc,
        "BY_NAME_DESC" => Order::ByNameDesc,
        "BY_COLOR_ASC" => Order::ByColorAsc,
        "BY_COLOR_DESC" => Order::ByColorDesc,
        "BY_SCORE_ASC" => Order::ByScoreAsc,
        "BY_SCORE_DESC" => Order::ByScoreDesc,
        "BY_STATUS_ASC" => Order::ByStatusAsc,
        "BY_STATUS_DESC" => Order::ByStatusDesc,
        "BY_POSITION" => Order::ByPosition,
        _ => return None,
    })
}

/// Upstream `Preferences` over a string map (upstream's `Storage`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Prefs {
    values: BTreeMap<String, String>,
    writes: Vec<(String, String)>,
    /// The system locale's first weekday (1 = Sunday … 7 = Saturday), used
    /// when the user never picked one (`getFirstWeekdayNumberAccordingToLocale`).
    locale_first_weekday: Option<i32>,
}

impl Prefs {
    pub fn new() -> Self {
        Self::default()
    }

    /// Preferences read from storage.
    pub fn from_values(values: BTreeMap<String, String>) -> Self {
        Prefs {
            values,
            ..Self::default()
        }
    }

    pub fn set_locale_first_weekday(&mut self, weekday: i32) {
        self.locale_first_weekday = Some(weekday);
    }

    /// Writes made since the last call, oldest first.
    pub fn take_writes(&mut self) -> Vec<(String, String)> {
        std::mem::take(&mut self.writes)
    }

    /// Upstream `Storage.clear()` (memory only; used by `PreferencesTest`).
    pub fn clear(&mut self) {
        self.values.clear();
    }

    // ── storage primitives (upstream `Storage`) ──

    pub fn get_string(&self, key: &str, default: &str) -> String {
        self.values
            .get(key)
            .cloned()
            .unwrap_or_else(|| default.to_owned())
    }

    pub fn put_string(&mut self, key: &str, value: impl Into<String>) {
        let value = value.into();
        self.values.insert(key.to_owned(), value.clone());
        self.writes.push((key.to_owned(), value));
    }

    pub fn get_bool(&self, key: &str, default: bool) -> bool {
        match self.values.get(key).map(String::as_str) {
            Some("true") => true,
            Some("false") => false,
            _ => default,
        }
    }

    pub fn put_bool(&mut self, key: &str, value: bool) {
        self.put_string(key, if value { "true" } else { "false" });
    }

    pub fn get_int(&self, key: &str, default: i32) -> i32 {
        self.values
            .get(key)
            .and_then(|v| v.parse().ok())
            .unwrap_or(default)
    }

    pub fn put_int(&mut self, key: &str, value: i32) {
        self.put_string(key, value.to_string());
    }

    pub fn get_long(&self, key: &str, default: i64) -> i64 {
        self.values
            .get(key)
            .and_then(|v| v.parse().ok())
            .unwrap_or(default)
    }

    pub fn put_long(&mut self, key: &str, value: i64) {
        self.put_string(key, value.to_string());
    }

    // ── upstream `Preferences` ──

    pub fn default_habit_color(&self, fallback: i32) -> i32 {
        self.get_int(keys::DEFAULT_HABIT_COLOR, fallback)
    }

    pub fn set_default_habit_color(&mut self, color: i32) {
        self.put_int(keys::DEFAULT_HABIT_COLOR, color);
    }

    /// Upstream `defaultPrimaryOrder` getter: an unknown name is replaced by
    /// `BY_POSITION` in storage.
    pub fn default_primary_order(&mut self) -> Order {
        let name = self.get_string(keys::DEFAULT_ORDER, "BY_POSITION");
        order_from_name(&name).unwrap_or_else(|| {
            self.set_default_primary_order(Order::ByPosition);
            Order::ByPosition
        })
    }

    pub fn set_default_primary_order(&mut self, order: Order) {
        self.put_string(keys::DEFAULT_ORDER, order_name(order));
    }

    /// Upstream `defaultSecondaryOrder` getter, quirk included: an unknown
    /// name stores `BY_NAME_ASC` but returns `BY_POSITION`.
    pub fn default_secondary_order(&mut self) -> Order {
        let name = self.get_string(keys::DEFAULT_SECONDARY_ORDER, "BY_NAME_ASC");
        order_from_name(&name).unwrap_or_else(|| {
            self.set_default_secondary_order(Order::ByNameAsc);
            Order::ByPosition
        })
    }

    pub fn set_default_secondary_order(&mut self, order: Order) {
        self.put_string(keys::DEFAULT_SECONDARY_ORDER, order_name(order));
    }

    pub fn score_card_spinner_position(&self) -> i32 {
        self.get_int(keys::SCORE_VIEW_INTERVAL, 1).clamp(0, 4)
    }

    pub fn set_score_card_spinner_position(&mut self, position: i32) {
        self.put_int(keys::SCORE_VIEW_INTERVAL, position);
    }

    pub fn bar_card_bool_spinner_position(&self) -> i32 {
        self.get_int(keys::BAR_CARD_BOOL_SPINNER, 0).clamp(0, 3)
    }

    pub fn set_bar_card_bool_spinner_position(&mut self, position: i32) {
        self.put_int(keys::BAR_CARD_BOOL_SPINNER, position);
    }

    pub fn bar_card_numerical_spinner_position(&self) -> i32 {
        self.get_int(keys::BAR_CARD_NUMERICAL_SPINNER, 0)
            .clamp(0, 4)
    }

    pub fn set_bar_card_numerical_spinner_position(&mut self, position: i32) {
        self.put_int(keys::BAR_CARD_NUMERICAL_SPINNER, position);
    }

    pub fn last_hint_number(&self) -> i32 {
        self.get_int(keys::LAST_HINT_NUMBER, -1)
    }

    pub fn last_hint_date(&self) -> Option<LocalDate> {
        let unix_time = self.get_long(keys::LAST_HINT_TIMESTAMP, -1);
        (unix_time >= 0).then(|| LocalDate::from_unix_time_ms(unix_time))
    }

    pub fn update_last_hint(&mut self, number: i32, date: LocalDate) {
        self.put_int(keys::LAST_HINT_NUMBER, number);
        self.put_long(keys::LAST_HINT_TIMESTAMP, date.unix_time_ms());
    }

    pub fn show_archived(&self) -> bool {
        self.get_bool(keys::SHOW_ARCHIVED, false)
    }

    pub fn set_show_archived(&mut self, value: bool) {
        self.put_bool(keys::SHOW_ARCHIVED, value);
    }

    pub fn show_completed(&self) -> bool {
        self.get_bool(keys::SHOW_COMPLETED, true)
    }

    pub fn set_show_completed(&mut self, value: bool) {
        self.put_bool(keys::SHOW_COMPLETED, value);
    }

    pub fn theme(&self) -> i32 {
        self.get_int(keys::THEME, THEME_AUTOMATIC)
    }

    pub fn set_theme(&mut self, theme: i32) {
        self.put_int(keys::THEME, theme);
    }

    pub fn increment_launch_count(&mut self) {
        let next = self.launch_count() + 1;
        self.put_int(keys::LAUNCH_COUNT, next);
    }

    pub fn launch_count(&self) -> i32 {
        self.get_int(keys::LAUNCH_COUNT, 0)
    }

    pub fn is_developer(&self) -> bool {
        self.get_bool(keys::DEVELOPER, false)
    }

    pub fn set_developer(&mut self, value: bool) {
        self.put_bool(keys::DEVELOPER, value);
    }

    pub fn is_first_run(&self) -> bool {
        self.get_bool(keys::FIRST_RUN, true)
    }

    pub fn set_first_run(&mut self, value: bool) {
        self.put_bool(keys::FIRST_RUN, value);
    }

    pub fn is_pure_black_enabled(&self) -> bool {
        self.get_bool(keys::PURE_BLACK, false)
    }

    pub fn set_pure_black_enabled(&mut self, value: bool) {
        self.put_bool(keys::PURE_BLACK, value);
    }

    pub fn is_short_toggle_enabled(&self) -> bool {
        self.get_bool(keys::SHORT_TOGGLE, false)
    }

    pub fn set_short_toggle_enabled(&mut self, value: bool) {
        self.put_bool(keys::SHORT_TOGGLE, value);
    }

    pub fn is_confetti_animation_disabled(&self) -> bool {
        self.get_bool(keys::DISABLE_ANIMATION, false)
    }

    pub fn set_confetti_animation_disabled(&mut self, value: bool) {
        self.put_bool(keys::DISABLE_ANIMATION, value);
    }

    pub fn set_notifications_sticky(&mut self, sticky: bool) {
        self.put_bool(keys::STICKY_NOTIFICATIONS, sticky);
    }

    pub fn should_make_notifications_sticky(&self) -> bool {
        self.get_bool(keys::STICKY_NOTIFICATIONS, false)
    }

    pub fn is_checkmark_sequence_reversed(&self) -> bool {
        self.get_bool(keys::CHECKMARK_REVERSE_ORDER, false)
    }

    pub fn set_checkmark_sequence_reversed(&mut self, value: bool) {
        self.put_bool(keys::CHECKMARK_REVERSE_ORDER, value);
    }

    pub fn is_midnight_delay_enabled(&self) -> bool {
        self.get_bool(keys::MIDNIGHT_DELAY, false)
    }

    pub fn set_midnight_delay_enabled(&mut self, value: bool) {
        self.put_bool(keys::MIDNIGHT_DELAY, value);
    }

    pub fn midnight_delay_hours(&self) -> i32 {
        if self.is_midnight_delay_enabled() {
            MIDNIGHT_DELAY_HOURS
        } else {
            0
        }
    }

    pub fn last_app_version(&self) -> i32 {
        self.get_int(keys::LAST_VERSION, 0)
    }

    pub fn set_last_app_version(&mut self, version: i32) {
        self.put_int(keys::LAST_VERSION, version);
    }

    /// Upstream stores the opacity as a string (a `ListPreference` value).
    pub fn widget_opacity(&self) -> i32 {
        self.get_string(keys::WIDGET_OPACITY, "255")
            .parse()
            .unwrap_or(255)
    }

    pub fn set_widget_opacity(&mut self, value: i32) {
        self.put_string(keys::WIDGET_OPACITY, value.to_string());
    }

    pub fn is_skip_enabled(&self) -> bool {
        self.get_bool(keys::SKIP_ENABLED, false)
    }

    pub fn set_skip_enabled(&mut self, value: bool) {
        self.put_bool(keys::SKIP_ENABLED, value);
    }

    pub fn are_question_marks_enabled(&self) -> bool {
        self.get_bool(keys::UNKNOWN_ENABLED, false)
    }

    pub fn set_question_marks_enabled(&mut self, value: bool) {
        self.put_bool(keys::UNKNOWN_ENABLED, value);
    }

    /// Upstream `firstWeekdayInt`: 1 = Sunday … 7 = Saturday; the locale's
    /// when unset.
    pub fn first_weekday_int(&self) -> i32 {
        let weekday = self.get_string(keys::FIRST_WEEKDAY, "-1");
        match weekday.parse::<i32>() {
            Ok(n) if n >= 0 => n,
            _ => self.locale_first_weekday.unwrap_or(1),
        }
    }

    /// Upstream `firstWeekday`. Upstream throws for values outside 1..=7;
    /// those fall back to the locale's weekday here.
    pub fn first_weekday(&self) -> DayOfWeek {
        DayOfWeek::from_calendar_int(self.first_weekday_int())
            .or_else(|| {
                self.locale_first_weekday
                    .and_then(DayOfWeek::from_calendar_int)
            })
            .unwrap_or(DayOfWeek::Sunday)
    }

    pub fn set_first_weekday(&mut self, weekday: i32) {
        self.put_string(keys::FIRST_WEEKDAY, weekday.to_string());
    }

    /// Default snooze delay of the reminder "Later" action, in minutes.
    pub fn snooze_interval_minutes(&self) -> i32 {
        self.get_string(keys::SNOOZE_INTERVAL, "15")
            .parse()
            .unwrap_or(15)
    }

    /// Upstream `getString("publicBackupFolder", null)`: the folder token,
    /// `None` until a folder is picked.
    pub fn public_backup_folder(&self) -> Option<String> {
        Some(self.get_string(keys::PUBLIC_BACKUP_FOLDER, "")).filter(|t| !t.is_empty())
    }

    /// What Settings shows for the picked folder: its label, else the token
    /// (upstream shows the URI string when it can't make a path of it).
    pub fn public_backup_folder_label(&self) -> Option<String> {
        let token = self.public_backup_folder()?;
        let label = self.get_string(keys::PUBLIC_BACKUP_FOLDER_LABEL, "");
        Some(if label.is_empty() { token } else { label })
    }

    pub fn set_public_backup_folder(&mut self, token: &str, label: &str) {
        self.put_string(keys::PUBLIC_BACKUP_FOLDER, token);
        self.put_string(keys::PUBLIC_BACKUP_FOLDER_LABEL, label);
    }

    // ── beyond upstream ──

    pub fn sync_server_url(&self) -> String {
        self.get_string(keys::SYNC_SERVER_URL, DEFAULT_SERVER_URL)
    }

    pub fn set_sync_server_url(&mut self, url: &str) {
        self.put_string(keys::SYNC_SERVER_URL, url);
    }

    pub fn auth_issuer(&self) -> String {
        self.get_string(keys::AUTH_ISSUER, DEFAULT_AUTH_ISSUER)
    }

    pub fn set_auth_issuer(&mut self, issuer: &str) {
        self.put_string(keys::AUTH_ISSUER, issuer);
    }

    pub fn auth_client_id(&self) -> String {
        self.get_string(keys::AUTH_CLIENT_ID, DEFAULT_AUTH_CLIENT_ID)
    }

    pub fn set_auth_client_id(&mut self, client_id: &str) {
        self.put_string(keys::AUTH_CLIENT_ID, client_id);
    }

    /// When the last sync finished (epoch ms), if ever.
    pub fn last_sync_ms(&self) -> Option<i64> {
        let v = self.get_long(keys::LAST_SYNC_MS, -1);
        (v >= 0).then_some(v)
    }

    pub fn set_last_sync_ms(&mut self, ms: i64) {
        self.put_long(keys::LAST_SYNC_MS, ms);
    }

    /// Pending snoozes by habit (`WidgetPreferences.getSnoozeTime`).
    pub fn snoozes(&self) -> BTreeMap<String, LocalDateTime> {
        serde_json::from_str(&self.get_string(keys::SNOOZES, "{}")).unwrap_or_default()
    }

    pub fn set_snoozes(&mut self, snoozes: &BTreeMap<String, LocalDateTime>) {
        let json = serde_json::to_string(snoozes).expect("snoozes serialize");
        self.put_string(keys::SNOOZES, json);
    }

    /// Placed widgets, in the order they were configured.
    pub fn widgets(&self) -> Vec<WidgetConfig> {
        serde_json::from_str(&self.get_string(keys::WIDGETS, "[]")).unwrap_or_default()
    }

    pub fn set_widgets(&mut self, widgets: &[WidgetConfig]) {
        let json = serde_json::to_string(widgets).expect("widgets serialize");
        self.put_string(keys::WIDGETS, json);
    }
}

#[cfg(test)]
mod tests {
    //! Port of `PreferencesTest` (uhabits-core commonTest).

    use super::*;

    fn prefs() -> Prefs {
        Prefs::new()
    }

    #[test]
    fn test_clear() {
        let mut prefs = prefs();
        prefs.set_default_habit_color(99);
        prefs.clear();
        assert_eq!(prefs.default_habit_color(0), 0);
    }

    #[test]
    fn test_habit_color() {
        let mut prefs = prefs();
        assert_eq!(prefs.default_habit_color(999), 999);
        prefs.set_default_habit_color(10);
        assert_eq!(prefs.default_habit_color(999), 10);
    }

    #[test]
    fn test_default_order() {
        let mut prefs = prefs();
        assert_eq!(prefs.default_primary_order(), Order::ByPosition);
        prefs.set_default_primary_order(Order::ByScoreDesc);
        assert_eq!(prefs.default_primary_order(), Order::ByScoreDesc);
        prefs.put_string(keys::DEFAULT_ORDER, "BOGUS");
        assert_eq!(prefs.default_primary_order(), Order::ByPosition);
        assert_eq!(prefs.get_string(keys::DEFAULT_ORDER, ""), "BY_POSITION");
    }

    #[test]
    fn default_secondary_order_quirk() {
        let mut prefs = prefs();
        assert_eq!(prefs.default_secondary_order(), Order::ByNameAsc);
        prefs.put_string(keys::DEFAULT_SECONDARY_ORDER, "BOGUS");
        assert_eq!(prefs.default_secondary_order(), Order::ByPosition);
        assert_eq!(
            prefs.get_string(keys::DEFAULT_SECONDARY_ORDER, ""),
            "BY_NAME_ASC"
        );
    }

    #[test]
    fn test_score_card_spinner_position() {
        let mut prefs = prefs();
        assert_eq!(prefs.score_card_spinner_position(), 1);
        prefs.set_score_card_spinner_position(4);
        assert_eq!(prefs.score_card_spinner_position(), 4);
        prefs.put_int(keys::SCORE_VIEW_INTERVAL, 9000);
        assert_eq!(prefs.score_card_spinner_position(), 4);
    }

    #[test]
    fn test_last_hint() {
        let mut prefs = prefs();
        assert_eq!(prefs.last_hint_number(), -1);
        assert_eq!(prefs.last_hint_date(), None);
        let date = LocalDate::from_ymd(2015, 3, 15);
        prefs.update_last_hint(34, date);
        assert_eq!(prefs.last_hint_number(), 34);
        assert_eq!(prefs.last_hint_date(), Some(date));
    }

    #[test]
    fn test_theme() {
        let mut prefs = prefs();
        assert_eq!(prefs.theme(), THEME_AUTOMATIC);
        prefs.set_theme(THEME_DARK);
        assert_eq!(prefs.theme(), THEME_DARK);
        assert!(!prefs.is_pure_black_enabled());
        prefs.set_pure_black_enabled(true);
        assert!(prefs.is_pure_black_enabled());
    }

    #[test]
    fn test_notifications() {
        let mut prefs = prefs();
        assert!(!prefs.should_make_notifications_sticky());
        prefs.set_notifications_sticky(true);
        assert!(prefs.should_make_notifications_sticky());
    }

    #[test]
    fn test_app_version_and_launch() {
        let mut prefs = prefs();
        assert_eq!(prefs.last_app_version(), 0);
        prefs.set_last_app_version(23);
        assert_eq!(prefs.last_app_version(), 23);
        assert!(prefs.is_first_run());
        prefs.set_first_run(false);
        assert!(!prefs.is_first_run());
        assert_eq!(prefs.launch_count(), 0);
        prefs.increment_launch_count();
        assert_eq!(prefs.launch_count(), 1);
    }

    #[test]
    fn test_checkmarks() {
        let mut prefs = prefs();
        assert!(!prefs.is_checkmark_sequence_reversed());
        prefs.set_checkmark_sequence_reversed(true);
        assert!(prefs.is_checkmark_sequence_reversed());
        assert!(!prefs.is_short_toggle_enabled());
        prefs.set_short_toggle_enabled(true);
        assert!(prefs.is_short_toggle_enabled());
    }

    #[test]
    fn test_developer() {
        let mut prefs = prefs();
        assert!(!prefs.is_developer());
        prefs.set_developer(true);
        assert!(prefs.is_developer());
    }

    #[test]
    fn test_filtering() {
        let mut prefs = prefs();
        assert!(!prefs.show_archived());
        assert!(prefs.show_completed());
        prefs.set_show_archived(true);
        prefs.set_show_completed(false);
        assert!(prefs.show_archived());
        assert!(!prefs.show_completed());
    }

    #[test]
    fn test_midnight_delay() {
        let mut prefs = prefs();
        assert!(!prefs.is_midnight_delay_enabled());
        prefs.set_midnight_delay_enabled(true);
        assert!(prefs.is_midnight_delay_enabled());
        assert_eq!(prefs.midnight_delay_hours(), 3);
    }

    #[test]
    fn first_weekday_defaults_to_the_locale() {
        let mut prefs = prefs();
        prefs.set_locale_first_weekday(2);
        assert_eq!(prefs.first_weekday(), DayOfWeek::Monday);
        prefs.set_first_weekday(7);
        assert_eq!(prefs.first_weekday_int(), 7);
        assert_eq!(prefs.first_weekday(), DayOfWeek::Saturday);
    }

    #[test]
    fn widget_opacity_is_a_string_pref() {
        let mut prefs = prefs();
        assert_eq!(prefs.widget_opacity(), 255);
        prefs.set_widget_opacity(102);
        assert_eq!(prefs.get_string(keys::WIDGET_OPACITY, ""), "102");
        assert_eq!(prefs.widget_opacity(), 102);
    }

    #[test]
    fn setters_record_writes_in_order() {
        let mut prefs = prefs();
        prefs.set_skip_enabled(true);
        prefs.set_question_marks_enabled(true);
        assert_eq!(
            prefs.take_writes(),
            vec![
                (keys::SKIP_ENABLED.to_owned(), "true".to_owned()),
                (keys::UNKNOWN_ENABLED.to_owned(), "true".to_owned()),
            ]
        );
        assert!(prefs.take_writes().is_empty());
        assert!(prefs.is_skip_enabled() && prefs.are_question_marks_enabled());
    }
}
