//! insta JSON snapshots of representative ViewModels, and their export to
//! `fixtures/viewmodels/`, which the shells' screenshot tests render.
//!
//! After an intended ViewModel change:
//!
//! ```sh
//! cargo insta review -p habits-core                                   # snapshots
//! UPDATE_VIEWMODEL_FIXTURES=1 cargo nextest run -p habits-core exported  # fixtures
//! ```

use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;

use serde::Serialize;

use habits_domain::testing::FixtureHabit;

use super::fixtures::{self, clock};
use crate::views::ViewPrefs;
use crate::views::reminders::{
    LocalDateTime, ReminderHabit, build_reminder_notification, build_snooze_picker, next_fire_times,
};
use crate::views::show::{build_history_editor, build_show_habit};
use crate::views::widgets::{
    WidgetHabit, WidgetKind, build_widget, build_widget_picker, habit_not_found_widget,
};

/// File-name prefixes this module owns in `fixtures/viewmodels/`.
const PREFIXES: [&str; 3] = ["show__", "widget__", "notification__"];

struct Cases(Vec<(String, String)>);

impl Cases {
    fn add(&mut self, name: &str, vm: &impl Serialize) {
        let json = serde_json::to_string_pretty(vm).expect("ViewModels serialize to JSON");
        self.0.push((name.to_owned(), json));
    }
}

fn widget(h: &FixtureHabit) -> WidgetHabit<'_> {
    WidgetHabit {
        habit: &h.habit,
        original_entries: &h.original_entries,
        computed: &h.computed,
    }
}

fn reminder(h: &FixtureHabit) -> ReminderHabit<'_> {
    ReminderHabit {
        habit: &h.habit,
        original_entries: &h.original_entries,
        computed: &h.computed,
        snoozed_until: None,
    }
}

/// Every snapshot, by fixture name.
fn cases() -> Vec<(String, String)> {
    let clock = clock();
    let prefs = ViewPrefs::default();
    let mut f = fixtures::fixtures();
    let yes_no = fixtures::yes_no_daily(&mut f);
    let three = fixtures::three_per_week(&mut f);
    let pushups = fixtures::numerical_at_least_weekly(&mut f);
    let coffee = fixtures::at_most(&mut f);
    let archived = fixtures::archived(&mut f);
    let notes = fixtures::with_notes(&mut f);
    let empty = fixtures::empty(&mut f);
    let long = fixtures::long_history(&mut f);

    let mut c = Cases(Vec::new());
    let show = |h: &FixtureHabit, prefs: &ViewPrefs| {
        build_show_habit(&h.habit, &h.computed, &h.original_entries, prefs, clock)
    };

    // ── Detail screen ──
    c.add("show__yes_no_daily", &show(&yes_no, &prefs));
    c.add("show__three_per_week", &show(&three, &prefs));
    c.add("show__numerical_at_least_weekly", &show(&pushups, &prefs));
    let daily_bars = ViewPrefs {
        bar_numerical_spinner_position: 0,
        use_24_hour_time: true,
        ..prefs.clone()
    };
    c.add("show__at_most", &show(&coffee, &daily_bars));
    c.add("show__archived", &show(&archived, &prefs));
    c.add("show__with_notes", &show(&notes, &prefs));
    c.add("show__empty", &show(&empty, &prefs));
    let monthly = ViewPrefs {
        score_spinner_position: 2,
        bar_bool_spinner_position: 1,
        ..prefs.clone()
    };
    c.add("show__long_history", &show(&long, &monthly));
    c.add(
        "show__history_editor_yes_no",
        &build_history_editor(&yes_no.habit, &yes_no.computed, &prefs, clock),
    );
    let short_toggle = ViewPrefs {
        short_toggle_enabled: true,
        skip_enabled: true,
        ..prefs.clone()
    };
    c.add(
        "show__history_editor_numerical",
        &build_history_editor(&pushups.habit, &pushups.computed, &short_toggle, clock),
    );

    // ── Widgets ──
    let one =
        |kind, h: &FixtureHabit, prefs: &ViewPrefs| build_widget(kind, &[widget(h)], prefs, clock);
    let translucent = ViewPrefs {
        widget_opacity: 160,
        ..prefs.clone()
    };
    c.add(
        "widget__checkmark__yes_no_checked",
        &one(WidgetKind::Checkmark, &yes_no, &translucent),
    );
    c.add(
        "widget__checkmark__yes_no_unchecked",
        &one(WidgetKind::Checkmark, &empty, &translucent),
    );
    c.add(
        "widget__checkmark__numerical",
        &one(WidgetKind::Checkmark, &pushups, &prefs),
    );
    c.add(
        "widget__checkmark__at_most",
        &one(WidgetKind::Checkmark, &coffee, &prefs),
    );
    c.add(
        "widget__history__yes_no_daily",
        &one(WidgetKind::History, &yes_no, &translucent),
    );
    c.add(
        "widget__score__three_per_week",
        &one(WidgetKind::Score, &three, &prefs),
    );
    c.add(
        "widget__streaks__yes_no_daily",
        &one(WidgetKind::Streaks, &yes_no, &prefs),
    );
    c.add(
        "widget__frequency__three_per_week",
        &one(WidgetKind::Frequency, &three, &prefs),
    );
    c.add(
        "widget__target__numerical_at_least_weekly",
        &one(WidgetKind::Target, &pushups, &prefs),
    );
    c.add(
        "widget__checkmark_stack__mixed",
        &build_widget(
            WidgetKind::Checkmark,
            &[widget(&yes_no), widget(&pushups), widget(&notes)],
            &translucent,
            clock,
        ),
    );
    c.add(
        "widget__history_stack__two",
        &build_widget(
            WidgetKind::History,
            &[widget(&yes_no), widget(&notes)],
            &prefs,
            clock,
        ),
    );
    c.add(
        "widget__target_stack__empty",
        &build_widget(WidgetKind::Target, &[], &prefs, clock),
    );
    c.add("widget__error__not_found", &habit_not_found_widget());
    let all = [
        yes_no.clone(),
        three.clone(),
        pushups.clone(),
        coffee.clone(),
        archived.clone(),
        notes.clone(),
        long.clone(),
    ];
    c.add(
        "widget__picker__streaks",
        &build_widget_picker(WidgetKind::Streaks, &all, clock.today),
    );
    c.add(
        "widget__picker__target",
        &build_widget_picker(WidgetKind::Target, &all, clock.today),
    );

    // ── Notifications ──
    c.add(
        "notification__yes_no",
        &build_reminder_notification(&yes_no.habit, clock.today, &prefs),
    );
    let sticky = ViewPrefs {
        sticky_notifications: true,
        ..prefs.clone()
    };
    c.add(
        "notification__numerical",
        &build_reminder_notification(&pushups.habit, clock.today.plus(1), &sticky),
    );
    c.add(
        "notification__snooze_picker",
        &build_snooze_picker(&yes_no.habit),
    );
    let now = LocalDateTime::new(clock.today, 7, 0);
    let snoozed = ReminderHabit {
        snoozed_until: Some(LocalDateTime::new(clock.today.plus(1), 7, 15)),
        ..reminder(&pushups)
    };
    let habits = [
        reminder(&yes_no),
        reminder(&three),
        snoozed,
        reminder(&coffee),
        reminder(&archived),
        reminder(&long),
    ];
    c.add(
        "notification__schedule",
        &next_fire_times(&habits, now, 7, clock, &prefs),
    );
    c.0
}

#[test]
fn viewmodel_snapshots() {
    for (name, json) in cases() {
        insta::assert_snapshot!(name.as_str(), json);
    }
}

#[test]
fn case_names_are_unique_and_prefixed() {
    let cases = cases();
    let names: BTreeSet<&str> = cases.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(names.len(), cases.len());
    assert!(
        names
            .iter()
            .all(|n| PREFIXES.iter().any(|p| n.starts_with(p)))
    );
}

/// `fixtures/viewmodels/{show,widget,notification}__*.json` must equal the
/// current ViewModels. `UPDATE_VIEWMODEL_FIXTURES=1` rewrites them.
#[test]
fn exported_fixtures_are_current() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/viewmodels");
    let update = std::env::var_os("UPDATE_VIEWMODEL_FIXTURES").is_some();
    if update {
        fs::create_dir_all(&dir).unwrap();
    }
    let cases = cases();
    let mut stale = Vec::new();
    for (name, json) in &cases {
        let path = dir.join(format!("{name}.json"));
        let expected = format!("{json}\n");
        if fs::read_to_string(&path).ok().as_deref() == Some(expected.as_str()) {
            continue;
        }
        if update {
            fs::write(&path, expected).unwrap();
        } else {
            stale.push(format!("{name}.json"));
        }
    }
    let names: BTreeSet<String> = cases.iter().map(|(n, _)| format!("{n}.json")).collect();
    for entry in fs::read_dir(&dir).into_iter().flatten().flatten() {
        let file = entry.file_name().to_string_lossy().into_owned();
        let ours = PREFIXES.iter().any(|p| file.starts_with(p)) && file.ends_with(".json");
        if ours && !names.contains(&file) {
            if update {
                fs::remove_file(entry.path()).unwrap();
            } else {
                stale.push(format!("{file} (no longer produced)"));
            }
        }
    }
    assert!(
        stale.is_empty(),
        "stale ViewModel fixtures in fixtures/viewmodels/: {stale:?}\n\
         regenerate with: UPDATE_VIEWMODEL_FIXTURES=1 cargo nextest run -p habits-core exported"
    );
}
