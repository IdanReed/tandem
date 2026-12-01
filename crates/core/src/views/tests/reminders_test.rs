//! Reminders.
//!
//! - Port of `uhabits-core/src/jvmTest/.../core/reminders/ReminderSchedulerTest.kt`.
//!   Upstream runs in GMT-4 and asserts UTC alarm instants; ours works in
//!   local wall-clock time, so each expected instant is converted back to
//!   GMT-4 local time (e.g. `unixTime(2015, 1, 27, 12, 30)` → 08:30).
//! - `NotificationTray.ShowNotificationTask` and
//!   `AndroidNotificationTray.buildNotification` have no upstream tests; the
//!   expectations below come from that code (file:line cited).
//! - The iOS plan has no upstream counterpart (PLAN.md §10).

use habits_domain::testing::{FixtureHabit, HabitFixtures};
use habits_domain::{
    Clock, DayOfWeek, Entry, Frequency, LocalDate, Reminder, TargetType, WeekdayList,
};

use crate::views::ViewPrefs;
use crate::views::reminders::{
    FireTime, IOS_PENDING_LIMIT, IosTrigger, LocalDateTime, NotificationActionKind,
    NotificationCategory, ReminderDecision, ReminderHabit, ReminderSchedule,
    build_reminder_notification, build_snooze_picker, next_fire_times, reminder_decision,
    reminder_decision_with, snooze_until, upcoming_time,
};

fn at(year: i32, month: i32, day: i32, hour: i32, minute: i32) -> LocalDateTime {
    LocalDateTime::new(LocalDate::from_ymd(year, month, day), hour, minute)
}

fn fire(t: LocalDateTime) -> FireTime {
    t.into()
}

fn every_day(hour: i32, minute: i32) -> Option<Reminder> {
    Some(Reminder {
        hour,
        minute,
        days: WeekdayList::EVERY_DAY,
    })
}

fn input(h: &FixtureHabit) -> ReminderHabit<'_> {
    ReminderHabit {
        habit: &h.habit,
        original_entries: &h.original_entries,
        computed: &h.computed,
        snoozed_until: None,
    }
}

fn schedule(
    habits: &[ReminderHabit<'_>],
    now: LocalDateTime,
    horizon_days: i32,
) -> ReminderSchedule {
    let clock = Clock::new(now.date(), DayOfWeek::Sunday);
    next_fire_times(habits, now, horizon_days, clock, &ViewPrefs::default())
}

/// The first fire of `uuid`, with whether it is snoozed.
fn first_fire(s: &ReminderSchedule, uuid: &str) -> Option<(FireTime, bool)> {
    s.fires
        .iter()
        .find(|f| f.uuid == uuid)
        .map(|f| (f.at.clone(), f.snoozed))
}

fn fixtures_at(today: LocalDate) -> HabitFixtures {
    HabitFixtures::new(Clock::new(today, DayOfWeek::Sunday))
}

// ── ReminderSchedulerTest ──

#[test]
fn test_schedule_all() {
    let now = at(2015, 1, 26, 13, 0);
    let mut fixtures = fixtures_at(now.date());
    let mut h1 = fixtures.create_empty_habit();
    let mut h2 = fixtures.create_empty_habit();
    let mut h3 = fixtures.create_empty_habit();
    h1.habit.reminder = every_day(8, 30);
    h2.habit.reminder = every_day(18, 30);
    h3.habit.reminder = None;
    for h in [&mut h1, &mut h2, &mut h3] {
        h.recompute();
    }

    let s = schedule(&[input(&h1), input(&h2), input(&h3)], now, 7);

    // unixTime(2015, 1, 27, 12, 30) in GMT-4
    assert_eq!(
        first_fire(&s, &h1.habit.uuid),
        Some((fire(at(2015, 1, 27, 8, 30)), false))
    );
    // unixTime(2015, 1, 26, 22, 30) in GMT-4
    assert_eq!(
        first_fire(&s, &h2.habit.uuid),
        Some((fire(at(2015, 1, 26, 18, 30)), false))
    );
    assert_eq!(first_fire(&s, &h3.habit.uuid), None);
}

/// `scheduleAtTime(habit, atTime)` (the snooze picker's custom time): the
/// alarm fires at that time, for that local date. Ours stores the time as a
/// snooze (deviation views-4).
#[test]
fn test_schedule_at_specific_time() {
    let now = at(2015, 1, 26, 13, 0);
    let mut fixtures = fixtures_at(now.date());
    let mut habit = fixtures.create_empty_habit();
    habit.habit.reminder = every_day(8, 30);
    habit.recompute();
    // atTime = unixTime(2015, 1, 30, 11, 30) → 07:30 GMT-4;
    // expectedCheckmarkTime = 2015-01-30.
    let at_time = at(2015, 1, 30, 7, 30);
    let h = ReminderHabit {
        snoozed_until: Some(at_time),
        ..input(&habit)
    };

    let s = schedule(&[h], now, 7);

    let (first, snoozed) = first_fire(&s, &habit.habit.uuid).unwrap();
    assert_eq!(first, fire(at_time));
    assert!(snoozed);
    assert_eq!(s.fires[0].notification.date, "2015-01-30");
}

#[test]
fn test_schedule_with_snooze() {
    // now = removeTimezone(unixTime(2015, 1, 1, 15, 0)) → 11:00 GMT-4.
    let now = at(2015, 1, 1, 11, 0);
    let mut fixtures = fixtures_at(now.date());
    let mut habit = fixtures.create_empty_habit();
    habit.habit.reminder = every_day(8, 30);
    habit.recompute();

    // snoozeTimeInFuture = unixTime(2015, 1, 1, 21, 0) → 17:00.
    let future = ReminderHabit {
        snoozed_until: Some(at(2015, 1, 1, 17, 0)),
        ..input(&habit)
    };
    let s = schedule(&[future], now, 7);
    let (first, snoozed) = first_fire(&s, &habit.habit.uuid).unwrap();
    assert_eq!(first, fire(at(2015, 1, 1, 17, 0)));
    assert!(snoozed);
    assert_eq!(s.fires[0].notification.date, "2015-01-01"); // todayCheckmarkTime

    // snoozeTimeInPast = unixTime(2015, 1, 1, 7, 0) → 03:00: discarded.
    let past = ReminderHabit {
        snoozed_until: Some(at(2015, 1, 1, 3, 0)),
        ..input(&habit)
    };
    let s = schedule(&[past], now, 7);
    let (first, snoozed) = first_fire(&s, &habit.habit.uuid).unwrap();
    // regularReminderTime = applyTimezone(unixTime(2015, 1, 2, 8, 30))
    assert_eq!(first, fire(at(2015, 1, 2, 8, 30)));
    assert!(!snoozed);
    assert_eq!(s.fires[0].notification.date, "2015-01-02"); // tomorrowCheckmarkTime
}

#[test]
fn test_schedule_later_today() {
    let now = at(2015, 1, 26, 6, 30);
    let mut fixtures = fixtures_at(now.date());
    let mut habit = fixtures.create_empty_habit();
    habit.habit.reminder = every_day(8, 30);
    habit.recompute();

    let s = schedule(&[input(&habit)], now, 7);

    // expectedReminderTime = unixTime(2015, 1, 26, 12, 30) → 08:30
    assert_eq!(
        first_fire(&s, &habit.habit.uuid),
        Some((fire(at(2015, 1, 26, 8, 30)), false))
    );
    assert_eq!(s.fires[0].notification.date, "2015-01-26");
}

#[test]
fn test_schedule_tomorrow() {
    let now = at(2015, 1, 26, 13, 0);
    let mut fixtures = fixtures_at(now.date());
    let mut habit = fixtures.create_empty_habit();
    habit.habit.reminder = every_day(8, 30);
    habit.recompute();

    let s = schedule(&[input(&habit)], now, 7);

    assert_eq!(
        first_fire(&s, &habit.habit.uuid),
        Some((fire(at(2015, 1, 27, 8, 30)), false))
    );
    assert_eq!(s.fires[0].notification.date, "2015-01-27");
}

#[test]
fn test_schedule_without_reminder() {
    let mut fixtures = HabitFixtures::default();
    let habit = fixtures.create_empty_habit();

    let s = schedule(&[input(&habit)], at(2015, 1, 26, 13, 0), 7);

    assert!(s.fires.is_empty());
    assert!(s.ios.requests.is_empty());
}

// ── Scheduling details (ReminderScheduler.kt, DateUtils.kt) ──

/// Port of `jvmTest/.../platform/time/DateUtilsTest.testGetUpcomingTimeInMillis`
/// (fixed local time 08:00 in GMT).
#[test]
fn test_get_upcoming_time_in_millis() {
    let now = at(2015, 1, 25, 8, 0);
    assert_eq!(upcoming_time(now, 10, 1), at(2015, 1, 25, 10, 1));
}

/// `DateUtils.getUpcomingTimeInMillis`: `if (localTime > time) time += DAY`,
/// so a reminder at exactly `now` is still today's.
#[test]
fn upcoming_time_includes_now() {
    let now = at(2015, 1, 26, 8, 30);
    assert_eq!(upcoming_time(now, 8, 30), now);
    assert_eq!(upcoming_time(now, 8, 29), at(2015, 1, 27, 8, 29));
    assert_eq!(upcoming_time(now, 23, 59), at(2015, 1, 26, 23, 59));
}

/// `ReminderScheduler.snoozeReminder`: now + minutes.
#[test]
fn snooze_adds_minutes_across_midnight() {
    assert_eq!(
        snooze_until(at(2015, 1, 31, 23, 50), 15),
        at(2015, 2, 1, 0, 5)
    );
    assert_eq!(
        snooze_until(at(2015, 1, 26, 8, 30), 1440),
        at(2015, 1, 27, 8, 30)
    );
}

/// The schedule lists one fire per selected day; days off are skipped like
/// `ShowNotificationTask.shouldShowReminderToday` skips them.
#[test]
fn fires_only_on_selected_weekdays() {
    let now = at(2015, 1, 25, 6, 0); // Sunday
    let mut fixtures = fixtures_at(now.date());
    let mut habit = fixtures.create_empty_habit();
    // Mon, Wed, Fri ([sat, sun, mon, tue, wed, thu, fri])
    habit.habit.reminder = Some(Reminder {
        hour: 7,
        minute: 0,
        days: WeekdayList([false, false, true, false, true, false, true]),
    });
    habit.recompute();

    let s = schedule(&[input(&habit)], now, 14);

    let dates: Vec<&str> = s.fires.iter().map(|f| f.at.date.as_str()).collect();
    assert_eq!(
        dates,
        [
            "2015-01-26",
            "2015-01-28",
            "2015-01-30",
            "2015-02-02",
            "2015-02-04",
            "2015-02-06"
        ]
    );
}

/// A snooze replaces the regular reminders up to it, then they resume
/// (upstream keeps one alarm per habit and reschedules after it fires).
#[test]
fn snooze_replaces_regular_reminders_until_it_fires() {
    let now = at(2015, 1, 26, 8, 31);
    let mut fixtures = fixtures_at(now.date());
    let mut habit = fixtures.create_empty_habit();
    habit.habit.reminder = every_day(8, 30);
    habit.recompute();
    let h = ReminderHabit {
        snoozed_until: Some(snooze_until(now, 1440)),
        ..input(&habit)
    };

    let s = schedule(&[h], now, 3);

    let times: Vec<(FireTime, bool)> = s.fires.iter().map(|f| (f.at.clone(), f.snoozed)).collect();
    assert_eq!(
        times,
        [
            (fire(at(2015, 1, 27, 8, 31)), true),
            (fire(at(2015, 1, 28, 8, 30)), false)
        ]
    );
}

#[test]
fn archived_habits_are_not_scheduled() {
    let now = at(2015, 1, 26, 6, 0);
    let mut fixtures = fixtures_at(now.date());
    let mut habit = fixtures.create_empty_habit();
    habit.habit.reminder = every_day(8, 30);
    habit.habit.archived = true;
    habit.recompute();

    let s = schedule(&[input(&habit)], now, 7);

    assert!(s.fires.is_empty());
    assert!(s.ios.requests.is_empty());
}

// ── NotificationTray.ShowNotificationTask (NotificationTray.kt:120-152) ──

#[test]
fn decision_skips_completed_habits_unless_at_most() {
    let mut fixtures = HabitFixtures::default();
    let today = fixtures.clock.today;
    let mut habit = fixtures.create_empty_habit();
    habit.habit.reminder = every_day(8, 0);
    habit
        .original_entries
        .add(Entry::new(today, Entry::YES_MANUAL));
    habit.recompute();
    assert_eq!(
        reminder_decision(&habit.habit, &habit.computed, today, fixtures.clock),
        ReminderDecision::SkipCompleted
    );

    let mut coffee = fixtures.create_empty_numerical_habit(TargetType::AtMost);
    coffee.habit.reminder = every_day(8, 0);
    coffee.recompute();
    // An empty AT_MOST day counts as completed (PLAN.md §5) …
    assert!(coffee.computed.is_completed_today(fixtures.clock));
    // … but AT_MOST habits are reminded anyway.
    assert_eq!(
        reminder_decision(&coffee.habit, &coffee.computed, today, fixtures.clock),
        ReminderDecision::Show
    );
}

#[test]
fn decision_checks_reminder_archive_and_weekday_in_order() {
    let mut fixtures = HabitFixtures::default();
    let today = fixtures.clock.today; // Sunday
    let mut habit = fixtures.create_empty_habit();

    assert_eq!(
        reminder_decision_with(&habit.habit, false, today),
        ReminderDecision::SkipNoReminder
    );
    habit.habit.reminder = Some(Reminder {
        hour: 8,
        minute: 0,
        // Saturday and Sunday only ([sat, sun, …]).
        days: WeekdayList([true, true, false, false, false, false, false]),
    });
    assert_eq!(
        reminder_decision_with(&habit.habit, false, today),
        ReminderDecision::Show
    );
    assert_eq!(
        reminder_decision_with(&habit.habit, false, today.plus(1)),
        ReminderDecision::SkipWeekday
    );
    habit.habit.archived = true;
    assert_eq!(
        reminder_decision_with(&habit.habit, false, today),
        ReminderDecision::SkipArchived
    );
    // Completion is checked first.
    assert_eq!(
        reminder_decision_with(&habit.habit, true, today),
        ReminderDecision::SkipCompleted
    );
}

/// The completion check uses the app's day at fire time: with the midnight
/// delay, a 01:00 reminder belongs to the previous day
/// (`computeToday(midnightDelayHours)`).
#[test]
fn completion_uses_the_app_day_with_midnight_delay() {
    let now = at(2015, 1, 25, 20, 0);
    let mut fixtures = fixtures_at(now.date());
    let mut habit = fixtures.create_empty_habit();
    habit.habit.reminder = every_day(1, 0);
    habit
        .original_entries
        .add(Entry::new(now.date(), Entry::YES_MANUAL));
    habit.recompute();
    let clock = Clock::new(now.date(), DayOfWeek::Sunday);
    let plain = ViewPrefs::default();
    let delayed = ViewPrefs {
        midnight_delay_enabled: true,
        ..ViewPrefs::default()
    };

    let without = next_fire_times(&[input(&habit)], now, 2, clock, &plain);
    let with = next_fire_times(&[input(&habit)], now, 2, clock, &delayed);

    assert_eq!(without.fires[0].at, fire(at(2015, 1, 26, 1, 0)));
    // Monday 01:00 is still Sunday for the app, and Sunday is done.
    assert!(with.fires.is_empty());
}

/// A numerical "at least" habit whose weekly target is met is complete for
/// the rest of the week: upstream sees that when the alarm fires (it
/// recomputes with the new day); the schedule recomputes as of each day.
#[test]
fn weekly_target_met_skips_the_rest_of_the_week() {
    let today = LocalDate::from_ymd(2015, 1, 21); // Wednesday
    let now = LocalDateTime::new(today, 6, 0);
    let mut fixtures = fixtures_at(today);
    let mut habit = fixtures.create_empty_numerical_habit(TargetType::AtLeast);
    habit.habit.frequency = Frequency::WEEKLY;
    habit.habit.target_value = 100.0;
    habit.habit.reminder = every_day(19, 0);
    habit
        .original_entries
        .add(Entry::new(today.minus(1), 120_000));
    habit.recompute();

    let s = schedule(&[input(&habit)], now, 7);

    // Week of Sun 18 – Sat 24 is done; Sunday 25 starts a new one.
    let dates: Vec<&str> = s.fires.iter().map(|f| f.at.date.as_str()).collect();
    assert_eq!(dates, ["2015-01-25", "2015-01-26", "2015-01-27"]);
}

// ── AndroidNotificationTray.buildNotification (AndroidNotificationTray.kt:93-163) ──

#[test]
fn yes_no_notification_has_yes_no_and_later() {
    let mut fixtures = HabitFixtures::default();
    let habit = fixtures.create_empty_habit();
    let n = build_reminder_notification(&habit.habit, fixtures.clock.today, &ViewPrefs::default());

    assert_eq!(n.title, "Meditate");
    assert_eq!(n.text, "Did you meditate this morning?");
    assert_eq!(n.category, NotificationCategory::YesNo);
    let actions: Vec<(NotificationActionKind, &str)> = n
        .actions
        .iter()
        .map(|a| (a.kind, a.label.as_str()))
        .collect();
    assert_eq!(
        actions,
        [
            (NotificationActionKind::Yes, "Yes"),
            (NotificationActionKind::No, "No"),
            (NotificationActionKind::Snooze, "Later")
        ]
    );
    assert_eq!(n.date, "2015-01-25");
    assert!(!n.sticky);
}

#[test]
fn numerical_notification_has_enter_and_later() {
    let mut fixtures = HabitFixtures::default();
    let habit = fixtures.create_numerical_habit();
    let prefs = ViewPrefs {
        sticky_notifications: true,
        ..ViewPrefs::default()
    };
    let n = build_reminder_notification(&habit.habit, fixtures.clock.today, &prefs);

    assert_eq!(n.category, NotificationCategory::Numerical);
    let kinds: Vec<NotificationActionKind> = n.actions.iter().map(|a| a.kind).collect();
    assert_eq!(
        kinds,
        [
            NotificationActionKind::Enter,
            NotificationActionKind::Snooze
        ]
    );
    assert_eq!(n.actions[0].label, "Enter");
    assert!(n.sticky);
}

#[test]
fn blank_question_uses_the_default_text() {
    let mut fixtures = HabitFixtures::default();
    let mut habit = fixtures.create_empty_habit();
    habit.habit.question = " \t ".to_owned();
    let n = build_reminder_notification(&habit.habit, fixtures.clock.today, &ViewPrefs::default());
    assert_eq!(n.text, "Have you completed this habit today?");
}

/// `SnoozeDelayPickerActivity` with `R.array.snooze_picker_names/values`.
#[test]
fn snooze_picker_offers_upstream_delays() {
    let mut fixtures = HabitFixtures::default();
    let habit = fixtures.create_empty_habit();
    let picker = build_snooze_picker(&habit.habit);
    assert_eq!(picker.title, "Select snooze delay");
    let options: Vec<(&str, i32)> = picker
        .options
        .iter()
        .map(|o| (o.label.as_str(), o.minutes))
        .collect();
    assert_eq!(
        options,
        [
            ("15 minutes", 15),
            ("30 minutes", 30),
            ("1 hour", 60),
            ("2 hours", 120),
            ("4 hours", 240),
            ("8 hours", 480),
            ("24 hours", 1440),
            ("Custom...", -1)
        ]
    );
}

// ── iOS plan ──

#[test]
fn ios_every_day_is_one_daily_trigger() {
    let now = at(2015, 1, 25, 6, 0);
    let mut fixtures = fixtures_at(now.date());
    let mut habit = fixtures.create_empty_habit();
    habit.habit.reminder = every_day(8, 30);
    habit.recompute();

    let s = schedule(&[input(&habit)], now, 7);

    assert_eq!(s.ios.requests.len(), 1);
    let r = &s.ios.requests[0];
    assert_eq!(r.identifier, format!("{}.daily", habit.habit.uuid));
    assert_eq!(
        r.trigger,
        IosTrigger::Daily {
            hour: 8,
            minute: 30
        }
    );
    assert_eq!(r.next_fire, fire(at(2015, 1, 25, 8, 30)));
    assert!(s.ios.overflow.is_empty());
}

#[test]
fn ios_some_days_are_weekly_triggers() {
    let now = at(2015, 1, 25, 9, 0); // Sunday, after the reminder
    let mut fixtures = fixtures_at(now.date());
    let mut habit = fixtures.create_empty_habit();
    // Sunday and Wednesday.
    habit.habit.reminder = Some(Reminder {
        hour: 8,
        minute: 30,
        days: WeekdayList([false, true, false, false, true, false, false]),
    });
    habit.recompute();

    let s = schedule(&[input(&habit)], now, 7);

    let triggers: Vec<(&IosTrigger, &str)> = s
        .ios
        .requests
        .iter()
        .map(|r| (&r.trigger, r.next_fire.date.as_str()))
        .collect();
    assert_eq!(
        triggers,
        [
            (
                &IosTrigger::Weekly {
                    weekday: 4,
                    hour: 8,
                    minute: 30
                },
                "2015-01-28"
            ),
            (
                &IosTrigger::Weekly {
                    weekday: 1,
                    hour: 8,
                    minute: 30
                },
                "2015-02-01"
            ),
        ]
    );
}

/// A repeating trigger can't skip today, so a habit done today gets weekly
/// triggers for the other days and a one-shot for next week's same day.
#[test]
fn ios_completed_today_replaces_todays_weekday_with_a_one_shot() {
    let now = at(2015, 1, 25, 6, 0);
    let mut fixtures = fixtures_at(now.date());
    let mut habit = fixtures.create_empty_habit();
    habit.habit.reminder = every_day(8, 30);
    habit
        .original_entries
        .add(Entry::new(now.date(), Entry::YES_MANUAL));
    habit.recompute();

    let s = schedule(&[input(&habit)], now, 7);

    assert_eq!(s.fires[0].at.date, "2015-01-26");
    let mut weekly: Vec<i32> = Vec::new();
    let mut once = Vec::new();
    for r in &s.ios.requests {
        match r.trigger {
            IosTrigger::Weekly { weekday, .. } => weekly.push(weekday),
            IosTrigger::Once {
                year, month, day, ..
            } => once.push((year, month, day)),
            IosTrigger::Daily { .. } => panic!("no daily trigger expected"),
        }
    }
    weekly.sort_unstable();
    assert_eq!(weekly, [2, 3, 4, 5, 6, 7]);
    assert_eq!(once, [(2015, 2, 1)]);
}

#[test]
fn ios_snooze_is_a_one_shot() {
    let now = at(2015, 1, 25, 8, 31);
    let mut fixtures = fixtures_at(now.date());
    let mut habit = fixtures.create_empty_habit();
    habit.habit.reminder = every_day(8, 30);
    habit.recompute();
    let h = ReminderHabit {
        snoozed_until: Some(snooze_until(now, 60)),
        ..input(&habit)
    };

    let s = schedule(&[h], now, 7);

    let snooze = &s.ios.requests[0];
    assert_eq!(snooze.identifier, format!("{}.snooze", habit.habit.uuid));
    assert_eq!(
        snooze.trigger,
        IosTrigger::Once {
            year: 2015,
            month: 1,
            day: 25,
            hour: 9,
            minute: 31
        }
    );
    // Tomorrow's regular reminder is still the next regular one, so the
    // daily trigger stays.
    assert!(
        s.ios
            .requests
            .iter()
            .any(|r| matches!(r.trigger, IosTrigger::Daily { .. }))
    );
}

/// More than 64 triggers: the soonest win, the rest overflow.
#[test]
fn ios_plan_keeps_the_64_soonest() {
    let now = at(2015, 1, 25, 6, 0); // Sunday
    let mut fixtures = fixtures_at(now.date());
    let mut habits = Vec::new();
    for i in 0..12 {
        let mut h = fixtures.create_empty_habit();
        // Monday to Saturday: 6 weekly triggers each, 72 in all.
        h.habit.reminder = Some(Reminder {
            hour: 7 + i,
            minute: 0,
            days: WeekdayList([true, false, true, true, true, true, true]),
        });
        h.recompute();
        habits.push(h);
    }
    let inputs: Vec<ReminderHabit<'_>> = habits.iter().map(input).collect();

    let s = schedule(&inputs, now, 7);

    assert_eq!(s.ios.requests.len(), IOS_PENDING_LIMIT);
    assert_eq!(s.ios.overflow.len(), 72 - IOS_PENDING_LIMIT);
    let last_kept = s.ios.requests.last().unwrap().next_fire.clone();
    let first_dropped = s.ios.overflow[0].next_fire.clone();
    assert!((last_kept.day, last_kept.hour) <= (first_dropped.day, first_dropped.hour));
    // The 8 latest: Saturday's reminders of the last 8 habits.
    assert!(
        s.ios
            .overflow
            .iter()
            .all(|r| r.next_fire.date == "2015-01-31")
    );
    assert_eq!(s.ios.overflow[0].next_fire.hour, 11);
}
