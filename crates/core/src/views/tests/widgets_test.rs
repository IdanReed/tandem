//! Widgets. Upstream's widget tests render bitmaps on a device
//! (`uhabits-android/src/androidTest/.../widgets/*Test.kt`); these check
//! what the widget classes feed their views (`CheckmarkWidget.refreshData`,
//! `CheckmarkWidgetView.refresh`, `BaseWidget.preferedBackgroundAlpha`,
//! `StackWidgetType`, `*WidgetProvider`, `HabitPickerDialog`).

use habits_domain::testing::{FixtureHabit, HabitFixtures};
use habits_domain::{Entry, Frequency, LocalDate, TargetType};

use crate::views::charts::MIN_HISTORY_COLUMNS;
use crate::views::widgets::{
    CheckmarkLabel, CheckmarkWidgetContent, HabitWidgetViewModel, WidgetContent, WidgetHabit,
    WidgetKind, WidgetTap, WidgetViewModel, build_widget, build_widget_picker,
    habit_not_found_widget,
};
use crate::views::{Glyph, ViewPrefs};

fn input(h: &FixtureHabit) -> WidgetHabit<'_> {
    WidgetHabit {
        habit: &h.habit,
        original_entries: &h.original_entries,
        computed: &h.computed,
    }
}

fn single(vm: WidgetViewModel) -> HabitWidgetViewModel {
    match vm {
        WidgetViewModel::Single(w) => w,
        other => panic!("expected a single widget, got {other:?}"),
    }
}

fn checkmark(w: &HabitWidgetViewModel) -> &CheckmarkWidgetContent {
    match &w.content {
        WidgetContent::Checkmark(c) => c,
        other => panic!("expected a checkmark widget, got {other:?}"),
    }
}

/// A yes/no habit whose computed value today is `value`.
fn yes_no_today(fixtures: &mut HabitFixtures, value: i32) -> FixtureHabit {
    let mut h = fixtures.create_empty_habit();
    let today = fixtures.clock.today;
    h.original_entries.add(Entry::new(today, value));
    h.recompute();
    h
}

fn checkmark_widget(
    h: &FixtureHabit,
    prefs: &ViewPrefs,
    fixtures: &HabitFixtures,
) -> HabitWidgetViewModel {
    single(build_widget(
        WidgetKind::Checkmark,
        &[input(h)],
        prefs,
        fixtures.clock,
    ))
}

#[test]
fn checkmark_widget_yes_no_states() {
    let mut fixtures = HabitFixtures::default();
    let prefs = ViewPrefs {
        widget_opacity: 128,
        ..ViewPrefs::default()
    };

    let done = yes_no_today(&mut fixtures, Entry::YES_MANUAL);
    let w = checkmark_widget(&done, &prefs, &fixtures);
    let c = checkmark(&w);
    assert!(c.checked);
    assert_eq!(c.label, CheckmarkLabel::Glyph(Glyph::Check));
    assert!(!c.stroked_label);
    // Checked: the opaque habit colour replaces the translucent background.
    assert_eq!(w.background_alpha, 255);
    assert_eq!(w.shadow_alpha, 0x4f);
    assert_eq!(w.tap, WidgetTap::ToggleToday);
    assert_eq!(w.day, fixtures.clock.today.days_since_2000());
    assert_eq!(w.title, "Meditate");

    let not_done = yes_no_today(&mut fixtures, Entry::NO);
    let w = checkmark_widget(&not_done, &prefs, &fixtures);
    assert!(!checkmark(&w).checked);
    assert_eq!(checkmark(&w).label, CheckmarkLabel::Glyph(Glyph::Times));
    assert_eq!(w.background_alpha, 128);

    let skipped = yes_no_today(&mut fixtures, Entry::SKIP);
    let w = checkmark_widget(&skipped, &prefs, &fixtures);
    assert!(checkmark(&w).checked);
    assert_eq!(checkmark(&w).label, CheckmarkLabel::Glyph(Glyph::Skipped));

    // UNKNOWN: "?" only with question marks enabled.
    let unknown = fixtures.create_empty_habit();
    let w = checkmark_widget(&unknown, &prefs, &fixtures);
    assert!(!checkmark(&w).checked);
    assert_eq!(checkmark(&w).label, CheckmarkLabel::Glyph(Glyph::Times));
    let qm = ViewPrefs {
        question_marks_enabled: true,
        ..prefs.clone()
    };
    let w = checkmark_widget(&unknown, &qm, &fixtures);
    assert_eq!(checkmark(&w).label, CheckmarkLabel::Glyph(Glyph::Question));
}

/// YES_AUTO draws an outlined check.
#[test]
fn checkmark_widget_yes_auto_is_stroked() {
    let mut fixtures = HabitFixtures::default();
    let mut h = fixtures.create_empty_habit();
    // Once in 3 days: yesterday's check covers today.
    h.habit.frequency = Frequency::new(1, 3);
    h.original_entries
        .add(Entry::new(fixtures.clock.today.minus(1), Entry::YES_MANUAL));
    h.recompute();
    assert_eq!(
        h.computed.computed_entries.get_value(fixtures.clock.today),
        Entry::YES_AUTO
    );
    let w = checkmark_widget(&h, &ViewPrefs::default(), &fixtures);
    let c = checkmark(&w);
    assert!(c.checked);
    assert_eq!(c.label, CheckmarkLabel::Glyph(Glyph::Check));
    assert!(c.stroked_label);
}

/// Numerical: checked when completed today, labelled with today's amount,
/// and a tap opens the number popup.
#[test]
fn checkmark_widget_numerical() {
    let mut fixtures = HabitFixtures::default();
    let run = fixtures.create_numerical_habit(); // today: 0.1 of 2 miles
    let w = checkmark_widget(&run, &ViewPrefs::default(), &fixtures);
    let c = checkmark(&w);
    assert!(!c.checked);
    assert_eq!(c.label, CheckmarkLabel::Text("0.1".to_owned()));
    assert!(!c.stroked_label);
    assert_eq!(w.tap, WidgetTap::EditToday);

    let mut coffee = fixtures.create_empty_numerical_habit(TargetType::AtMost);
    coffee.recompute();
    let w = checkmark_widget(&coffee, &ViewPrefs::default(), &fixtures);
    // An empty AT_MOST day is completed; UNKNOWN shows as 0.
    assert!(checkmark(&w).checked);
    assert_eq!(checkmark(&w).label, CheckmarkLabel::Text("0".to_owned()));
}

/// The ring shows today's score, rounded like `RingView`.
#[test]
fn checkmark_widget_ring_is_todays_score() {
    let mut fixtures = HabitFixtures::default();
    let habit = fixtures.create_long_habit();
    let w = checkmark_widget(&habit, &ViewPrefs::default(), &fixtures);
    let score = habit.computed.score(fixtures.clock.today).value as f32;
    assert_eq!(
        checkmark(&w).ring_fraction,
        crate::views::charts::ring_fraction(score)
    );
}

/// `*WidgetProvider.getWidgetFromId`: one habit is a single widget, any
/// other number a stack. Stacked cards are opaque, and one numerical habit
/// makes every checkmark card open the value popup
/// (`StackWidgetType.getIntentFillIn`).
#[test]
fn stacks() {
    let mut fixtures = HabitFixtures::default();
    let clock = fixtures.clock;
    let prefs = ViewPrefs {
        widget_opacity: 100,
        ..ViewPrefs::default()
    };
    let meditate = yes_no_today(&mut fixtures, Entry::NO);
    let wake = fixtures.create_short_habit();
    let run = fixtures.create_numerical_habit();

    let WidgetViewModel::Stack(stack) = build_widget(
        WidgetKind::Checkmark,
        &[input(&meditate), input(&wake)],
        &prefs,
        clock,
    ) else {
        panic!("expected a stack");
    };
    assert_eq!(stack.kind, WidgetKind::Checkmark);
    assert_eq!(stack.empty_label, "Checkmark Stack Widget");
    assert_eq!(stack.items.len(), 2);
    assert!(stack.items.iter().all(|w| w.tap == WidgetTap::ToggleToday));
    assert!(stack.items.iter().all(|w| w.background_alpha == 255));

    let WidgetViewModel::Stack(mixed) = build_widget(
        WidgetKind::Checkmark,
        &[input(&meditate), input(&run)],
        &prefs,
        clock,
    ) else {
        panic!("expected a stack");
    };
    assert!(mixed.items.iter().all(|w| w.tap == WidgetTap::EditToday));

    let WidgetViewModel::Stack(empty) = build_widget(WidgetKind::Target, &[], &prefs, clock) else {
        panic!("expected a stack");
    };
    assert!(empty.items.is_empty());
    // Upstream's target stack layout reuses the streaks string.
    assert_eq!(empty.empty_label, "Streaks Stack Widget");

    let WidgetViewModel::Stack(history) = build_widget(
        WidgetKind::History,
        &[input(&meditate), input(&wake)],
        &prefs,
        clock,
    ) else {
        panic!("expected a stack");
    };
    assert_eq!(history.empty_label, "History Stack Widget");
    assert!(history.items.iter().all(|w| w.tap == WidgetTap::OpenHabit));
    assert!(history.items.iter().all(|w| w.shadow_alpha == 0x4f));
}

/// Graph widgets: the preferred opacity, a stronger shadow only when
/// opaque, the habit name as title, and a tap opens the habit.
#[test]
fn graph_widgets() {
    let mut fixtures = HabitFixtures::default();
    let clock = fixtures.clock;
    let habit = fixtures.create_long_habit();
    let run = fixtures.create_numerical_habit();
    let translucent = ViewPrefs {
        widget_opacity: 200,
        ..ViewPrefs::default()
    };
    for (kind, h) in [
        (WidgetKind::History, &habit),
        (WidgetKind::Score, &habit),
        (WidgetKind::Streaks, &habit),
        (WidgetKind::Frequency, &habit),
        (WidgetKind::Target, &run),
    ] {
        let w = single(build_widget(kind, &[input(h)], &translucent, clock));
        assert_eq!(w.background_alpha, 200, "{kind:?}");
        assert_eq!(w.shadow_alpha, 63, "{kind:?}");
        assert_eq!(w.tap, WidgetTap::OpenHabit, "{kind:?}");
        assert_eq!(w.title, h.habit.name, "{kind:?}");
        let opaque = single(build_widget(
            kind,
            &[input(h)],
            &ViewPrefs::default(),
            clock,
        ));
        assert_eq!(opaque.shadow_alpha, 0x4f, "{kind:?}");
    }

    let w = single(build_widget(
        WidgetKind::History,
        &[input(&habit)],
        &translucent,
        clock,
    ));
    let WidgetContent::History(chart) = &w.content else {
        panic!("history");
    };
    assert_eq!(chart.columns.len(), MIN_HISTORY_COLUMNS);

    // The score widget uses the score card's bucket preference.
    let monthly = ViewPrefs {
        score_spinner_position: 2,
        ..ViewPrefs::default()
    };
    let w = single(build_widget(
        WidgetKind::Score,
        &[input(&habit)],
        &monthly,
        clock,
    ));
    let WidgetContent::Score(chart) = &w.content else {
        panic!("score");
    };
    assert!(chart.points.iter().all(|p| p.date.ends_with("-01")));
}

#[test]
fn missing_habit_is_an_error_widget() {
    assert_eq!(
        habit_not_found_widget(),
        WidgetViewModel::Error {
            label: "Habit deleted / not found".to_owned()
        }
    );
}

// ── HabitPickerDialog ──

#[test]
fn picker_filters_by_widget_type() {
    let mut fixtures = HabitFixtures::default();
    let today: LocalDate = fixtures.clock.today;
    let mut meditate =
        fixtures.create_empty_habit_with("Meditate", habits_domain::PaletteColor(1), 1, "");
    meditate.recompute();
    let run = fixtures.create_numerical_habit(); // position 0, "Run"
    let mut archived = fixtures.create_short_habit();
    archived.habit.archived = true;
    let all = vec![meditate, run, archived];

    let names = |kind| {
        let picker = build_widget_picker(kind, &all, today);
        (
            picker
                .items
                .iter()
                .map(|i| i.name.clone())
                .collect::<Vec<_>>(),
            picker.empty_message,
        )
    };
    // List order (position), archived habits left out.
    assert_eq!(
        names(WidgetKind::Checkmark),
        (vec!["Run".to_owned(), "Meditate".to_owned()], None)
    );
    assert_eq!(names(WidgetKind::Streaks).0, ["Meditate"]);
    assert_eq!(names(WidgetKind::Target).0, ["Run"]);

    let only_run = vec![all[1].clone()];
    let picker = build_widget_picker(WidgetKind::Streaks, &only_run, today);
    assert!(picker.items.is_empty());
    assert_eq!(
        picker.empty_message.as_deref(),
        Some("No yes-or-no habits found")
    );
    let picker = build_widget_picker(WidgetKind::Target, &all[..1], today);
    assert_eq!(
        picker.empty_message.as_deref(),
        Some("No measurable habits found")
    );
    let none: Vec<FixtureHabit> = Vec::new();
    let picker = build_widget_picker(WidgetKind::History, &none, today);
    assert_eq!(picker.empty_message.as_deref(), Some("No habits found"));
}
