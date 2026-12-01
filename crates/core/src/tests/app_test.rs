//! Lifecycle: loading, the clock (midnight, time zones, the midnight
//! delay), back navigation, an unusable database.

use habits_domain::testing::HabitFixtures;
use habits_domain::{Entry, LocalDate};

use super::harness::{DAY_MS, Shell, noon};
use crate::effects::PlatformOperation;
use crate::event::{AppEvent, Event, ListEvent, NotificationEvent};
use crate::prefs::keys;
use crate::view_model::RouteVm;

#[test]
fn loading_until_the_store_and_clock_answer() {
    let mut shell = Shell::new();
    assert!(shell.view().loading);
    // UI events before the load are ignored.
    shell.send(Event::List(ListEvent::CreateHabit));
    assert!(shell.view().dialog.is_none());
    let shell = shell.start();
    let view = shell.view();
    assert!(!view.loading);
    assert_eq!(view.list.days.len(), 60);
    assert_eq!(view.list.days[0].date, LocalDate::from_ymd(2015, 1, 25).0);
    assert_eq!(view.list.days[0].weekday, "SUN");
    assert_eq!(view.list.days[0].day, "25");
}

#[test]
fn preferences_survive_a_restart() {
    let mut shell = Shell::new().start();
    shell.send(Event::List(ListEvent::ToggleShowArchived));
    let store = shell.store.clone();
    let mut restarted = Shell::new();
    restarted.store = store;
    let restarted = restarted.start();
    assert!(restarted.model.prefs.show_archived());
    assert_eq!(restarted.model.prefs.launch_count(), 2);
    let keys: std::collections::BTreeSet<_> = keys::ALL.iter().collect();
    assert_eq!(keys.len(), keys::ALL.len(), "pref keys are unique");
}

#[test]
fn midnight_moves_today() {
    let mut fixtures = HabitFixtures::default();
    let habit = fixtures.create_short_habit();
    let mut shell = Shell::new()
        .with_fixtures(&[&habit])
        .not_first_run()
        .start();
    // The midnight timer is armed for 12 h (+1 s margin) from noon.
    assert!(
        shell
            .timers
            .iter()
            .any(|(m, _)| *m == 12 * 3_600_000 + 1_000)
    );
    shell.now_ms += DAY_MS / 2 + 1_000;
    shell.fire_timers();
    assert_eq!(shell.today(), LocalDate::from_ymd(2015, 1, 26));
    assert_eq!(shell.view().list.days[0].day, "26");
    // Yesterday's check is now in the second column.
    let row = match &shell.view().list.rows[0] {
        crate::view_model::ListRowVm::Habit(h) => h.clone(),
        other => panic!("{other:?}"),
    };
    assert_eq!(row.cells[1].date, LocalDate::from_ymd(2015, 1, 25).0);
}

#[test]
fn time_zone_and_midnight_delay_decide_today() {
    // 01:30 local (UTC+2) on the 26th is the 25th with the 3-hour delay.
    let mut shell = Shell::new()
        .not_first_run()
        .with_pref(keys::MIDNIGHT_DELAY, "true");
    shell.now_ms = noon(LocalDate::from_ymd(2015, 1, 25)) + 11 * 3_600_000 + 30 * 60_000;
    shell.utc_offset_ms = 2 * 3_600_000;
    let shell = shell.start();
    assert_eq!(shell.today(), LocalDate::from_ymd(2015, 1, 25));
    let mut shell = Shell::new().not_first_run();
    shell.now_ms = noon(LocalDate::from_ymd(2015, 1, 25)) + 11 * 3_600_000 + 30 * 60_000;
    shell.utc_offset_ms = 2 * 3_600_000;
    let shell = shell.start();
    assert_eq!(shell.today(), LocalDate::from_ymd(2015, 1, 26));
}

#[test]
fn foreground_on_a_new_day_recomputes() {
    let mut fixtures = HabitFixtures::default();
    let habit = fixtures.create_short_habit();
    let uuid = habit.habit.uuid.clone();
    let mut shell = Shell::new()
        .with_fixtures(&[&habit])
        .not_first_run()
        .start();
    assert!(shell.computed(&uuid, shell.today()).completed);
    shell.now_ms += DAY_MS;
    shell.send(Event::App(AppEvent::Foreground));
    assert_eq!(shell.today(), LocalDate::from_ymd(2015, 1, 26));
    assert_eq!(shell.computed(&uuid, shell.today()).value, Entry::UNKNOWN);
}

#[test]
fn back_navigation() {
    let mut fixtures = HabitFixtures::default();
    let habit = fixtures.create_short_habit();
    let uuid = habit.habit.uuid.clone();
    let mut shell = Shell::new()
        .with_fixtures(&[&habit])
        .not_first_run()
        .start();
    assert!(shell.view().back_exits_app);
    shell.send(Event::List(ListEvent::HabitClicked { uuid: uuid.clone() }));
    shell.send(Event::Detail(crate::event::DetailEvent::OpenHistoryEditor));
    assert!(shell.view().history_editor.is_some());
    shell.send(Event::Detail(crate::event::DetailEvent::HistoryTapped {
        date: shell.today().0,
    }));
    assert!(shell.view().dialog.is_some());
    // Back closes the popup, then the editor, then the screen.
    shell.send(Event::App(AppEvent::Back));
    assert!(shell.view().dialog.is_none());
    assert!(shell.view().history_editor.is_some());
    shell.send(Event::App(AppEvent::Back));
    assert!(shell.view().history_editor.is_none());
    assert_eq!(shell.view().stack, vec![RouteVm::List, RouteVm::Detail]);
    shell.send(Event::App(AppEvent::Back));
    assert_eq!(shell.view().stack, vec![RouteVm::List]);
    // On the list: search, then selection, then the app exits.
    shell.send(Event::List(ListEvent::HabitLongPressed { uuid }));
    shell.send(Event::List(ListEvent::OpenSearch));
    assert!(!shell.view().back_exits_app);
    shell.send(Event::App(AppEvent::Back));
    assert!(shell.view().list.search.is_none());
    assert!(shell.view().list.selection.is_some());
    shell.send(Event::App(AppEvent::Back));
    assert!(shell.view().list.selection.is_none());
    assert!(shell.view().back_exits_app);
}

#[test]
fn an_unusable_database_still_runs() {
    let mut shell = Shell::new();
    shell.store.broken = true;
    let mut shell = shell.start();
    assert!(!shell.view().loading);
    assert!(
        shell
            .messages()
            .contains(&"Failed to save changes.".to_owned())
    );
    // Edits still work in memory.
    shell.send(Event::List(ListEvent::CreateHabit));
    shell.send(Event::Dialog(crate::event::DialogEvent::HabitTypePicked {
        numerical: false,
    }));
    shell.send(Event::Edit(crate::event::EditEvent::Save {
        name: "Read".to_owned(),
        question: String::new(),
        notes: String::new(),
        category: String::new(),
        unit: String::new(),
        target: String::new(),
    }));
    assert_eq!(shell.names_by_position(), ["Read"]);
}

#[test]
fn notification_actions_on_a_cold_start_wait_for_the_load() {
    let mut fixtures = HabitFixtures::default();
    let habit = fixtures.create_empty_habit();
    let uuid = habit.habit.uuid.clone();
    let mut shell = Shell::new().with_fixtures(&[&habit]).not_first_run();
    let today = LocalDate::from_unix_time_ms(shell.now_ms).0;
    shell.send(Event::Notification(NotificationEvent::Yes {
        habit: uuid.clone(),
        date: today,
    }));
    let shell = shell.start();
    assert_eq!(
        shell.original(&uuid, shell.today()).value,
        Entry::YES_MANUAL
    );
}

#[test]
fn help_and_confetti_are_platform_effects() {
    let mut shell = Shell::new().not_first_run().start();
    shell.take_platform();
    shell.send(Event::List(ListEvent::OpenHelp));
    assert!(matches!(
        shell.take_platform().as_slice(),
        [PlatformOperation::OpenUrl { .. }]
    ));
}
