//! The detail screen.
//!
//! - `ShowHabitMenuPresenterTest.testOnEditHabit` is adapted: the menu offers
//!   Edit (the presenter's `showEditHabitScreen` call is the app's job).
//! - The rest checks what the Android card views do with the presenters'
//!   states (`activities/habits/show/views/*CardView.kt`, `ShowHabitView.kt`).
//!   The card data itself is covered by `habits-domain`'s `cards_test.rs`.

use habits_domain::testing::HabitFixtures;
use habits_domain::{Entry, Frequency, Reminder, TargetType, WeekdayList};

use crate::views::charts::SquareState;
use crate::views::show::{ShowMenuAction, build_history_editor, build_show_habit, menu};
use crate::views::{DayPressAction, Glyph, ViewPrefs};

fn actions(items: &[crate::views::show::ShowMenuItem]) -> Vec<ShowMenuAction> {
    items.iter().map(|i| i.action).collect()
}

#[test]
fn test_on_edit_habit() {
    let mut fixtures = HabitFixtures::default();
    let habit = fixtures.create_short_habit();
    let items = menu(&habit.habit);
    let edit = items
        .iter()
        .find(|i| i.action == ShowMenuAction::Edit)
        .unwrap();
    assert_eq!(edit.label, "Edit");
    assert!(edit.show_as_icon);
}

/// `ShowHabitMenuPresenter.canArchive` / `canUnarchive`, in
/// `menu/show_habit.xml` order.
#[test]
fn menu_offers_archive_or_unarchive() {
    let mut fixtures = HabitFixtures::default();
    let mut habit = fixtures.create_short_habit();
    assert_eq!(
        actions(&menu(&habit.habit)),
        [
            ShowMenuAction::Export,
            ShowMenuAction::Archive,
            ShowMenuAction::Delete,
            ShowMenuAction::Edit
        ]
    );
    habit.habit.archived = true;
    assert_eq!(
        actions(&menu(&habit.habit)),
        [
            ShowMenuAction::Export,
            ShowMenuAction::Unarchive,
            ShowMenuAction::Delete,
            ShowMenuAction::Edit
        ]
    );
}

/// `ShowHabitView.setState`: numerical habits hide the overview card and
/// show the target card; `NotesCardView` hides empty notes.
#[test]
fn card_visibility() {
    let mut fixtures = HabitFixtures::default();
    let clock = fixtures.clock;
    let prefs = ViewPrefs::default();

    let yes_no = fixtures.create_short_habit();
    let vm = build_show_habit(
        &yes_no.habit,
        &yes_no.computed,
        &yes_no.original_entries,
        &prefs,
        clock,
    );
    assert!(vm.overview.is_some());
    assert!(vm.target.is_none());
    assert!(vm.notes.is_none());

    let mut run = fixtures.create_numerical_habit();
    run.habit.description = "Around the park".to_owned();
    let vm = build_show_habit(
        &run.habit,
        &run.computed,
        &run.original_entries,
        &prefs,
        clock,
    );
    assert!(vm.overview.is_none());
    let target = vm.target.unwrap();
    assert_eq!(target.title, "Target");
    // Daily frequency: today, week, month, quarter, year.
    let labels: Vec<&str> = target.chart.rows.iter().map(|r| r.label.as_str()).collect();
    assert_eq!(labels, ["Today", "Week", "Month", "Quarter", "Year"]);
    assert_eq!(vm.notes.unwrap().text, "Around the park");
}

/// `SubtitleCardView.setState`.
#[test]
fn subtitle_rows() {
    let mut fixtures = HabitFixtures::default();
    let clock = fixtures.clock;
    let mut run = fixtures.create_numerical_habit();
    run.habit.reminder = Some(Reminder {
        hour: 18,
        minute: 5,
        days: WeekdayList::EVERY_DAY,
    });
    run.habit.category = "  ".to_owned();
    let vm = build_show_habit(
        &run.habit,
        &run.computed,
        &run.original_entries,
        &ViewPrefs::default(),
        clock,
    );
    let s = &vm.subtitle;
    assert_eq!(
        s.question.as_deref(),
        Some("How many miles did you run today?")
    );
    let target = s.target.as_ref().unwrap();
    assert_eq!(target.glyph, Glyph::ArrowCircleUp);
    assert_eq!(target.label, "2 miles");
    assert_eq!(s.frequency_label, "Every day");
    assert_eq!(s.reminder_label, "6:05 PM");
    assert_eq!(s.category, None); // blank

    let mut coffee = fixtures.create_empty_numerical_habit(TargetType::AtMost);
    coffee.habit.question = String::new();
    coffee.habit.unit = String::new();
    coffee.habit.target_value = 2.5;
    coffee.habit.frequency = Frequency::new(3, 7);
    coffee.habit.category = "Diet".to_owned();
    coffee.recompute();
    let prefs = ViewPrefs {
        use_24_hour_time: true,
        ..ViewPrefs::default()
    };
    let vm = build_show_habit(
        &coffee.habit,
        &coffee.computed,
        &coffee.original_entries,
        &prefs,
        clock,
    );
    let s = &vm.subtitle;
    assert_eq!(s.question, None);
    let target = s.target.as_ref().unwrap();
    assert_eq!(target.glyph, Glyph::ArrowCircleDown);
    assert_eq!(target.label, "2.5 "); // upstream's template, empty unit
    assert_eq!(s.frequency_label, "3 times per week");
    assert_eq!(s.reminder_label, "Off");
    assert_eq!(s.category.as_deref(), Some("Diet"));

    let yes_no = fixtures.create_short_habit();
    let vm = build_show_habit(
        &yes_no.habit,
        &yes_no.computed,
        &yes_no.original_entries,
        &prefs,
        clock,
    );
    assert_eq!(vm.subtitle.target, None);
    assert_eq!(vm.subtitle.frequency_label, "2 times in 3 days");
}

/// `OverviewCardView.setState`, with the overview figures upstream's
/// presenter computes for `createLongHabit` (cards_test.rs pins them).
#[test]
fn overview_labels() {
    let mut fixtures = HabitFixtures::default();
    let clock = fixtures.clock;
    let habit = fixtures.create_long_habit();
    let vm = build_show_habit(
        &habit.habit,
        &habit.computed,
        &habit.original_entries,
        &ViewPrefs::default(),
        clock,
    );
    let o = vm.overview.unwrap();
    let card = habits_domain::cards::overview(
        &habit.habit,
        &habit.original_entries,
        &habit.computed,
        clock.today,
    );
    assert_eq!(o.title, "Overview");
    assert_eq!(o.total_label, "44");
    assert_eq!(
        o.score_label,
        format!("{}%", (card.score_today * 100.0).round())
    );
    assert_eq!(o.month_diff_positive, card.score_month_diff >= 0.0);
    assert!(
        o.month_diff_label
            .starts_with(if card.score_month_diff >= 0.0 {
                '+'
            } else {
                '\u{2212}'
            })
    );
    assert_eq!(
        (
            o.score_caption.as_str(),
            o.month_caption.as_str(),
            o.year_caption.as_str(),
            o.total_caption.as_str()
        ),
        ("Score", "Month", "Year", "Total")
    );
}

/// The score and bar spinners: upstream's arrays (`strengthIntervalNames`,
/// `strengthIntervalNamesWithoutDay`) and clamped preference positions.
#[test]
fn bucket_selectors() {
    let mut fixtures = HabitFixtures::default();
    let clock = fixtures.clock;
    let prefs = ViewPrefs {
        score_spinner_position: 9,
        bar_bool_spinner_position: 2,
        bar_numerical_spinner_position: -3,
        ..ViewPrefs::default()
    };

    let yes_no = fixtures.create_long_habit();
    let vm = build_show_habit(
        &yes_no.habit,
        &yes_no.computed,
        &yes_no.original_entries,
        &prefs,
        clock,
    );
    assert_eq!(
        vm.score.bucket.options,
        ["Day", "Week", "Month", "Quarter", "Year"]
    );
    assert_eq!(vm.score.bucket.selected, 4);
    assert_eq!(vm.bar.title, "History");
    assert_eq!(vm.bar.bucket.options, ["Week", "Month", "Quarter", "Year"]);
    assert_eq!(vm.bar.bucket.selected, 2);
    // Quarterly buckets: the chart's bars start at quarter starts.
    assert!(vm.bar.chart.bars.iter().all(|b| b.date.ends_with("-01")));

    let run = fixtures.create_numerical_habit();
    let vm = build_show_habit(
        &run.habit,
        &run.computed,
        &run.original_entries,
        &prefs,
        clock,
    );
    assert_eq!(vm.bar.bucket.options.len(), 5);
    assert_eq!(vm.bar.bucket.selected, 0);
}

/// The history card shows the calendar with today in the last column.
#[test]
fn history_card() {
    let mut fixtures = HabitFixtures::default();
    let clock = fixtures.clock;
    let habit = fixtures.create_short_habit();
    let vm = build_show_habit(
        &habit.habit,
        &habit.computed,
        &habit.original_entries,
        &ViewPrefs::default(),
        clock,
    );
    assert_eq!(vm.history.title, "Calendar");
    assert_eq!(vm.history.edit_label, "Edit");
    let chart = &vm.history.chart;
    assert_eq!(
        chart.columns.len(),
        crate::views::charts::MIN_HISTORY_COLUMNS
    );
    let last = chart.columns.last().unwrap();
    let today = last.cells.last().unwrap();
    assert!(today.is_today);
    assert_eq!(today.day, clock.today.days_since_2000());
    assert_eq!(today.square, SquareState::On);
    assert!(today.edit.is_none());
}

/// `HistoryCardPresenter.onDateShortPress` / `onDateLongPress`.
#[test]
fn history_editor_press_actions() {
    let mut fixtures = HabitFixtures::default();
    let clock = fixtures.clock;
    let habit = fixtures.create_short_habit();

    let long_toggles =
        build_history_editor(&habit.habit, &habit.computed, &ViewPrefs::default(), clock);
    let cell = long_toggles
        .chart
        .columns
        .last()
        .unwrap()
        .cells
        .last()
        .unwrap();
    let edit = cell.edit.as_ref().unwrap();
    assert_eq!(edit.short_press, DayPressAction::CheckmarkPopup);
    assert_eq!(edit.long_press, DayPressAction::Toggle);

    let short_toggle = ViewPrefs {
        short_toggle_enabled: true,
        skip_enabled: true,
        ..ViewPrefs::default()
    };
    let editor = build_history_editor(&habit.habit, &habit.computed, &short_toggle, clock);
    let cell = editor.chart.columns.last().unwrap().cells.last().unwrap();
    let edit = cell.edit.as_ref().unwrap();
    assert_eq!(edit.short_press, DayPressAction::Toggle);
    assert_eq!(edit.long_press, DayPressAction::CheckmarkPopup);
    assert_eq!(edit.value, Entry::YES_MANUAL);
    assert_eq!(edit.toggle_value, Entry::SKIP);

    let run = fixtures.create_numerical_habit();
    let editor = build_history_editor(&run.habit, &run.computed, &short_toggle, clock);
    assert!(editor.is_numerical);
    let cell = editor.chart.columns.last().unwrap().cells.last().unwrap();
    let edit = cell.edit.as_ref().unwrap();
    assert_eq!(edit.short_press, DayPressAction::NumberPopup);
    assert_eq!(edit.long_press, DayPressAction::NumberPopup);
    assert_eq!(edit.value, 100);
}

/// The editor carries each day's computed value and notes; days before the
/// first entry are UNKNOWN.
#[test]
fn history_editor_values_and_notes() {
    let mut fixtures = HabitFixtures::default();
    let clock = fixtures.clock;
    let habit = fixtures.create_short_habit();
    let editor = build_history_editor(&habit.habit, &habit.computed, &ViewPrefs::default(), clock);
    let find = |offset: i32| {
        let day = clock.today.minus(offset).days_since_2000();
        editor
            .chart
            .columns
            .iter()
            .flat_map(|c| &c.cells)
            .find(|c| c.day == day)
            .and_then(|c| c.edit.clone())
            .unwrap()
    };
    assert_eq!(find(1).notes, "Sick");
    assert_eq!(find(2).notes, "Forgot to do it, really");
    assert_eq!(find(2).value, Entry::YES_AUTO);
    assert_eq!(find(60).value, Entry::UNKNOWN);
    assert_eq!(find(60).toggle_value, Entry::YES_MANUAL);
    // Every cell is editable and future days are absent.
    let cells: Vec<_> = editor.chart.columns.iter().flat_map(|c| &c.cells).collect();
    assert!(cells.iter().all(|c| c.edit.is_some()));
    assert!(cells.iter().all(|c| c.day <= clock.today.days_since_2000()));
}
