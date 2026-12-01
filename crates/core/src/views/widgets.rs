//! Home-screen widgets: the six upstream types (`uhabits-android/.../widgets/`)
//! and their stacked multi-habit variants, plus the habit picker that
//! configures them.
//!
//! A widget with exactly one habit is a single widget; with any other number
//! it is a stack (`*WidgetProvider.getWidgetFromId`). Upstream draws widgets
//! with `WidgetTheme`: white text on the habit's palette colours over a
//! translucent card background.

use facet::Facet;
use serde::{Deserialize, Serialize};

use habits_domain::cards;
use habits_domain::list::{ListHabit, SortOrder, sorted};
use habits_domain::{Clock, ComputedHabit, Entry, EntryList, Habit, LocalDate};

use super::charts::{
    self, FrequencyChartViewModel, HistoryChartViewModel, MIN_FREQUENCY_COLUMNS,
    MIN_HISTORY_COLUMNS, ScoreChartViewModel, StreakChartViewModel, TargetChartViewModel,
};
use super::format::{self, strings};
use super::{Glyph, ViewPrefs};

/// The widget types, numbered like upstream's `StackWidgetType`.
#[derive(Facet, Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(C)]
pub enum WidgetKind {
    Checkmark,
    Frequency,
    /// "Habit strength".
    Score,
    History,
    Streaks,
    Target,
}

/// What tapping a widget does.
#[derive(Facet, Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(C)]
pub enum WidgetTap {
    /// Toggle the habit on `day` (`WidgetBehavior.onToggleRepetition`).
    ToggleToday,
    /// Open the app's value popup for `day`: the number popup for numerical
    /// habits, the yes/no popup otherwise (`ListHabitsBehavior.onEdit`).
    EditToday,
    /// Open the habit's detail screen.
    OpenHabit,
}

/// A widget's view: one habit, a stack, or an error.
#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq)]
#[repr(C)]
pub enum WidgetViewModel {
    Single(HabitWidgetViewModel),
    Stack(StackWidgetViewModel),
    /// Upstream's error widget (`widget_error.xml`): a configured habit no
    /// longer exists.
    Error {
        label: String,
    },
}

/// A stacked widget (`StackWidget`): one card per habit, swiped through.
#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct StackWidgetViewModel {
    pub kind: WidgetKind,
    /// In the configured order. Each has full background opacity.
    pub items: Vec<HabitWidgetViewModel>,
    /// Shown when there are no items (white, bold, centred).
    pub empty_label: String,
}

/// One habit's widget (or one card of a stack).
#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct HabitWidgetViewModel {
    pub uuid: String,
    /// The habit name: the checkmark widget's label, the graph widgets' title.
    pub title: String,
    /// Palette index (resolve with upstream's `WidgetTheme` palette).
    pub color: i32,
    /// Alpha of the rounded card background, `0..=255`.
    pub background_alpha: i32,
    /// Alpha of the card's black drop shadow, `0..=255`.
    pub shadow_alpha: i32,
    pub tap: WidgetTap,
    /// The day a `ToggleToday` / `EditToday` tap acts on (days since 2000).
    pub day: i32,
    pub content: WidgetContent,
}

/// The body of a habit widget.
#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq)]
#[repr(C)]
pub enum WidgetContent {
    Checkmark(CheckmarkWidgetContent),
    Frequency(FrequencyChartViewModel),
    Score(ScoreChartViewModel),
    History(HistoryChartViewModel),
    Streaks(StreakChartViewModel),
    Target(TargetChartViewModel),
}

/// The checkmark widget (`CheckmarkWidgetView`): a score ring around today's
/// state, with the habit name below.
#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct CheckmarkWidgetContent {
    /// True: habit-colour background, `contrast0` (white) ring, text and
    /// label. False: card background, `contrast60` foreground.
    pub checked: bool,
    /// The ring's filled fraction: today's score (0.01 steps).
    pub ring_fraction: f32,
    /// Inside the ring.
    pub label: CheckmarkLabel,
    /// Draw the label outlined instead of filled (yes/no, YES_AUTO).
    pub stroked_label: bool,
}

/// The checkmark widget's centre: a glyph (yes/no) or today's amount.
#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[repr(C)]
pub enum CheckmarkLabel {
    Glyph(Glyph),
    Text(String),
}

/// The habit picker shown when a widget is added (`HabitPickerDialog`).
#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct WidgetPickerViewModel {
    /// Habits the widget type accepts, in list order. Picking one
    /// configures the widget with it.
    pub items: Vec<WidgetPickerItem>,
    /// Set (and shown instead of the list) when there is nothing to pick.
    pub empty_message: Option<String>,
}

/// One pickable habit.
#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct WidgetPickerItem {
    pub uuid: String,
    pub name: String,
}

/// A habit with everything a widget reads.
#[derive(Clone, Copy, Debug)]
pub struct WidgetHabit<'a> {
    pub habit: &'a Habit,
    pub original_entries: &'a EntryList,
    pub computed: &'a ComputedHabit,
}

/// Shadow alpha of opaque cards and checkmark widgets (`setShadowAlpha(0x4f)`).
const OPAQUE_SHADOW_ALPHA: i32 = 0x4f;
/// The theme's default (`widgetShadowAlpha` 0.25 × 255).
const DEFAULT_SHADOW_ALPHA: i32 = 63;

/// The empty view of a stack (`*_stackview_widget.xml`). Upstream's target
/// stack reuses the streaks string.
pub fn stack_empty_label(kind: WidgetKind) -> &'static str {
    match kind {
        WidgetKind::Checkmark => strings::CHECKMARK_STACK_WIDGET,
        WidgetKind::Frequency => strings::FREQUENCY_STACK_WIDGET,
        WidgetKind::Score => strings::SCORE_STACK_WIDGET,
        WidgetKind::History => strings::HISTORY_STACK_WIDGET,
        WidgetKind::Streaks | WidgetKind::Target => strings::STREAKS_STACK_WIDGET,
    }
}

/// The widget for `habits` (`*WidgetProvider.getWidgetFromId`): a single
/// widget for one habit, a stack otherwise. Callers report a configured
/// habit that no longer exists with [`habit_not_found_widget`].
pub fn build_widget(
    kind: WidgetKind,
    habits: &[WidgetHabit<'_>],
    prefs: &ViewPrefs,
    clock: Clock,
) -> WidgetViewModel {
    if let [habit] = habits {
        return WidgetViewModel::Single(build_habit_widget(kind, habit, None, prefs, clock));
    }
    // StackWidgetType.getPendingIntentTemplate / getIntentFillIn: one
    // numerical habit makes every checkmark card open the value popup.
    let contains_numerical = habits.iter().any(|h| h.habit.is_numerical());
    let items = habits
        .iter()
        .map(|h| build_habit_widget(kind, h, Some(contains_numerical), prefs, clock))
        .collect();
    WidgetViewModel::Stack(StackWidgetViewModel {
        kind,
        items,
        empty_label: stack_empty_label(kind).to_owned(),
    })
}

/// The error widget for a configured habit that no longer exists
/// (`BaseWidgetProvider.drawErrorWidget`).
pub fn habit_not_found_widget() -> WidgetViewModel {
    WidgetViewModel::Error {
        label: strings::HABIT_NOT_FOUND.to_owned(),
    }
}

/// One habit's widget. `stack` is `None` for a single widget, or whether
/// the stack holds any numerical habit.
pub fn build_habit_widget(
    kind: WidgetKind,
    h: &WidgetHabit<'_>,
    stack: Option<bool>,
    prefs: &ViewPrefs,
    clock: Clock,
) -> HabitWidgetViewModel {
    let habit = h.habit;
    let today = clock.today;
    // BaseWidget.preferedBackgroundAlpha
    let alpha = if stack.is_some() {
        255
    } else {
        prefs.widget_opacity.clamp(0, 255)
    };
    // Graph widgets: `if (preferedBackgroundAlpha >= 255) setShadowAlpha(0x4f)`.
    let graph_shadow = if alpha >= 255 {
        OPAQUE_SHADOW_ALPHA
    } else {
        DEFAULT_SHADOW_ALPHA
    };
    let card_prefs = prefs.card_preferences();

    let (content, tap, background_alpha, shadow_alpha) = match kind {
        WidgetKind::Checkmark => {
            let (content, checked) = checkmark_content(habit, h.computed, prefs, today);
            let edit = match stack {
                Some(contains_numerical) => contains_numerical,
                None => habit.is_numerical(),
            };
            let tap = if edit {
                WidgetTap::EditToday
            } else {
                WidgetTap::ToggleToday
            };
            // CheckmarkWidgetView.refresh sets the background paint's colour
            // to the opaque habit colour when checked, dropping the alpha.
            let background_alpha = if checked { 255 } else { alpha };
            (content, tap, background_alpha, OPAQUE_SHADOW_ALPHA)
        }
        WidgetKind::History => {
            let card = cards::history(habit, h.computed, clock);
            let chart = charts::history_chart(&card, MIN_HISTORY_COLUMNS);
            (
                WidgetContent::History(chart),
                WidgetTap::OpenHabit,
                alpha,
                graph_shadow,
            )
        }
        WidgetKind::Score => {
            let card = cards::score(habit, h.computed, clock, card_prefs.score_spinner_position);
            let chart = charts::score_chart(&card);
            (
                WidgetContent::Score(chart),
                WidgetTap::OpenHabit,
                alpha,
                graph_shadow,
            )
        }
        WidgetKind::Streaks => {
            let chart = charts::streak_chart(&h.computed.best_streaks(STREAK_WIDGET_ROWS));
            (
                WidgetContent::Streaks(chart),
                WidgetTap::OpenHabit,
                alpha,
                graph_shadow,
            )
        }
        WidgetKind::Frequency => {
            let card = cards::frequency(habit, h.original_entries, clock.first_weekday);
            let chart = charts::frequency_chart(&card, today, MIN_FREQUENCY_COLUMNS);
            (
                WidgetContent::Frequency(chart),
                WidgetTap::OpenHabit,
                alpha,
                graph_shadow,
            )
        }
        WidgetKind::Target => {
            let card = cards::target(habit, h.computed, clock);
            let chart = charts::target_chart(&card);
            (
                WidgetContent::Target(chart),
                WidgetTap::OpenHabit,
                alpha,
                graph_shadow,
            )
        }
    };

    HabitWidgetViewModel {
        uuid: habit.uuid.clone(),
        title: habit.name.clone(),
        color: habit.color.0,
        background_alpha,
        shadow_alpha,
        tap,
        day: today.days_since_2000(),
        content,
    }
}

/// The most streaks a streak widget lists (the detail card's count);
/// smaller widgets show the rows with the lowest `length_rank`.
pub const STREAK_WIDGET_ROWS: usize = 10;

/// `CheckmarkWidget.refreshData` + `CheckmarkWidgetView.refresh`. Also
/// returns whether the widget shows as checked.
fn checkmark_content(
    habit: &Habit,
    computed: &ComputedHabit,
    prefs: &ViewPrefs,
    today: LocalDate,
) -> (WidgetContent, bool) {
    let entry_value = computed.computed_entries.get_value(today);
    let is_numerical = habit.is_numerical();
    let entry_state = if is_numerical {
        if computed.is_completed_on(today) {
            Entry::YES_MANUAL
        } else {
            Entry::NO
        }
    } else {
        entry_value
    };
    let checked = matches!(
        entry_state,
        Entry::YES_MANUAL | Entry::SKIP | Entry::YES_AUTO
    );
    let label = if is_numerical {
        CheckmarkLabel::Text(format::to_short_string(
            f64::from(entry_value.max(0)) / 1000.0,
        ))
    } else {
        CheckmarkLabel::Glyph(match entry_state {
            Entry::YES_MANUAL | Entry::YES_AUTO => Glyph::Check,
            Entry::SKIP => Glyph::Skipped,
            Entry::UNKNOWN if prefs.question_marks_enabled => Glyph::Question,
            _ => Glyph::Times,
        })
    };
    let score = computed.score(today).value as f32;
    let content = CheckmarkWidgetContent {
        checked,
        ring_fraction: charts::ring_fraction(score),
        label,
        stroked_label: !is_numerical && entry_state == Entry::YES_AUTO,
    };
    (WidgetContent::Checkmark(content), checked)
}

/// `HabitPickerDialog` (and its `Boolean…` / `Numerical…` subclasses, which
/// the streak and target widgets use): unarchived habits in list order.
pub fn build_widget_picker<T: ListHabit>(
    kind: WidgetKind,
    habits: &[T],
    today: LocalDate,
) -> WidgetPickerViewModel {
    let (hide_numerical, hide_boolean, empty) = match kind {
        WidgetKind::Streaks => (true, false, strings::NO_BOOLEAN_HABITS),
        WidgetKind::Target => (false, true, strings::NO_NUMERICAL_HABITS),
        _ => (false, false, strings::NO_HABITS),
    };
    let order = SortOrder::default();
    let items: Vec<WidgetPickerItem> = sorted(habits, order.primary, order.secondary, today)
        .into_iter()
        .map(|item| item.habit())
        .filter(|h| !h.archived)
        .filter(|h| !(h.is_numerical() && hide_numerical))
        .filter(|h| !(!h.is_numerical() && hide_boolean))
        .map(|h| WidgetPickerItem {
            uuid: h.uuid.clone(),
            name: h.name.clone(),
        })
        .collect();
    WidgetPickerViewModel {
        empty_message: items.is_empty().then(|| empty.to_owned()),
        items,
    }
}
