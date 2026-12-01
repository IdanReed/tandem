//! Reminders through the app: the schedule sent with `Notify::Schedule`
//! (B4's `next_fire_times`), `NotificationTray`'s checks when an alarm
//! fires, and `ReminderController`'s actions. The builders themselves are
//! tested in `views/tests/reminders_test.rs`.

use habits_domain::testing::{FixtureHabit, HabitFixtures};
use habits_domain::{Entry, Reminder, WeekdayList};

use super::harness::Shell;
use crate::effects::NotifyOperation;
use crate::event::{
    AppEvent, DialogEvent, EditEvent, Event, ListEvent, NotificationEvent, SettingKey,
    SettingsEvent,
};
use crate::view_model::{DialogVm, RouteVm};
use crate::views::reminders::{LocalDateTime, NotificationActionKind, ReminderSchedule};

/// "Meditate", no entries, reminder at 18:00 every day (today is
/// 2015-01-25, noon).
fn reminder_habit() -> FixtureHabit {
    let mut fixtures = HabitFixtures::default();
    let mut habit = fixtures.create_empty_habit();
    habit.habit.reminder = Some(Reminder {
        hour: 18,
        minute: 0,
        days: WeekdayList::EVERY_DAY,
    });
    habit
}

fn shell(habit: &FixtureHabit) -> Shell {
    Shell::new().with_fixtures(&[habit]).not_first_run().start()
}

fn last_schedule(shell: &Shell) -> ReminderSchedule {
    shell
        .notify_log
        .iter()
        .rev()
        .find_map(|n| match n {
            NotifyOperation::Schedule { schedule } => Some(schedule.clone()),
            _ => None,
        })
        .expect("a schedule")
}

fn shown(shell: &Shell) -> Vec<String> {
    shell
        .notify_log
        .iter()
        .filter_map(|n| match n {
            NotifyOperation::Show { notification } => Some(notification.uuid.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn reminders_are_scheduled_on_start() {
    let habit = reminder_habit();
    let shell = shell(&habit);
    let schedule = last_schedule(&shell);
    // 18:00 today and on each of the next six days.
    assert_eq!(schedule.fires.len(), 7);
    let first = &schedule.fires[0];
    assert_eq!(first.uuid, habit.habit.uuid);
    assert_eq!((first.at.date.as_str(), first.at.hour), ("2015-01-25", 18));
    assert_eq!(first.notification.title, "Meditate");
    assert_eq!(schedule.ios.requests.len(), 1, "one daily trigger");
}

#[test]
fn checking_today_skips_todays_reminder() {
    let habit = reminder_habit();
    let mut shell = shell(&habit);
    shell.send(Event::List(ListEvent::CellLongPressed {
        uuid: habit.habit.uuid.clone(),
        date: shell.today().0,
        x: 0.0,
        y: 0.0,
    }));
    // NotificationTray.onCommandFinished cancels the notification, and the
    // replanned schedule starts tomorrow.
    assert!(shell.notify_log.contains(&NotifyOperation::Cancel {
        habit: habit.habit.uuid.clone()
    }));
    let schedule = last_schedule(&shell);
    assert_eq!(schedule.fires[0].at.date, "2015-01-26");
}

#[test]
fn editing_the_reminder_reschedules() {
    let habit = reminder_habit();
    let mut shell = shell(&habit);
    shell.send(Event::List(ListEvent::HabitLongPressed {
        uuid: habit.habit.uuid.clone(),
    }));
    shell.send(Event::List(ListEvent::EditSelected));
    shell.send(Event::Edit(EditEvent::PickReminderTime));
    shell.send(Event::Dialog(DialogEvent::TimeCleared));
    shell.send(Event::Edit(EditEvent::Save {
        name: "Meditate".to_owned(),
        question: habit.habit.question.clone(),
        notes: String::new(),
        category: String::new(),
        unit: String::new(),
        target: String::new(),
    }));
    assert!(last_schedule(&shell).fires.is_empty());
}

#[test]
fn a_due_reminder_shows_unless_the_tray_skips_it() {
    let habit = reminder_habit();
    let uuid = habit.habit.uuid.clone();
    let mut shell = shell(&habit);
    let today = shell.today().0;
    shell.send(Event::Notification(NotificationEvent::ReminderDue {
        habit: uuid.clone(),
        date: today,
    }));
    assert_eq!(shown(&shell), std::slice::from_ref(&uuid));
    let Some(NotifyOperation::Show { notification }) = shell
        .notify_log
        .iter()
        .find(|n| matches!(n, NotifyOperation::Show { .. }))
        .cloned()
    else {
        unreachable!()
    };
    assert_eq!(notification.text, "Did you meditate this morning?");
    let kinds: Vec<_> = notification.actions.iter().map(|a| a.kind).collect();
    assert_eq!(
        kinds,
        [
            NotificationActionKind::Yes,
            NotificationActionKind::No,
            NotificationActionKind::Snooze
        ]
    );
    // Completed today: skipped.
    shell.send(Event::Notification(NotificationEvent::Yes {
        habit: uuid.clone(),
        date: today,
    }));
    assert_eq!(
        shell.original(&uuid, shell.today()).value,
        Entry::YES_MANUAL
    );
    shell.notify_log.clear();
    shell.send(Event::Notification(NotificationEvent::ReminderDue {
        habit: uuid.clone(),
        date: today,
    }));
    assert!(shown(&shell).is_empty());
    // "No" from the notification.
    shell.send(Event::Notification(NotificationEvent::No {
        habit: uuid.clone(),
        date: today,
    }));
    assert_eq!(shell.original(&uuid, shell.today()).value, Entry::NO);
}

#[test]
fn snooze_picks_a_delay_or_a_time() {
    let habit = reminder_habit();
    let uuid = habit.habit.uuid.clone();
    let mut shell = shell(&habit);
    shell.send(Event::Notification(NotificationEvent::Snooze {
        habit: uuid.clone(),
    }));
    match shell.view().dialog {
        Some(DialogVm::SnoozePicker(picker)) => {
            assert_eq!(picker.options[0].label, "15 minutes");
            assert_eq!(picker.options.last().unwrap().minutes, -1);
        }
        other => panic!("expected the snooze picker, got {other:?}"),
    }
    shell.send(Event::Dialog(DialogEvent::SnoozePicked { minutes: 30 }));
    let now = shell.model.now_local().unwrap();
    assert_eq!(
        shell.model.prefs.snoozes().get(&uuid),
        Some(&now.plus_minutes(30))
    );
    let schedule = last_schedule(&shell);
    assert!(schedule.fires[0].snoozed);
    assert_eq!(
        (schedule.fires[0].at.hour, schedule.fires[0].at.minute),
        (12, 30)
    );
    assert!(shell.notify_log.contains(&NotifyOperation::Cancel {
        habit: uuid.clone()
    }));

    // Custom: a time picker, then the next 9:15 (tomorrow).
    shell.send(Event::Notification(NotificationEvent::Snooze {
        habit: uuid.clone(),
    }));
    shell.send(Event::Dialog(DialogEvent::SnoozePicked { minutes: -1 }));
    assert!(matches!(shell.view().dialog, Some(DialogVm::Time { .. })));
    shell.send(Event::Dialog(DialogEvent::TimeSet {
        hour: 9,
        minute: 15,
    }));
    assert_eq!(
        shell.model.prefs.snoozes().get(&uuid),
        Some(&LocalDateTime::new(shell.today().plus(1), 9, 15))
    );
}

#[test]
fn past_snoozes_are_discarded() {
    let habit = reminder_habit();
    let uuid = habit.habit.uuid.clone();
    let mut shell = shell(&habit);
    shell.send(Event::Notification(NotificationEvent::Snooze {
        habit: uuid.clone(),
    }));
    shell.send(Event::Dialog(DialogEvent::SnoozePicked { minutes: 15 }));
    assert!(!shell.model.prefs.snoozes().is_empty());
    shell.now_ms += 3_600_000;
    shell.send(Event::App(AppEvent::Foreground));
    assert!(shell.model.prefs.snoozes().is_empty());
}

#[test]
fn dismissing_a_sticky_notification_reposts_it() {
    let habit = reminder_habit();
    let uuid = habit.habit.uuid.clone();
    let mut shell = shell(&habit);
    shell.send(Event::Notification(NotificationEvent::Dismissed {
        habit: uuid.clone(),
    }));
    assert!(shown(&shell).is_empty());
    assert!(shell.notify_log.contains(&NotifyOperation::Cancel {
        habit: uuid.clone()
    }));
    shell.send(Event::Settings(SettingsEvent::Tapped {
        key: SettingKey::StickyNotifications,
    }));
    shell.send(Event::Notification(NotificationEvent::Dismissed {
        habit: uuid.clone(),
    }));
    assert_eq!(shown(&shell), [uuid]);
}

#[test]
fn enter_and_open_from_the_notification() {
    let mut fixtures = HabitFixtures::default();
    let habit = fixtures.create_numerical_habit();
    let uuid = habit.habit.uuid.clone();
    let mut shell = Shell::new()
        .with_fixtures(&[&habit])
        .not_first_run()
        .start();
    shell.send(Event::List(ListEvent::OpenSettings));
    shell.send(Event::Notification(NotificationEvent::Enter {
        habit: uuid.clone(),
        date: shell.today().0,
    }));
    assert_eq!(shell.view().stack, vec![RouteVm::List]);
    assert!(matches!(shell.view().dialog, Some(DialogVm::Number { .. })));
    shell.send(Event::App(AppEvent::Back));
    shell.send(Event::Notification(NotificationEvent::Opened {
        habit: uuid,
    }));
    assert_eq!(shell.view().stack, vec![RouteVm::List, RouteVm::Detail]);
}

#[test]
fn a_value_typed_into_the_notification_is_saved_like_the_number_popup() {
    let mut fixtures = HabitFixtures::default();
    let run = fixtures.create_numerical_habit();
    let read = fixtures.create_empty_habit();
    let (uuid, yes_no) = (run.habit.uuid.clone(), read.habit.uuid.clone());
    let mut shell = Shell::new()
        .with_fixtures(&[&run, &read])
        .not_first_run()
        .start();
    let today = shell.today();
    // Notes from the popup earlier today stay with the typed value.
    shell.send(Event::Notification(NotificationEvent::Enter {
        habit: uuid.clone(),
        date: today.0,
    }));
    shell.send(Event::Dialog(DialogEvent::NumberSaved {
        text: "1".to_owned(),
        notes: "felt good".to_owned(),
    }));
    shell.notify_log.clear();

    let enter = |shell: &mut Shell, text: &str| {
        shell.send(Event::Notification(NotificationEvent::EnterValue {
            habit: uuid.clone(),
            date: today.0,
            text: text.to_owned(),
        }));
    };
    enter(&mut shell, " 3.5 ");
    let entry = shell.original(&uuid, today);
    assert_eq!((entry.value, entry.notes.as_str()), (3_500, "felt good"));
    // Answered in the notification: no screen or popup opens, and the
    // notification goes.
    assert_eq!(shell.view().stack, vec![RouteVm::List]);
    assert_eq!(shell.view().dialog, None);
    assert!(
        shell.notify_log.contains(&NotifyOperation::Cancel {
            habit: uuid.clone()
        }),
        "{:?}",
        shell.notify_log
    );
    // NumberDialog.save: unparseable text keeps the value, an empty field
    // is "unknown".
    enter(&mut shell, "lots");
    assert_eq!(shell.original(&uuid, today).value, 3_500);
    enter(&mut shell, "");
    assert_eq!(shell.original(&uuid, today).value, Entry::UNKNOWN);
    // Yes/no habits have no Enter action.
    shell.send(Event::Notification(NotificationEvent::EnterValue {
        habit: yes_no.clone(),
        date: today.0,
        text: "1".to_owned(),
    }));
    assert_eq!(shell.original(&yes_no, today).value, Entry::UNKNOWN);
}
