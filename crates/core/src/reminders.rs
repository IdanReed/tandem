//! Reminders: upstream `ReminderScheduler.scheduleAll`, `NotificationTray`
//! and `ReminderController` (the notification actions), on B4's builders
//! (`views::reminders`): the schedule goes to the shell with
//! `Notify::Schedule`, fired alarms come back as `ReminderDue`.

use std::collections::BTreeMap;

use crux_core::Command;
use habits_domain::LocalDate;

use crate::cmd::{self, Cmd};
use crate::effects::NotifyOperation;
use crate::event::NotificationEvent;
use crate::model::{Dialog, Model, Pending, Route};
use crate::screens::list;
use crate::views::reminders::{
    ReminderDecision, ReminderHabit, build_reminder_notification, next_fire_times,
    reminder_decision, snooze_until, upcoming_time,
};
use crate::widgets;

/// Days of reminders planned ahead. Replanned on every start, at each new
/// day and after every change, so a week is plenty.
pub const HORIZON_DAYS: i32 = 7;

/// `ReminderScheduler.scheduleAll`: every upcoming reminder, replacing the
/// shell's pending ones.
pub fn schedule_all(model: &Model) -> Cmd {
    let (Some(now), Some(clock)) = (model.now_local(), model.cache.clock) else {
        return Command::done();
    };
    let snoozes = model.prefs.snoozes();
    let habits: Vec<ReminderHabit<'_>> = model
        .cache
        .habits
        .iter()
        .filter_map(|h| {
            let data = model.cache.data(&h.uuid)?;
            Some(ReminderHabit {
                habit: h,
                original_entries: &data.entries,
                computed: &data.computed,
                snoozed_until: snoozes.get(&h.uuid).copied(),
            })
        })
        .collect();
    let schedule = next_fire_times(&habits, now, HORIZON_DAYS, clock, &model.view_prefs());
    cmd::notify(NotifyOperation::Schedule { schedule })
}

pub fn update(event: NotificationEvent, model: &mut Model) -> Cmd {
    match event {
        NotificationEvent::ReminderDue { habit, date } => {
            // ReminderController.onShowReminder: show, then reschedule.
            let show = show(&habit, LocalDate(date), model);
            Command::all([show, cmd::now(Pending::Reschedule)])
        }
        // The notification's Yes / No buttons go through WidgetBehavior.
        NotificationEvent::Yes { habit, date } => widgets::add_repetition(&habit, date, model),
        NotificationEvent::No { habit, date } => widgets::remove_repetition(&habit, date, model),
        NotificationEvent::Enter { habit, date } => {
            // ListHabitsActivity ACTION_EDIT → behavior.onEdit(id, date, 0, 0).
            model.nav.truncate(1);
            list::on_edit(&habit, LocalDate(date), 0.0, 0.0, model);
            Command::done()
        }
        NotificationEvent::EnterValue { habit, date, text } => {
            enter_value(&habit, LocalDate(date), &text, model)
        }
        NotificationEvent::Snooze { habit } => {
            if model.cache.habit(&habit).is_some() {
                model.dialog = Some(Dialog::SnoozePicker { habit });
            }
            Command::done()
        }
        NotificationEvent::Opened { habit } => {
            if model.cache.habit(&habit).is_some() {
                model.nav.truncate(1);
                model.nav.push(Route::Detail { uuid: habit });
            }
            Command::done()
        }
        NotificationEvent::Dismissed { habit } => {
            // ReminderController.onDismiss: sticky notifications come back.
            if model.prefs.should_make_notifications_sticky() {
                let today = model.today;
                show(&habit, today, model)
            } else {
                cmd::notify(NotifyOperation::Cancel { habit })
            }
        }
    }
}

/// A value typed into a numerical reminder: what Enter's number popup would
/// save with that text (trimmed: a notification's field has a full
/// keyboard) and the day's notes, then the notification goes.
fn enter_value(uuid: &str, date: LocalDate, text: &str, model: &Model) -> Cmd {
    let (Some(habit), Some(data)) = (model.cache.habit(uuid), model.cache.data(uuid)) else {
        return Command::done();
    };
    if !habit.is_numerical() {
        return Command::done();
    }
    let entry = data.computed.computed_entries.get(date);
    let original = f64::from(entry.value) / 1000.0;
    let value = crate::dialogs::parse_number(habits_domain::jvm::trim(text), original);
    Command::all([
        cmd::notify(NotifyOperation::Cancel {
            habit: uuid.to_owned(),
        }),
        list::on_number_picked(uuid, date, original, value, entry.notes, (0.0, 0.0), model),
    ])
}

/// `NotificationTray.show` → `ShowNotificationTask`: skipped when the habit
/// is done today (unless "at most"), has no reminder, is archived, or isn't
/// due on `date`'s weekday.
pub fn show(uuid: &str, date: LocalDate, model: &Model) -> Cmd {
    let (Some(habit), Some(data)) = (model.cache.habit(uuid), model.cache.data(uuid)) else {
        return Command::done();
    };
    if reminder_decision(habit, &data.computed, date, model.clock()) != ReminderDecision::Show {
        return Command::done();
    }
    cmd::notify(NotifyOperation::Show {
        notification: build_reminder_notification(habit, date, &model.view_prefs()),
    })
}

/// `ReminderController.onSnoozeDelayPicked` / `onSnoozeTimePicked`: store
/// the snooze, replan, and dismiss the notification.
pub fn snooze(uuid: &str, minutes: Option<i32>, at: Option<(i32, i32)>, model: &mut Model) -> Cmd {
    let Some(now) = model.now_local() else {
        return Command::done();
    };
    let until = match (minutes, at) {
        (Some(m), _) => snooze_until(now, m),
        (None, Some((h, m))) => upcoming_time(now, h, m),
        (None, None) => return Command::done(),
    };
    let mut snoozes = model.prefs.snoozes();
    snoozes.insert(uuid.to_owned(), until);
    model.prefs.set_snoozes(&snoozes);
    Command::all([
        schedule_all(model),
        cmd::notify(NotifyOperation::Cancel {
            habit: uuid.to_owned(),
        }),
    ])
}

/// Upstream discards a snooze once it's in the past (`removeSnoozeTime`).
pub fn prune_snoozes(model: &mut Model) {
    let Some(now) = model.now_local() else {
        return;
    };
    let snoozes = model.prefs.snoozes();
    let live: BTreeMap<_, _> = snoozes
        .iter()
        .filter(|(uuid, until)| **until > now && model.cache.habit(uuid).is_some())
        .map(|(k, v)| (k.clone(), *v))
        .collect();
    if live != snoozes {
        model.prefs.set_snoozes(&live);
    }
}

/// The snooze picker's answer: a delay, or "custom" (a time picker).
pub fn snooze_picked(habit: String, minutes: i32, model: &mut Model) -> Cmd {
    if minutes < 0 {
        model.dialog = Some(Dialog::SnoozeTime { habit });
        Command::done()
    } else {
        cmd::now(Pending::Snooze {
            habit,
            minutes: Some(minutes),
            at: None,
        })
    }
}
