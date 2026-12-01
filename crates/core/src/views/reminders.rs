//! Reminders: whether a reminder shows, the notification it shows, snoozing,
//! and the schedule of upcoming reminders, including a plan that fits iOS's
//! limit of 64 pending notifications.
//!
//! Ported from `core/ui/NotificationTray.kt` (`ShowNotificationTask`),
//! `jvmMain/.../reminders/ReminderScheduler.kt`, `DateUtils.kt`,
//! `notifications/AndroidNotificationTray.kt`,
//! `notifications/SnoozeDelayPickerActivity.kt` and
//! `receivers/ReminderController.kt`.
//!
//! Times are local wall-clock times ([`LocalDateTime`]). The shell turns them
//! into instants in the device's time zone, so DST is the platform's job.
//! Upstream keeps one alarm per habit and re-checks it when the alarm fires;
//! this module computes all upcoming fires instead, filtered with the same
//! checks against the current data, so it must be rerun whenever habits,
//! entries, preferences or snoozes change, at the start of each day, and on
//! app start.

use facet::Facet;
use serde::{Deserialize, Serialize};

use habits_domain::{
    Clock, ComputedHabit, DayOfWeek, EntryList, Habit, LocalDate, TargetType, WeekdayList,
};

use super::ViewPrefs;
use super::format::{self, strings};

/// iOS keeps at most this many pending local notifications per app.
pub const IOS_PENDING_LIMIT: usize = 64;

const MINUTES_PER_DAY: i64 = 24 * 60;

/// A local wall-clock time, to the minute.
#[derive(
    Facet, Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash,
)]
pub struct LocalDateTime {
    /// Days since 2000-01-01.
    pub day: i32,
    pub hour: i32,
    pub minute: i32,
}

impl LocalDateTime {
    pub fn new(date: LocalDate, hour: i32, minute: i32) -> Self {
        LocalDateTime {
            day: date.days_since_2000(),
            hour,
            minute,
        }
    }

    pub fn date(self) -> LocalDate {
        LocalDate::new(self.day)
    }

    fn total_minutes(self) -> i64 {
        i64::from(self.day) * MINUTES_PER_DAY + i64::from(self.hour) * 60 + i64::from(self.minute)
    }

    fn from_total_minutes(minutes: i64) -> Self {
        let rem = minutes.rem_euclid(MINUTES_PER_DAY);
        LocalDateTime {
            day: minutes.div_euclid(MINUTES_PER_DAY) as i32,
            hour: (rem / 60) as i32,
            minute: (rem % 60) as i32,
        }
    }

    /// This time plus `minutes` (wall-clock arithmetic).
    pub fn plus_minutes(self, minutes: i64) -> Self {
        Self::from_total_minutes(self.total_minutes() + minutes)
    }
}

/// When a reminder fires, for display and for the shell's scheduler.
#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct FireTime {
    /// Days since 2000-01-01.
    pub day: i32,
    /// `YYYY-MM-DD`.
    pub date: String,
    pub hour: i32,
    pub minute: i32,
}

impl From<LocalDateTime> for FireTime {
    fn from(t: LocalDateTime) -> Self {
        FireTime {
            day: t.day,
            date: format::iso_date(t.date()),
            hour: t.hour,
            minute: t.minute,
        }
    }
}

/// The outcome of upstream's `ShowNotificationTask.onPostExecute` checks,
/// in its order.
#[derive(Facet, Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(C)]
pub enum ReminderDecision {
    Show,
    /// Completed today, and not an "at most" habit.
    SkipCompleted,
    SkipNoReminder,
    SkipArchived,
    /// The reminder's weekdays exclude the reminder's date.
    SkipWeekday,
}

/// `ShowNotificationTask.onPostExecute`: whether the reminder for `date`
/// shows, given whether the habit is completed on the app's current day.
pub fn reminder_decision_with(
    habit: &Habit,
    completed_today: bool,
    date: LocalDate,
) -> ReminderDecision {
    // NotificationTray.kt:120-152
    if completed_today && habit.target_type != TargetType::AtMost {
        return ReminderDecision::SkipCompleted;
    }
    let Some(reminder) = habit.reminder else {
        return ReminderDecision::SkipNoReminder;
    };
    if habit.archived {
        return ReminderDecision::SkipArchived;
    }
    if !weekday_selected(reminder.days, date) {
        return ReminderDecision::SkipWeekday;
    }
    ReminderDecision::Show
}

/// [`reminder_decision_with`] using the habit's data: what the shell asks
/// when an alarm for `date` fires (`clock` is the app's current day).
pub fn reminder_decision(
    habit: &Habit,
    computed: &ComputedHabit,
    date: LocalDate,
    clock: Clock,
) -> ReminderDecision {
    reminder_decision_with(habit, computed.is_completed_today(clock), date)
}

/// `ShowNotificationTask.shouldShowReminderToday`.
fn weekday_selected(days: WeekdayList, date: LocalDate) -> bool {
    days.0[((date.day_of_week().days_since_sunday() + 1) % 7) as usize]
}

/// The notification's action buttons.
#[derive(Facet, Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(C)]
pub enum NotificationActionKind {
    /// Mark the day done (`WidgetBehavior.onAddRepetition`).
    Yes,
    /// Mark the day not done (`WidgetBehavior.onRemoveRepetition`).
    No,
    /// Open the app's number popup for the day.
    Enter,
    /// Open the snooze picker ([`build_snooze_picker`]).
    Snooze,
}

/// One notification action button.
#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct NotificationAction {
    pub kind: NotificationActionKind,
    pub label: String,
}

/// Which action set a notification uses (an iOS notification category).
#[derive(Facet, Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(C)]
pub enum NotificationCategory {
    /// Yes, No, Later.
    YesNo,
    /// Enter, Later.
    Numerical,
}

/// A reminder notification (`AndroidNotificationTray.buildNotification`).
#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct ReminderNotification {
    pub uuid: String,
    /// The day the actions write to (days since 2000). For a repeating iOS
    /// trigger it is the first delivery's day: use the delivery date.
    pub day: i32,
    /// `YYYY-MM-DD` of `day`.
    pub date: String,
    /// The habit name.
    pub title: String,
    /// The habit question, or "Have you completed this habit today?".
    pub text: String,
    /// Palette index (notification accent).
    pub color: i32,
    pub category: NotificationCategory,
    /// In order.
    pub actions: Vec<NotificationAction>,
    /// Android: an ongoing notification that can't be swiped away
    /// (re-posted when dismissed).
    pub sticky: bool,
}

/// The notification for `habit`'s reminder on `date`.
///
/// Upstream shows "Later" (snooze) only below Android 12, whose trampoline
/// rules broke its snooze picker; here it is always offered (deviation
/// views-3).
pub fn build_reminder_notification(
    habit: &Habit,
    date: LocalDate,
    prefs: &ViewPrefs,
) -> ReminderNotification {
    let action = |kind, label: &str| NotificationAction {
        kind,
        label: label.to_owned(),
    };
    let (category, mut actions) = if habit.is_numerical() {
        (
            NotificationCategory::Numerical,
            vec![action(NotificationActionKind::Enter, strings::ENTER)],
        )
    } else {
        (
            NotificationCategory::YesNo,
            vec![
                action(NotificationActionKind::Yes, strings::YES),
                action(NotificationActionKind::No, strings::NO),
            ],
        )
    };
    actions.push(action(NotificationActionKind::Snooze, strings::SNOOZE));
    // `if (habit.question.isBlank()) defaultText else habit.question`
    let text = if habits_domain::jvm::trim(&habit.question).is_empty() {
        strings::DEFAULT_REMINDER_QUESTION.to_owned()
    } else {
        habit.question.clone()
    };
    ReminderNotification {
        uuid: habit.uuid.clone(),
        day: date.days_since_2000(),
        date: format::iso_date(date),
        title: habit.name.clone(),
        text,
        color: habit.color.0,
        category,
        actions,
        sticky: prefs.sticky_notifications,
    }
}

/// The snooze picker (`SnoozeDelayPickerActivity`).
#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct SnoozePickerViewModel {
    pub uuid: String,
    pub title: String,
    /// Palette index (the custom time picker's accent).
    pub color: i32,
    pub options: Vec<SnoozeOption>,
}

/// One snooze choice.
#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct SnoozeOption {
    pub label: String,
    /// Delay in minutes ([`snooze_until`]), or -1: pick a time of day
    /// instead ([`upcoming_time`]).
    pub minutes: i32,
}

/// `R.array.snooze_picker_values`.
pub const SNOOZE_PICKER_VALUES: [i32; 8] = [15, 30, 60, 120, 240, 480, 1440, -1];

/// The snooze picker for `habit`.
pub fn build_snooze_picker(habit: &Habit) -> SnoozePickerViewModel {
    let labels = [
        strings::INTERVAL_15_MINUTES,
        strings::INTERVAL_30_MINUTES,
        strings::INTERVAL_1_HOUR,
        strings::INTERVAL_2_HOUR,
        strings::INTERVAL_4_HOUR,
        strings::INTERVAL_8_HOUR,
        strings::INTERVAL_24_HOUR,
        strings::INTERVAL_CUSTOM,
    ];
    SnoozePickerViewModel {
        uuid: habit.uuid.clone(),
        title: strings::SELECT_SNOOZE_DELAY.to_owned(),
        color: habit.color.0,
        options: labels
            .iter()
            .zip(SNOOZE_PICKER_VALUES)
            .map(|(label, minutes)| SnoozeOption {
                label: (*label).to_owned(),
                minutes,
            })
            .collect(),
    }
}

/// `ReminderScheduler.snoozeReminder`: snoozed until `minutes` after `now`.
/// Store it as the habit's `snoozed_until`.
pub fn snooze_until(now: LocalDateTime, minutes: i32) -> LocalDateTime {
    now.plus_minutes(i64::from(minutes))
}

/// `DateUtils.getUpcomingTimeInMillis`: the next `hour:minute`, today if it
/// hasn't passed (a time equal to `now` is still upcoming), else tomorrow.
/// Also the target of the snooze picker's custom time
/// (`ReminderController.onSnoozeTimePicked`).
pub fn upcoming_time(now: LocalDateTime, hour: i32, minute: i32) -> LocalDateTime {
    let today = LocalDateTime::new(now.date(), hour, minute);
    if now > today {
        LocalDateTime::new(now.date().plus(1), hour, minute)
    } else {
        today
    }
}

/// A habit with everything the reminder schedule reads.
#[derive(Clone, Copy, Debug)]
pub struct ReminderHabit<'a> {
    pub habit: &'a Habit,
    pub original_entries: &'a EntryList,
    pub computed: &'a ComputedHabit,
    /// The pending snooze (`WidgetPreferences.getSnoozeTime`), if any. A
    /// snooze in the past is ignored (upstream deletes it).
    pub snoozed_until: Option<LocalDateTime>,
}

/// Upcoming reminders: all fires, and the iOS plan.
#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct ReminderSchedule {
    /// Every reminder that would show in the horizon, by time then by
    /// habit (input order). Android schedules an exact alarm for each.
    pub fires: Vec<ReminderFire>,
    pub ios: IosReminderPlan,
}

/// One upcoming reminder.
#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct ReminderFire {
    pub uuid: String,
    pub at: FireTime,
    /// A snoozed reminder rather than the regular one.
    pub snoozed: bool,
    pub notification: ReminderNotification,
}

/// The pending iOS notification requests (`UNNotificationRequest`s), at
/// most [`IOS_PENDING_LIMIT`].
///
/// Each habit gets one daily repeating trigger when all 7 days are selected,
/// otherwise one weekly repeating trigger per selected weekday. An
/// occurrence the reminder rules skip (completed, snoozed past) can't be
/// left out of a repeating trigger, so that weekday gets a one-shot trigger
/// for its next occurrence that shows instead, until the next replan. A
/// pending snooze is a one-shot trigger. When there are more than 64, the
/// ones that fire soonest win.
#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct IosReminderPlan {
    /// Schedule these, replacing every pending request.
    pub requests: Vec<IosNotificationRequest>,
    /// Over the limit: not scheduled.
    pub overflow: Vec<IosNotificationRequest>,
}

/// One `UNNotificationRequest`.
#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct IosNotificationRequest {
    /// Stable per habit and trigger, e.g. `<uuid>.weekly.2`.
    pub identifier: String,
    pub uuid: String,
    pub trigger: IosTrigger,
    /// The trigger's next fire.
    pub next_fire: FireTime,
    pub notification: ReminderNotification,
}

/// A `UNCalendarNotificationTrigger`'s date components.
#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[repr(C)]
pub enum IosTrigger {
    /// Repeats every day.
    Daily { hour: i32, minute: i32 },
    /// Repeats every week; `weekday` as `Calendar` numbers it (1 Sunday …
    /// 7 Saturday).
    Weekly {
        weekday: i32,
        hour: i32,
        minute: i32,
    },
    /// Fires once.
    Once {
        year: i32,
        month: i32,
        day: i32,
        hour: i32,
        minute: i32,
    },
}

/// The day upstream's `getToday()` returns at `t`, with the midnight delay.
fn app_day_at(t: LocalDateTime, prefs: &ViewPrefs) -> LocalDate {
    t.plus_minutes(-i64::from(prefs.midnight_delay_hours()) * 60)
        .date()
}

/// Whether the reminder at `t` shows, judged with the data as it is now:
/// `ShowNotificationTask`'s checks, with completion on the app's day at `t`.
fn shows_at(h: &ReminderHabit<'_>, t: LocalDateTime, clock: Clock, prefs: &ViewPrefs) -> bool {
    let date = t.date();
    // Cheap checks first.
    let decision = reminder_decision_with(h.habit, false, date);
    if decision != ReminderDecision::Show {
        return false;
    }
    if h.habit.target_type == TargetType::AtMost {
        return true;
    }
    let app_day = app_day_at(t, prefs);
    // Yes/no completion doesn't depend on "today"; numerical completion
    // does (the current period and the placeholders up to today), so a
    // later day is judged as recomputing on that day would (without the
    // recompute: one per habit and day made a replan cost tens of ms).
    let completed = if !h.habit.is_numerical() || app_day == clock.today {
        h.computed.is_completed_on(app_day)
    } else {
        h.original_entries.numerical_completed_today(
            h.habit.frequency,
            h.habit.target_type,
            h.habit.target_value,
            Clock::new(app_day, clock.first_weekday),
        )
    };
    reminder_decision_with(h.habit, completed, date) == ReminderDecision::Show
}

/// The fires of one habit after `now`, before `horizon_end`: the pending
/// snooze, then every daily `hour:minute` after it (or after `now`), less the
/// ones that wouldn't show. Snoozed fires are flagged.
fn habit_fires(
    h: &ReminderHabit<'_>,
    now: LocalDateTime,
    horizon_end: LocalDate,
    clock: Clock,
    prefs: &ViewPrefs,
) -> Vec<(LocalDateTime, bool)> {
    // ReminderScheduler.schedule / scheduleAtTime
    let Some(reminder) = h.habit.reminder else {
        return Vec::new();
    };
    if h.habit.archived {
        return Vec::new();
    }
    let snooze = h.snoozed_until.filter(|&s| s > now);
    let mut fires = Vec::new();
    if let Some(s) = snooze
        && s.date() < horizon_end
    {
        fires.push((s, true));
    }
    let mut date = now.date();
    while date < horizon_end {
        let t = LocalDateTime::new(date, reminder.hour, reminder.minute);
        // A snooze replaces the regular reminders up to it. A reminder at
        // the current minute has passed: upstream's `getUpcomingTimeInMillis`
        // moves a time already past by a millisecond to the next day, and
        // the replan after a reminder fires runs within its minute (listing
        // it again would make an `AlarmManager` fire it again at once).
        let upcoming = match snooze {
            Some(s) => t > s,
            None => t > now,
        };
        if upcoming {
            fires.push((t, false));
        }
        date = date.plus(1);
    }
    fires.retain(|&(t, _)| shows_at(h, t, clock, prefs));
    fires
}

/// The reminder schedule from `now` (`ReminderScheduler.scheduleAll`, plus
/// `NotificationTray`'s checks): every fire on the `horizon_days` days from
/// `now`'s date, and the iOS plan. `clock` is the one `computed` was built
/// with (the app's current day and first weekday).
pub fn next_fire_times(
    habits: &[ReminderHabit<'_>],
    now: LocalDateTime,
    horizon_days: i32,
    clock: Clock,
    prefs: &ViewPrefs,
) -> ReminderSchedule {
    let horizon_end = now.date().plus(horizon_days.max(0));
    let mut fires: Vec<(LocalDateTime, usize, ReminderFire)> = Vec::new();
    for (index, h) in habits.iter().enumerate() {
        for (t, snoozed) in habit_fires(h, now, horizon_end, clock, prefs) {
            fires.push((
                t,
                index,
                ReminderFire {
                    uuid: h.habit.uuid.clone(),
                    at: t.into(),
                    snoozed,
                    notification: build_reminder_notification(h.habit, t.date(), prefs),
                },
            ));
        }
    }
    fires.sort_by_key(|(t, index, _)| (*t, *index));
    ReminderSchedule {
        fires: fires.into_iter().map(|(_, _, fire)| fire).collect(),
        ios: ios_plan(habits, now, clock, prefs),
    }
}

/// `Calendar.DAY_OF_WEEK` (1 Sunday … 7 Saturday).
fn calendar_weekday(day: DayOfWeek) -> i32 {
    day.days_since_sunday() + 1
}

/// See [`IosReminderPlan`].
fn ios_plan(
    habits: &[ReminderHabit<'_>],
    now: LocalDateTime,
    clock: Clock,
    prefs: &ViewPrefs,
) -> IosReminderPlan {
    // Two weeks covers each weekday's next occurrence and the one after.
    let horizon_end = now.date().plus(15);
    let mut all: Vec<(LocalDateTime, usize, IosNotificationRequest)> = Vec::new();
    for (index, h) in habits.iter().enumerate() {
        let habit = h.habit;
        let Some(reminder) = habit.reminder else {
            continue;
        };
        if habit.archived {
            continue;
        }
        let fires = habit_fires(h, now, horizon_end, clock, prefs);
        let request = |identifier: String, trigger: IosTrigger, at: LocalDateTime| {
            (
                at,
                index,
                IosNotificationRequest {
                    identifier,
                    uuid: habit.uuid.clone(),
                    trigger,
                    next_fire: at.into(),
                    notification: build_reminder_notification(habit, at.date(), prefs),
                },
            )
        };
        let once = |identifier: String, at: LocalDateTime| {
            let (year, month, day) = at.date().ymd();
            request(
                identifier,
                IosTrigger::Once {
                    year,
                    month,
                    day,
                    hour: at.hour,
                    minute: at.minute,
                },
                at,
            )
        };

        if let Some(&(s, _)) = fires.iter().find(|(_, snoozed)| *snoozed) {
            all.push(once(format!("{}.snooze", habit.uuid), s));
        }
        let regular: Vec<LocalDateTime> = fires
            .iter()
            .filter(|(_, snoozed)| !snoozed)
            .map(|&(t, _)| t)
            .collect();

        // The next occurrence of each weekday, before snoozes and checks.
        let next_occurrences = (0..8)
            .map(|offset| {
                LocalDateTime::new(now.date().plus(offset), reminder.hour, reminder.minute)
            })
            .filter(|&t| t > now)
            .take(7);
        let mut weekly = Vec::new();
        let mut all_regular = true;
        for t in next_occurrences {
            if !weekday_selected(reminder.days, t.date()) {
                continue;
            }
            if regular.contains(&t) {
                weekly.push(t);
                continue;
            }
            all_regular = false;
            let weekday = t.date().day_of_week();
            if let Some(&next) = regular
                .iter()
                .find(|&&r| r > t && r.date().day_of_week() == weekday)
            {
                all.push(once(
                    format!(
                        "{}.once.{}T{:02}{:02}",
                        habit.uuid,
                        format::iso_date(next.date()),
                        next.hour,
                        next.minute
                    ),
                    next,
                ));
            }
        }

        if reminder.days == WeekdayList::EVERY_DAY && all_regular {
            if let Some(&first) = weekly.iter().min() {
                all.push(request(
                    format!("{}.daily", habit.uuid),
                    IosTrigger::Daily {
                        hour: reminder.hour,
                        minute: reminder.minute,
                    },
                    first,
                ));
            }
        } else {
            for t in weekly {
                let weekday = calendar_weekday(t.date().day_of_week());
                all.push(request(
                    format!("{}.weekly.{weekday}", habit.uuid),
                    IosTrigger::Weekly {
                        weekday,
                        hour: reminder.hour,
                        minute: reminder.minute,
                    },
                    t,
                ));
            }
        }
    }

    all.sort_by(|a, b| {
        (a.0, a.1)
            .cmp(&(b.0, b.1))
            .then_with(|| a.2.identifier.cmp(&b.2.identifier))
    });
    let mut requests: Vec<IosNotificationRequest> = all.into_iter().map(|(_, _, r)| r).collect();
    let overflow = requests.split_off(requests.len().min(IOS_PENDING_LIMIT));
    IosReminderPlan { requests, overflow }
}
