//! View models: everything a shell needs to draw, pre-formatted. Colours are
//! palette indices (upstream's 20-colour palette) or contrast levels; the
//! shell resolves them for its theme. Shell-visible types use only structs,
//! enums, `Vec`, `Option`, strings, numbers and booleans (ADR 0005).

use facet::Facet;
use serde::{Deserialize, Serialize};

use crate::event::SettingKey;
use crate::views::Glyph;
use crate::views::reminders::SnoozePickerViewModel;
use crate::views::show::{HistoryEditorViewModel, ShowHabitViewModel};
use crate::views::widgets::{WidgetKind, WidgetPickerViewModel};

#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct ViewModel {
    /// True until the replica, preferences and clock are loaded.
    pub loading: bool,
    pub theme: ThemeVm,
    /// The navigation stack, root first. Draw the last one.
    pub stack: Vec<RouteVm>,
    /// System back at this point leaves the app.
    pub back_exits_app: bool,
    pub list: ListVm,
    /// The habit screen (B4's `build_show_habit`).
    pub detail: Option<ShowHabitViewModel>,
    /// The history editor over the habit screen (B4's
    /// `build_history_editor`).
    pub history_editor: Option<HistoryEditorViewModel>,
    pub edit: Option<EditVm>,
    pub settings: Option<SettingsVm>,
    pub intro: Option<IntroVm>,
    pub about: Option<AboutVm>,
    /// The habit picker of a widget being placed. Independent of `stack`:
    /// it is drawn by the launcher's configure step (Android's configure
    /// activity, an iOS sheet), over whatever the app shows.
    pub widget_config: Option<WidgetConfigVm>,
    pub dialog: Option<DialogVm>,
    pub sync: SyncVm,
}

#[derive(Facet, Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C)]
pub enum RouteVm {
    List,
    Detail,
    Edit,
    Settings,
    Intro,
    About,
}

/// Configuring a placed widget: pick its habit(s), then send
/// `WidgetEvent::Picked { widget_id, .. }`, or `ConfigureCancelled`.
#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct WidgetConfigVm {
    pub widget_id: i32,
    pub kind: WidgetKind,
    pub picker: WidgetPickerViewModel,
}

/// Upstream `AboutActivity` (`about.xml`): the app card, the links card,
/// the developers card and the translators card.
#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct AboutVm {
    pub title: String,
    pub app_name: String,
    pub version: String,
    /// "Links".
    pub links_title: String,
    pub links: Vec<LinkVm>,
    /// "Developers".
    pub developers_title: String,
    pub developers: Vec<String>,
    /// The developers card's last row, a link.
    pub contributors: LinkVm,
    /// "Translators".
    pub translators_title: String,
    /// By language, in upstream's order.
    pub translators: Vec<TranslatorsVm>,
}

/// A language heading (bold, on `contrast20`) and its translators.
#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct TranslatorsVm {
    pub language: String,
    pub names: Vec<String>,
}

#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct LinkVm {
    pub label: String,
    pub url: String,
}

/// Upstream `ThemeSwitcher.apply`: light, dark or pure black.
#[derive(Facet, Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub struct ThemeVm {
    pub dark: bool,
    pub pure_black: bool,
}

/// A colour reference the shell resolves against its theme.
#[derive(Facet, Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C)]
pub enum ColorVm {
    /// Upstream palette index (0–19).
    Palette { index: i32 },
    /// Upstream `contrast40` (low).
    Contrast40,
    /// Upstream `contrast60` (medium).
    Contrast60,
}

// ─────────────────────────────── List ───────────────────────────────

#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct ListVm {
    pub title: String,
    /// Header days, today first (upstream draws index 0 rightmost, or
    /// leftmost when `reverse_days`).
    pub days: Vec<DayVm>,
    pub reverse_days: bool,
    pub rows: Vec<ListRowVm>,
    pub empty: Option<EmptyVm>,
    /// Drag-and-drop reordering is allowed (manual order).
    pub can_reorder: bool,
    pub selection: Option<SelectionVm>,
    pub menu: ListMenuVm,
    /// `Some` while the search bar is open.
    pub search: Option<SearchVm>,
    pub hint: Option<HintVm>,
    pub add_label: String,
}

#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct DayVm {
    pub date: i32,
    /// `MON`.
    pub weekday: String,
    /// Day of the month.
    pub day: String,
}

#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq)]
#[repr(C)]
pub enum ListRowVm {
    /// A category header (long-press renames it).
    Category {
        name: String,
    },
    Habit(HabitRowVm),
}

#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct HabitRowVm {
    pub uuid: String,
    pub name: String,
    /// The row's active colour: the habit's, or medium contrast if archived.
    pub color: ColorVm,
    /// Today's score, 0–1, for the ring (drawn with 1/16 precision).
    pub score: f32,
    pub selected: bool,
    pub is_numerical: bool,
    /// One per header day, today first.
    pub cells: Vec<CellVm>,
}

/// A checkmark or number button (upstream `CheckmarkButtonView` /
/// `NumberButtonView` drawing rules, resolved).
#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct CellVm {
    pub date: i32,
    pub content: CellContent,
    pub color: ColorVm,
    /// Measurable habits: the unit under the number ("" when blank).
    pub unit: String,
    /// The notes dot, in the row's active colour.
    pub has_notes: bool,
}

#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[repr(C)]
pub enum CellContent {
    /// A FontAwesome glyph; `stroked` draws it outlined (YES_AUTO) and
    /// slightly smaller (13 sp, a question mark 12 sp, else 14 sp).
    Glyph { glyph: Glyph, stroked: bool },
    /// A short number (`toShortString`), in bold.
    Number { text: String },
}

#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct EmptyVm {
    pub icon: EmptyIcon,
    pub text: String,
}

#[derive(Facet, Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C)]
pub enum EmptyIcon {
    /// `fa_star_half_o`: no habits at all.
    StarHalf,
    /// `fa_umbrella_beach`: everything filtered out (all done).
    UmbrellaBeach,
}

/// The selection action mode (`ListHabitsSelectionMenu`).
#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct SelectionVm {
    /// The selected count.
    pub title: String,
    pub can_edit: bool,
    pub can_archive: bool,
    pub can_unarchive: bool,
    pub can_notify: bool,
    /// The actions' labels (`list_habits_selection.xml`): Edit and Change
    /// color are icons, the rest the overflow menu.
    pub edit_label: String,
    pub color_label: String,
    pub archive_label: String,
    pub unarchive_label: String,
    pub categorize_label: String,
    pub delete_label: String,
    /// Developer mode's "show the reminder now" ("Reminder").
    pub notify_label: String,
}

/// The toolbar's menus (`list_habits.xml`).
#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct ListMenuVm {
    pub sort: Vec<SortItemVm>,
    pub hide_archived: CheckItemVm,
    pub hide_completed: CheckItemVm,
    pub night_mode: CheckItemVm,
    /// The filter button, which holds the hide items, the sort submenu and
    /// search.
    pub filter_label: String,
    pub sort_label: String,
    pub search_label: String,
    /// The overflow menu.
    pub settings_label: String,
    pub help_label: String,
    pub about_label: String,
    /// iOS: the edit mode that reorders rows, and its done button (beyond
    /// upstream, which drags with a long press).
    pub reorder_label: String,
    pub reorder_done_label: String,
}

#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct SortItemVm {
    pub kind: SortKind,
    pub label: String,
    /// The arrow icon of the current primary order, if this is it.
    pub arrow: Option<SortArrow>,
}

#[derive(Facet, Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C)]
pub enum SortKind {
    Manually,
    ByName,
    ByColor,
    ByScore,
    ByStatus,
}

#[derive(Facet, Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C)]
pub enum SortArrow {
    Up,
    Down,
}

#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct CheckItemVm {
    pub label: String,
    pub checked: bool,
}

#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct SearchVm {
    pub query: String,
    pub hint: String,
}

#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct HintVm {
    pub title: String,
    pub text: String,
}

// ─────────────────────────────── Edit ───────────────────────────────

#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct EditVm {
    /// Changes whenever the form is opened; shells reset their text fields.
    pub form_id: u32,
    pub title: String,
    pub is_numerical: bool,
    pub color: i32,
    pub name: TextFieldVm,
    pub question: TextFieldVm,
    pub notes: TextFieldVm,
    pub category: TextFieldVm,
    /// Yes/no habits: the frequency picker button.
    pub frequency: Option<PickerVm>,
    /// Measurable habits: the every day/week/month picker button.
    pub numerical_frequency: Option<PickerVm>,
    pub unit: Option<TextFieldVm>,
    pub target: Option<TextFieldVm>,
    pub target_type: Option<PickerVm>,
    pub reminder_time: PickerVm,
    /// Hidden while the reminder is off.
    pub reminder_days: Option<PickerVm>,
    pub save_label: String,
    /// The colour button's caption ("Color").
    pub color_label: String,
}

#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct TextFieldVm {
    pub label: String,
    /// Initial text.
    pub text: String,
    pub hint: String,
    pub error: Option<String>,
}

#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct PickerVm {
    pub label: String,
    pub value: String,
}

// ───────────────────────────── Settings ─────────────────────────────

#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct SettingsVm {
    pub title: String,
    pub sections: Vec<SettingsSectionVm>,
}

#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct SettingsSectionVm {
    pub title: String,
    pub items: Vec<SettingItemVm>,
}

#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct SettingItemVm {
    pub key: SettingKey,
    pub title: String,
    pub summary: String,
    pub kind: SettingKind,
    pub enabled: bool,
}

#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[repr(C)]
pub enum SettingKind {
    /// A switch (`Switch` is a Swift keyword).
    Toggle {
        checked: bool,
    },
    /// Opens a choice dialog; `value` is the current choice.
    Choice {
        value: String,
    },
    Action,
}

// ─────────────────────────────── Intro ──────────────────────────────

#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct IntroVm {
    pub pages: Vec<IntroPageVm>,
    pub done_label: String,
    pub next_label: String,
}

#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct IntroPageVm {
    pub title: String,
    pub description: String,
}

// ────────────────────────────── Dialogs ─────────────────────────────

#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq)]
#[repr(C)]
pub enum DialogVm {
    /// `HabitTypeDialog`.
    HabitType {
        yes_no: ChoiceCardVm,
        measurable: ChoiceCardVm,
    },
    /// `CheckmarkDialog`.
    Checkmark {
        color: i32,
        notes: String,
        notes_hint: String,
        show_skip: bool,
        show_unknown: bool,
    },
    /// `NumberDialog`.
    Number {
        color: i32,
        value: String,
        notes: String,
        notes_hint: String,
        show_skip: bool,
        show_unknown: bool,
        save_label: String,
        /// The skip button ("Skip"), shown with `show_skip`.
        skip_label: String,
    },
    /// `ColorPickerDialog`: 20 palette colours.
    ColorPicker {
        title: String,
        selected: i32,
        count: i32,
    },
    /// `CategoryDialog`, and the sync server URL.
    TextInput {
        title: String,
        text: String,
        hint: String,
        /// Validation text under the field (upstream's `EditText.error`):
        /// the server URL dialog stays open with it when Save is refused.
        error: Option<String>,
        confirm_label: String,
        cancel_label: String,
    },
    /// Debug builds: the OIDC issuer and client id used to sign in. Answer
    /// with `AuthServerSaved`.
    AuthServer {
        title: String,
        issuer: TextFieldVm,
        client_id: TextFieldVm,
        confirm_label: String,
        cancel_label: String,
    },
    /// `ConfirmDeleteDialog` and other yes/no questions.
    Confirm {
        title: String,
        message: String,
        confirm_label: String,
        cancel_label: String,
    },
    /// `FrequencyPickerDialog`.
    Frequency(FrequencyPickerVm),
    /// A single-choice list.
    Options {
        title: String,
        options: Vec<String>,
        selected: Option<u32>,
    },
    /// The reminder time picker (`TimePickerDialog`).
    Time {
        hour: i32,
        minute: i32,
        is_24_hour: bool,
        done_label: String,
        clear_label: String,
    },
    /// `WeekdayPickerDialog`: Saturday first.
    Weekdays {
        title: String,
        names: Vec<String>,
        selected: Vec<bool>,
        confirm_label: String,
        cancel_label: String,
    },
    /// `SnoozeDelayPickerActivity`: answer with `SnoozePicked`.
    SnoozePicker(SnoozePickerViewModel),
}

#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct ChoiceCardVm {
    pub title: String,
    pub description: String,
}

/// The frequency picker, prefilled like upstream's `populateViews`. Each
/// option's label is split around its number fields.
#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct FrequencyPickerVm {
    pub selected: crate::event::FrequencyChoice,
    pub every_day_label: String,
    /// `["Every", "days"]`.
    pub every_x_days_label: Vec<String>,
    pub every_x_days: String,
    pub x_times_per_week_label: Vec<String>,
    pub x_times_per_week: String,
    pub x_times_per_month_label: Vec<String>,
    pub x_times_per_month: String,
    pub x_times_per_y_days_label: Vec<String>,
    pub x_times: String,
    pub y_days: String,
    pub save_label: String,
}

// ─────────────────────────────── Sync ───────────────────────────────

#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct SyncVm {
    pub state: SyncStateVm,
    /// "Last synced 14:02", "Never synced", …
    pub label: String,
    /// Local changes not yet on the server.
    pub pending: u32,
    /// "3 changes waiting to sync", while any are.
    pub pending_label: Option<String>,
    pub error: Option<String>,
    pub signed_in: bool,
    pub account: Option<String>,
}

#[derive(Facet, Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C)]
pub enum SyncStateVm {
    /// The core or the stored session hasn't loaded yet: not known to be
    /// signed in or out. A `SyncRequested` sent now still runs.
    Loading,
    SignedOut,
    Idle,
    Syncing,
    Offline,
    Error,
}
