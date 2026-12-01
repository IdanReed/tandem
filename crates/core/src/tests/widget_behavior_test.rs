//! Port of `WidgetBehaviorTest` at the app level: the `CreateRepetitionCommand`
//! each widget action runs is `widgets::widget_action`'s update (B4's
//! `views::actions`, unit-tested in `views/tests/actions_test.rs`), and
//! `notificationTray.cancel` is a `Notify::Cancel`. Then the widget
//! configuration and updates.

use habits_domain::Entry;
use habits_domain::testing::{FixtureHabit, HabitFixtures};

use super::harness::Shell;
use crate::effects::{NotifyOperation, WidgetsOperation};
use crate::event::{Event, SettingKey, SettingsEvent, WidgetEvent};
use crate::model::Mutation;
use crate::views::actions::EntryUpdate;
use crate::views::widgets::{WidgetKind, WidgetViewModel};
use crate::widgets::widget_action;

fn shell(habit: &FixtureHabit) -> Shell {
    Shell::new().with_fixtures(&[habit]).not_first_run().start()
}

/// `CreateRepetitionCommand(habitList, habit, date, value, notes)`.
fn set_entry(habit: &str, date: i32, value: i32, notes: &str) -> Option<EntryUpdate> {
    Some(EntryUpdate {
        uuid: habit.to_owned(),
        day: date,
        value,
        notes: notes.to_owned(),
    })
}

fn widget_edit(event: &WidgetEvent, model: &crate::model::Model) -> Option<EntryUpdate> {
    let action = widget_action(event, model)?;
    assert!(action.cancel_notification);
    Some(action.update)
}

#[test]
fn test_on_add_repetition() {
    let mut fixtures = HabitFixtures::default();
    let habit = fixtures.create_empty_habit();
    let mut shell = shell(&habit);
    let (uuid, today) = (habit.habit.uuid.clone(), shell.today().0);
    let event = WidgetEvent::AddRepetition {
        habit: uuid.clone(),
        date: today,
    };
    assert_eq!(
        widget_edit(&event, &shell.model),
        set_entry(&uuid, today, Entry::YES_MANUAL, "")
    );
    shell.notify_log.clear();
    shell.send(Event::Widget(event));
    assert!(shell.notify_log.contains(&NotifyOperation::Cancel {
        habit: uuid.clone()
    }));
    assert_eq!(
        shell.original(&uuid, shell.today()).value,
        Entry::YES_MANUAL
    );
}

#[test]
fn test_on_remove_repetition() {
    let mut fixtures = HabitFixtures::default();
    let habit = fixtures.create_empty_habit();
    let mut shell = shell(&habit);
    let (uuid, today) = (habit.habit.uuid.clone(), shell.today().0);
    let event = WidgetEvent::RemoveRepetition {
        habit: uuid.clone(),
        date: today,
    };
    assert_eq!(
        widget_edit(&event, &shell.model),
        set_entry(&uuid, today, Entry::NO, "")
    );
    shell.notify_log.clear();
    shell.send(Event::Widget(event));
    assert!(shell.notify_log.contains(&NotifyOperation::Cancel {
        habit: uuid.clone()
    }));
    assert_eq!(shell.original(&uuid, shell.today()).value, Entry::NO);
}

#[test]
fn test_on_toggle_repetition() {
    let mut fixtures = HabitFixtures::default();
    let habit = fixtures.create_empty_habit();
    let mut shell = shell(&habit);
    let (uuid, today) = (habit.habit.uuid.clone(), shell.today());
    for skip_enabled in [true, false] {
        if shell.model.prefs.is_skip_enabled() != skip_enabled {
            shell.send(Event::Settings(SettingsEvent::Tapped {
                key: SettingKey::SkipEnabled,
            }));
        }
        for current in [Entry::NO, Entry::YES_MANUAL, Entry::YES_AUTO, Entry::SKIP] {
            let next = Entry::next_toggle_value(current, skip_enabled, false);
            // habit.originalEntries.add(Entry(today, currentValue))
            let set = crate::model::LocalEdit::new(Mutation::SetEntry {
                habit: uuid.clone(),
                date: today,
                value: current,
                notes: String::new(),
            });
            shell.send(Event::Internal(Box::new(crate::event::Internal::Now(
                crate::effects::TimeResult::Now {
                    epoch_ms: shell.now_ms,
                    utc_offset_ms: 0,
                },
                crate::model::Pending::Edit(Box::new(set)),
            ))));
            let event = WidgetEvent::ToggleRepetition {
                habit: uuid.clone(),
                date: today.0,
            };
            assert_eq!(
                widget_edit(&event, &shell.model),
                set_entry(&uuid, today.0, next, ""),
                "skip {skip_enabled}, current {current}"
            );
            shell.notify_log.clear();
            shell.send(Event::Widget(event));
            assert!(shell.notify_log.contains(&NotifyOperation::Cancel {
                habit: uuid.clone()
            }));
            assert_eq!(shell.original(&uuid, today).value, next);
        }
    }
}

fn numerical_with_500_today() -> (Shell, String) {
    let mut fixtures = HabitFixtures::default();
    let mut habit = fixtures.create_numerical_habit();
    habit
        .original_entries
        .add(Entry::new(fixtures.clock.today, 500));
    habit.recompute();
    let shell = shell(&habit);
    (shell, habit.habit.uuid)
}

#[test]
fn test_on_increment() {
    let (mut shell, uuid) = numerical_with_500_today();
    let today = shell.today().0;
    let event = WidgetEvent::Increment {
        habit: uuid.clone(),
        date: today,
        amount: 100,
    };
    assert_eq!(
        widget_edit(&event, &shell.model),
        set_entry(&uuid, today, 600, "")
    );
    shell.send(Event::Widget(event));
    assert_eq!(shell.original(&uuid, shell.today()).value, 600);
}

#[test]
fn test_on_decrement() {
    let (mut shell, uuid) = numerical_with_500_today();
    let today = shell.today().0;
    let event = WidgetEvent::Decrement {
        habit: uuid.clone(),
        date: today,
        amount: 100,
    };
    assert_eq!(
        widget_edit(&event, &shell.model),
        set_entry(&uuid, today, 400, "")
    );
    shell.send(Event::Widget(event));
    assert_eq!(shell.original(&uuid, shell.today()).value, 400);
}

#[test]
fn widgets_are_configured_and_pushed_after_edits() {
    let mut fixtures = HabitFixtures::default();
    let habit = fixtures.create_empty_habit();
    let mut shell = shell(&habit);
    let uuid = habit.habit.uuid.clone();
    // No widgets placed yet: an empty update.
    assert_eq!(
        shell.widgets_log,
        vec![WidgetsOperation::Update {
            widgets: Vec::new()
        }]
    );
    // A checkmark widget is placed: the picker offers the habit.
    shell.send(Event::Widget(WidgetEvent::Configure {
        widget_id: 7,
        kind: WidgetKind::Checkmark,
    }));
    let config = shell.view().widget_config.expect("the habit picker");
    assert_eq!(config.widget_id, 7);
    assert_eq!(config.picker.items[0].uuid, uuid);
    // Not a screen of the app: the navigation stays as it was.
    assert_eq!(shell.view().stack, vec![crate::view_model::RouteVm::List]);
    assert!(shell.view().back_exits_app);
    shell.send(Event::Widget(WidgetEvent::Picked {
        widget_id: 7,
        habits: vec![uuid.clone()],
    }));
    assert!(shell.view().widget_config.is_none());
    let WidgetsOperation::Update { widgets } = shell.widgets_log.last().unwrap();
    assert_eq!(widgets.len(), 1);
    assert_eq!(widgets[0].widget_id, 7);
    let WidgetViewModel::Single(single) = &widgets[0].view else {
        panic!("a single-habit widget");
    };
    assert_eq!(single.uuid, uuid);
    assert_eq!(single.day, shell.today().0);
    // A tap toggles; the widget is redrawn.
    let pushed = shell.widgets_log.len();
    shell.send(Event::Widget(WidgetEvent::ToggleRepetition {
        habit: uuid.clone(),
        date: shell.today().0,
    }));
    assert_eq!(
        shell.original(&uuid, shell.today()).value,
        Entry::YES_MANUAL
    );
    assert!(shell.widgets_log.len() > pushed);
    // The configuration survives a restart (WidgetPreferences).
    let store = shell.store.clone();
    let mut restarted = Shell::new();
    restarted.store = store;
    let restarted = restarted.start();
    let WidgetsOperation::Update { widgets } = restarted.widgets_log.last().unwrap();
    assert_eq!(widgets.len(), 1);
    // Deleting the habit turns the widget into the error widget.
    let mut shell = restarted;
    shell.send(Event::List(crate::event::ListEvent::HabitLongPressed {
        uuid,
    }));
    shell.send(Event::List(crate::event::ListEvent::DeleteSelected));
    shell.send(Event::Dialog(crate::event::DialogEvent::Confirmed));
    let WidgetsOperation::Update { widgets } = shell.widgets_log.last().unwrap();
    assert!(matches!(widgets[0].view, WidgetViewModel::Error { .. }));
    // Removing the widget forgets it.
    shell.send(Event::Widget(WidgetEvent::Removed { widget_id: 7 }));
    assert!(shell.model.prefs.widgets().is_empty());
}

#[test]
fn the_widget_picker_is_beside_the_app_screens() {
    let mut fixtures = HabitFixtures::default();
    let habit = fixtures.create_empty_habit();
    let mut shell = shell(&habit);
    let uuid = habit.habit.uuid.clone();
    // The app is on the habit screen when a widget is placed.
    shell.send(Event::List(crate::event::ListEvent::HabitClicked {
        uuid: uuid.clone(),
    }));
    shell.send(Event::Widget(WidgetEvent::Configure {
        widget_id: 3,
        kind: WidgetKind::History,
    }));
    let detail = vec![
        crate::view_model::RouteVm::List,
        crate::view_model::RouteVm::Detail,
    ];
    assert_eq!(shell.view().stack, detail);
    // The app's back acts on the app, not on the picker.
    shell.send(Event::App(crate::event::AppEvent::Back));
    assert_eq!(shell.view().stack, vec![crate::view_model::RouteVm::List]);
    assert_eq!(shell.view().widget_config.map(|c| c.widget_id), Some(3));
    // A pick or a cancel for another widget changes nothing.
    shell.send(Event::Widget(WidgetEvent::Picked {
        widget_id: 4,
        habits: vec![uuid.clone()],
    }));
    shell.send(Event::Widget(WidgetEvent::ConfigureCancelled {
        widget_id: 4,
    }));
    assert!(shell.model.prefs.widgets().is_empty());
    assert!(shell.view().widget_config.is_some());
    // Cancelling closes it without configuring anything.
    shell.send(Event::Widget(WidgetEvent::ConfigureCancelled {
        widget_id: 3,
    }));
    assert!(shell.view().widget_config.is_none());
    assert!(shell.model.prefs.widgets().is_empty());
}

#[test]
fn widget_taps_open_the_popup_or_the_habit() {
    let mut fixtures = HabitFixtures::default();
    let habit = fixtures.create_numerical_habit();
    let mut shell = shell(&habit);
    let uuid = habit.habit.uuid.clone();
    shell.send(Event::Widget(WidgetEvent::EditToday {
        habit: uuid.clone(),
        date: shell.today().0,
    }));
    assert!(matches!(
        shell.view().dialog,
        Some(crate::view_model::DialogVm::Number { .. })
    ));
    shell.send(Event::App(crate::event::AppEvent::Back));
    shell.send(Event::Widget(WidgetEvent::OpenHabit { habit: uuid }));
    assert_eq!(
        shell.view().stack,
        vec![
            crate::view_model::RouteVm::List,
            crate::view_model::RouteVm::Detail
        ]
    );
}

#[test]
fn widget_actions_on_a_cold_start_wait_for_the_load() {
    // The widget tap arrives before the store has answered.
    let mut fixtures = HabitFixtures::default();
    let habit = fixtures.create_empty_habit();
    let mut shell = Shell::new().with_fixtures(&[&habit]).not_first_run();
    let today = shell.now_ms;
    let date = habits_domain::LocalDate::from_unix_time_ms(today).0;
    shell.send(Event::Widget(WidgetEvent::AddRepetition {
        habit: habit.habit.uuid.clone(),
        date,
    }));
    assert!(shell.model.queued.len() == 1);
    let mut shell = shell.start();
    assert!(shell.model.queued.is_empty());
    shell.settle();
    assert_eq!(
        shell.original(&habit.habit.uuid, shell.today()).value,
        Entry::YES_MANUAL
    );
}
