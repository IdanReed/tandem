//! The habit detail screen (`ShowHabitActivity`): toolbar, menu and cards.
//!
//! Card data comes from [`habits_domain::cards::show_habit`] (upstream
//! `ShowHabitPresenter.buildState`); this module adds what the Android card
//! views computed (`activities/habits/show/views/*CardView.kt`): labels,
//! visibility, spinner state and the charts of [`super::charts`].

use facet::Facet;
use serde::{Deserialize, Serialize};

use habits_domain::cards::{self, BAR_BOOL_BUCKET_SIZES, BAR_NUMERICAL_BUCKET_SIZES};
use habits_domain::{Clock, ComputedHabit, EntryList, Habit, TargetType};

use super::charts::{
    self, BarChartViewModel, FrequencyChartViewModel, HistoryChartViewModel, MIN_FREQUENCY_COLUMNS,
    MIN_HISTORY_COLUMNS, ScoreChartViewModel, StreakChartViewModel, TargetChartViewModel,
};
use super::format::{self, strings};
use super::{BucketSelector, Glyph, ViewPrefs};

/// The detail screen. Cards are listed in upstream's layout order
/// (`show_habit.xml`); a `None` card is hidden.
#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct ShowHabitViewModel {
    pub uuid: String,
    /// Toolbar title: the habit name.
    pub title: String,
    /// Palette index (0..20) of the toolbar and card accents.
    pub color: i32,
    pub is_numerical: bool,
    pub archived: bool,
    /// Toolbar menu, in upstream's menu order (`menu/show_habit.xml`).
    pub menu: Vec<ShowMenuItem>,
    pub subtitle: SubtitleCardViewModel,
    /// Hidden when the habit has no notes (description).
    pub notes: Option<NotesCardViewModel>,
    /// Yes/no habits only.
    pub overview: Option<OverviewCardViewModel>,
    /// Numerical habits only.
    pub target: Option<TargetCardViewModel>,
    pub score: ScoreCardViewModel,
    pub bar: BarCardViewModel,
    pub history: HistoryCardViewModel,
    pub streaks: StreakCardViewModel,
    pub frequency: FrequencyCardViewModel,
}

/// A detail-screen menu action (`ShowHabitMenu.onOptionsItemSelected`).
#[derive(Facet, Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(C)]
pub enum ShowMenuAction {
    /// Export this habit as CSV and share the file.
    Export,
    Archive,
    Unarchive,
    /// Ask for confirmation, then delete and close the screen.
    Delete,
    /// Open the edit screen.
    Edit,
}

/// One toolbar menu entry.
#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct ShowMenuItem {
    pub action: ShowMenuAction,
    pub label: String,
    /// Shown as a toolbar icon (if room) instead of in the overflow menu.
    pub show_as_icon: bool,
}

/// The subtitle card (`SubtitleCardView`): question, target, frequency,
/// reminder and category rows.
#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct SubtitleCardViewModel {
    /// In the habit colour; hidden when `None` (an empty question).
    pub question: Option<String>,
    /// Numerical habits only: icon and "2 miles".
    pub target: Option<SubtitleTarget>,
    /// After a calendar icon: "Every day", "3 times per week", …
    pub frequency_label: String,
    /// After a bell icon: "8:30 AM", or "Off".
    pub reminder_label: String,
    /// After a tag icon; the row is hidden when `None` (a blank category).
    pub category: Option<String>,
}

/// The subtitle's target row.
#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct SubtitleTarget {
    /// `ArrowCircleUp` for "at least", `ArrowCircleDown` for "at most".
    pub glyph: Glyph,
    /// `"${targetValue.toShortString()} ${unit}"`.
    pub label: String,
}

/// The notes card: the habit's description as plain text.
#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct NotesCardViewModel {
    pub text: String,
}

/// The overview card (`OverviewCardView`): a score ring and four figures.
#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct OverviewCardViewModel {
    pub title: String,
    /// The ring's filled fraction (today's score, 0.01 steps), in the habit colour.
    pub ring_fraction: f32,
    /// Today's score, e.g. "47%", in the habit colour.
    pub score_label: String,
    pub score_caption: String,
    /// Change over the last 30 days, e.g. "+12%" or "−3%".
    pub month_diff_label: String,
    /// The month figure uses the habit colour when true, else `contrast60`.
    pub month_diff_positive: bool,
    pub month_caption: String,
    /// Change over the last 365 days.
    pub year_diff_label: String,
    pub year_diff_positive: bool,
    pub year_caption: String,
    /// Number of YES_MANUAL entries, in the habit colour.
    pub total_label: String,
    pub total_caption: String,
}

/// The target card (numerical habits).
#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct TargetCardViewModel {
    pub title: String,
    pub chart: TargetChartViewModel,
}

/// The score card: a bucket spinner and the score line chart.
#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct ScoreCardViewModel {
    pub title: String,
    /// Day, Week, Month, Quarter, Year (`score_spinner_position`).
    pub bucket: BucketSelector,
    pub chart: ScoreChartViewModel,
}

/// The bar card ("History"): a bucket spinner and the bar chart.
#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct BarCardViewModel {
    pub title: String,
    /// Numerical habits: Day … Year (`bar_numerical_spinner_position`);
    /// yes/no habits: Week … Year (`bar_bool_spinner_position`).
    pub bucket: BucketSelector,
    pub chart: BarChartViewModel,
}

/// The history card ("Calendar"): the calendar grid and an edit button
/// that opens the history editor.
#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct HistoryCardViewModel {
    pub title: String,
    pub edit_label: String,
    pub chart: HistoryChartViewModel,
}

/// The best-streaks card.
#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct StreakCardViewModel {
    pub title: String,
    pub chart: StreakChartViewModel,
}

/// The frequency (weekday punchcard) card.
#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct FrequencyCardViewModel {
    pub title: String,
    pub chart: FrequencyChartViewModel,
}

/// The history editor dialog (`HistoryEditorDialog`): the calendar grid of
/// the history card, with each day's value, notes, toggle target and what
/// short and long presses do. Days after today are absent.
#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct HistoryEditorViewModel {
    pub uuid: String,
    /// Palette index of the "on" squares.
    pub color: i32,
    pub is_numerical: bool,
    pub chart: HistoryChartViewModel,
}

fn bucket_options(sizes: &[i32]) -> Vec<String> {
    sizes
        .iter()
        .map(|&size| {
            match size {
                1 => strings::DAY,
                7 => strings::WEEK,
                31 => strings::MONTH,
                92 => strings::QUARTER,
                _ => strings::YEAR,
            }
            .to_owned()
        })
        .collect()
}

/// `ShowHabitMenu.onCreateOptionsMenu`: archive or unarchive by state
/// (`ShowHabitMenuPresenter.canArchive` / `canUnarchive`). Upstream's
/// developer-only "Randomize" item is left out.
pub fn menu(habit: &Habit) -> Vec<ShowMenuItem> {
    let item = |action, label: &str, show_as_icon| ShowMenuItem {
        action,
        label: label.to_owned(),
        show_as_icon,
    };
    let archive = if habit.archived {
        item(ShowMenuAction::Unarchive, strings::UNARCHIVE, false)
    } else {
        item(ShowMenuAction::Archive, strings::ARCHIVE, false)
    };
    vec![
        item(ShowMenuAction::Export, strings::EXPORT, false),
        archive,
        item(ShowMenuAction::Delete, strings::DELETE, false),
        item(ShowMenuAction::Edit, strings::EDIT, true),
    ]
}

/// `SubtitleCardView.setState`.
fn subtitle(card: &cards::SubtitleCard, prefs: &ViewPrefs) -> SubtitleCardViewModel {
    SubtitleCardViewModel {
        question: (!card.question.is_empty()).then(|| card.question.clone()),
        target: card.is_numerical.then(|| SubtitleTarget {
            glyph: match card.target_type {
                TargetType::AtLeast => Glyph::ArrowCircleUp,
                TargetType::AtMost => Glyph::ArrowCircleDown,
            },
            label: format!(
                "{} {}",
                format::to_short_string(card.target_value),
                card.unit
            ),
        }),
        frequency_label: format::frequency_label(card.frequency),
        reminder_label: card.reminder.map_or_else(
            || strings::REMINDER_OFF.to_owned(),
            |r| format::time_of_day(r.hour, r.minute, prefs.use_24_hour_time),
        ),
        category: (!habits_domain::jvm::trim(&card.category).is_empty())
            .then(|| card.category.clone()),
    }
}

/// `OverviewCardView.setState`.
fn overview(card: &cards::OverviewCard) -> OverviewCardViewModel {
    OverviewCardViewModel {
        title: strings::OVERVIEW.to_owned(),
        ring_fraction: charts::ring_fraction(card.score_today),
        score_label: format::percent(card.score_today),
        score_caption: strings::SCORE.to_owned(),
        month_diff_label: format::signed_percent(card.score_month_diff),
        month_diff_positive: card.score_month_diff >= 0.0,
        month_caption: strings::MONTH.to_owned(),
        year_diff_label: format::signed_percent(card.score_year_diff),
        year_diff_positive: card.score_year_diff >= 0.0,
        year_caption: strings::YEAR.to_owned(),
        total_label: card.total_count.to_string(),
        total_caption: strings::TOTAL.to_owned(),
    }
}

/// The detail screen of `habit` (upstream `ShowHabitPresenter.buildState`
/// plus `ShowHabitView.setState` and the card views).
///
/// `computed` must come from `habits_domain::recompute(habit,
/// original_entries, clock)`.
pub fn build_show_habit(
    habit: &Habit,
    computed: &ComputedHabit,
    original_entries: &EntryList,
    prefs: &ViewPrefs,
    clock: Clock,
) -> ShowHabitViewModel {
    let state = cards::show_habit(
        habit,
        original_entries,
        computed,
        clock,
        prefs.card_preferences(),
    );
    let is_numerical = state.is_numerical;
    let (bar_sizes, bar_selected): (&[i32], usize) = if is_numerical {
        (
            &BAR_NUMERICAL_BUCKET_SIZES,
            state.bar.numerical_spinner_position,
        )
    } else {
        (&BAR_BOOL_BUCKET_SIZES, state.bar.bool_spinner_position)
    };
    ShowHabitViewModel {
        uuid: habit.uuid.clone(),
        title: state.title.clone(),
        color: state.color.0,
        is_numerical,
        archived: habit.archived,
        menu: menu(habit),
        subtitle: subtitle(&state.subtitle, prefs),
        notes: (!state.notes.description.is_empty()).then(|| NotesCardViewModel {
            text: state.notes.description.clone(),
        }),
        overview: (!is_numerical).then(|| overview(&state.overview)),
        target: is_numerical.then(|| TargetCardViewModel {
            title: strings::TARGET.to_owned(),
            chart: charts::target_chart(&state.target),
        }),
        score: ScoreCardViewModel {
            title: strings::SCORE.to_owned(),
            bucket: BucketSelector {
                options: bucket_options(&cards::SCORE_BUCKET_SIZES),
                selected: state.scores.spinner_position as i32,
            },
            chart: charts::score_chart(&state.scores),
        },
        bar: BarCardViewModel {
            title: strings::HISTORY.to_owned(),
            bucket: BucketSelector {
                options: bucket_options(bar_sizes),
                selected: bar_selected as i32,
            },
            chart: charts::bar_chart(&state.bar),
        },
        history: HistoryCardViewModel {
            title: strings::CALENDAR.to_owned(),
            edit_label: strings::EDIT.to_owned(),
            chart: charts::history_chart(&state.history, MIN_HISTORY_COLUMNS),
        },
        streaks: StreakCardViewModel {
            title: strings::BEST_STREAKS.to_owned(),
            chart: charts::streak_chart(&state.streaks.best_streaks),
        },
        frequency: FrequencyCardViewModel {
            title: strings::FREQUENCY.to_owned(),
            chart: charts::frequency_chart(&state.frequency, clock.today, MIN_FREQUENCY_COLUMNS),
        },
    }
}

/// The history editor of `habit` (`HistoryEditorDialog.refreshData` with
/// `HistoryCardPresenter`'s press handling).
pub fn build_history_editor(
    habit: &Habit,
    computed: &ComputedHabit,
    prefs: &ViewPrefs,
    clock: Clock,
) -> HistoryEditorViewModel {
    HistoryEditorViewModel {
        uuid: habit.uuid.clone(),
        color: habit.color.0,
        is_numerical: habit.is_numerical(),
        chart: charts::history_editor_chart(habit, computed, prefs, clock, MIN_HISTORY_COLUMNS),
    }
}
