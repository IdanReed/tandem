//! Pure ViewModel builders for the habit detail screen, the home-screen
//! widgets and reminders, plus the widget/notification entry actions.
//!
//! Every builder is a plain function from domain data (`Habit`,
//! `ComputedHabit`, the original `EntryList`, [`ViewPrefs`], a `Clock`) to a
//! ViewModel struct: no Crux commands, no effects, no `Model`. The Crux app
//! calls them from `view()` and `update()`.
//!
//! The ViewModels are complete enough to render without logic: strings are
//! preformatted in English, colours are palette indices (or small enums whose
//! colour mapping is documented on the type), bar and marker sizes are
//! normalised to `0..=1`, and every chart's columns are listed left to right
//! with their labels. Shell authors: see `docs/core-views.md`.
//!
//! Most of the data shaping here lived in upstream's Android views
//! (`ScoreChart`, `BarChart`, `HistoryChart`, `StreakChart`,
//! `FrequencyChart`, `TargetChart`, the widgets and the notification tray);
//! the card data itself comes from [`habits_domain::cards`].

use facet::Facet;
use serde::{Deserialize, Serialize};

pub mod actions;
pub mod charts;
pub mod format;
pub mod reminders;
pub mod show;
pub mod widgets;

#[cfg(test)]
mod tests;

/// The device-local preferences the builders read. `Default` is upstream's
/// defaults (`core/preferences/Preferences.kt`).
#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct ViewPrefs {
    /// Score card bucket (`pref_score_view_interval`): 0 day, 1 week,
    /// 2 month, 3 quarter, 4 year. Clamped to `0..=4` like upstream's getter.
    pub score_spinner_position: i32,
    /// Bar card bucket for yes/no habits (`pref_bar_card_bool_spinner`):
    /// 0 week … 3 year. Clamped to `0..=3`.
    pub bar_bool_spinner_position: i32,
    /// Bar card bucket for numerical habits
    /// (`pref_bar_card_numerical_spinner`): 0 day … 4 year. Clamped to `0..=4`.
    pub bar_numerical_spinner_position: i32,
    /// `pref_skip_enabled`: the toggle cycle includes SKIP.
    pub skip_enabled: bool,
    /// `pref_unknown_enabled`: the toggle cycle includes UNKNOWN ("?").
    pub question_marks_enabled: bool,
    /// `pref_short_toggle`: a short press toggles, a long press opens the popup.
    pub short_toggle_enabled: bool,
    /// `pref_widget_opacity`: background alpha of single widgets, `0..=255`.
    pub widget_opacity: i32,
    /// Whether the device shows times as `08:30` (true) or `8:30 AM` (false).
    pub use_24_hour_time: bool,
    /// `pref_sticky_notifications` (Android only).
    pub sticky_notifications: bool,
    /// `pref_midnight_delay`: "today" ends at 03:00 instead of midnight.
    pub midnight_delay_enabled: bool,
}

impl Default for ViewPrefs {
    fn default() -> Self {
        ViewPrefs {
            score_spinner_position: 1,
            bar_bool_spinner_position: 0,
            bar_numerical_spinner_position: 0,
            skip_enabled: false,
            question_marks_enabled: false,
            short_toggle_enabled: false,
            widget_opacity: 255,
            use_24_hour_time: false,
            sticky_notifications: false,
            midnight_delay_enabled: false,
        }
    }
}

impl ViewPrefs {
    /// Upstream `Preferences.MIDNIGHT_DELAY_HOURS` when enabled, else 0.
    pub fn midnight_delay_hours(&self) -> i32 {
        if self.midnight_delay_enabled { 3 } else { 0 }
    }

    /// The spinner positions as the domain's card functions take them,
    /// clamped like upstream's preference getters.
    pub fn card_preferences(&self) -> habits_domain::cards::CardPreferences {
        let clamp = |v: i32, max: i32| v.clamp(0, max) as usize;
        habits_domain::cards::CardPreferences {
            score_spinner_position: clamp(self.score_spinner_position, 4),
            bar_bool_spinner_position: clamp(self.bar_bool_spinner_position, 3),
            bar_numerical_spinner_position: clamp(self.bar_numerical_spinner_position, 4),
        }
    }
}

/// A FontAwesome glyph that upstream draws as text
/// (`res/values/fontawesome.xml`). Shells map each to the same icon.
#[derive(Facet, Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(C)]
pub enum Glyph {
    /// `fa_check` (U+F00C).
    Check,
    /// `fa_times` (U+F00D).
    Times,
    /// `fa_skipped` (U+F068).
    Skipped,
    /// `fa_question` (U+F128).
    Question,
    /// `fa_arrow_circle_up` (U+F0AA): a numerical "at least" target.
    ArrowCircleUp,
    /// `fa_arrow_circle_down` (U+F0AB): a numerical "at most" target.
    ArrowCircleDown,
}

/// A spinner (drop-down) of bucket sizes, as on the score and bar cards.
#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct BucketSelector {
    /// Option labels, in spinner order ("Day", "Week", …).
    pub options: Vec<String>,
    /// Index of the selected option. Selecting another sends its index back.
    pub selected: i32,
}

/// What a press on a day (history editor) does, per upstream
/// `HistoryCardPresenter.onDateShortPress` / `onDateLongPress`.
#[derive(Facet, Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(C)]
pub enum DayPressAction {
    /// Write `toggle_value` for that day (with its current notes).
    Toggle,
    /// Open the yes/no popup (yes, no, skip, ?) with notes.
    CheckmarkPopup,
    /// Open the number popup with notes.
    NumberPopup,
}
