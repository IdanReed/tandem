//! M4 time correctness, through the core's events and its `Time` effect
//! (`Now { epoch_ms, utc_offset_ms }`, `After`), as a shell would drive it:
//!
//! - "today" at local midnight, with and without the midnight delay, in
//!   every UTC offset from −12:00 to +14:00 (half-hour and 45-minute ones
//!   included);
//! - the day rolling over while the app stays open;
//! - time zone changes mid-session (travel), on the same day and across one;
//! - DST changes in America/Chicago and Europe/London;
//! - reminders on DST days;
//! - entries keyed by each device's local date when two devices in
//!   different time zones check "today" near midnight.
//!
//! Upstream: `computeToday` (`JvmDates.kt`), `MidnightTimer`,
//! `DateUtils.getUpcomingTimeInMillis`. Behaviour and the shell contract:
//! `docs/core.md` ("Time zones and DST").

mod common;

use common::tz::{DAY, HOUR, MINUTE, Resolved, Zone, utc_midnight};
use common::{PastAlarms, Shell};
use habits_core::event::{AppEvent, Event, ListEvent};
use habits_core::prefs::keys;
use habits_core::view_model::CellContent;
use habits_core::views::Glyph;
use habits_domain::{
    DayOfWeek, Entry, Frequency, Habit, HabitType, LocalDate, Reminder, TargetType, WeekdayList,
};
use habits_sync::Change;

fn date(y: i32, m: i32, d: i32) -> LocalDate {
    LocalDate::from_ymd(y, m, d)
}

fn habit(index: u32, name: &str) -> Habit {
    let mut h = Habit::new(format!("{:032x}", 0xab00 + index));
    h.name = name.to_owned();
    h
}

fn with_reminder(mut h: Habit, hour: i32, minute: i32) -> Habit {
    h.reminder = Some(Reminder {
        hour,
        minute,
        days: WeekdayList::EVERY_DAY,
    });
    h
}

fn delay(on: bool) -> &'static str {
    if on { "true" } else { "false" }
}

fn check(shell: &Shell, uuid: &str, column: usize) -> CellContent {
    shell.row(uuid).expect("row on the list").cells[column]
        .content
        .clone()
}

const CHECKED: CellContent = CellContent::Glyph {
    glyph: Glyph::Check,
    stroked: false,
};

// ───────────────────────────── the zone model ─────────────────────────────

#[test]
fn zone_rules_match_2026() {
    // US: 8 March and 1 November 2026; EU: 29 March and 25 October 2026.
    assert_eq!(
        Zone::Chicago.dst(2026),
        Some((
            utc_midnight(2026, 3, 8) + 8 * HOUR,
            utc_midnight(2026, 11, 1) + 7 * HOUR
        ))
    );
    assert_eq!(
        Zone::London.dst(2026),
        Some((
            utc_midnight(2026, 3, 29) + HOUR,
            utc_midnight(2026, 10, 25) + HOUR
        ))
    );
    for d in [
        date(2026, 3, 8),
        date(2026, 11, 1),
        date(2026, 3, 29),
        date(2026, 10, 25),
    ] {
        assert_eq!(d.day_of_week(), DayOfWeek::Sunday);
    }
    // 02:30 on 8 March doesn't exist in Chicago; 01:30 on 1 November is twice.
    assert_eq!(
        Zone::Chicago.resolve(utc_midnight(2026, 3, 8) + 2 * HOUR + 30 * MINUTE),
        Resolved::Gap {
            ends: utc_midnight(2026, 3, 8) + 8 * HOUR
        }
    );
    assert_eq!(
        Zone::Chicago.resolve(utc_midnight(2026, 11, 1) + HOUR + 30 * MINUTE),
        Resolved::Overlap {
            earlier: utc_midnight(2026, 11, 1) + 6 * HOUR + 30 * MINUTE,
            later: utc_midnight(2026, 11, 1) + 7 * HOUR + 30 * MINUTE,
        }
    );
    assert_eq!(
        Zone::London.offset_at(utc_midnight(2026, 7, 1)),
        HOUR as i32
    );
    assert_eq!(
        Zone::Chicago.offset_at(utc_midnight(2026, 1, 1)),
        -6 * HOUR as i32
    );
}

// ─────────────────────── today at the day boundary ───────────────────────

/// −12:00 … +14:00, with the half-hour (−09:30, −03:30, +05:30, +09:30,
/// +10:30) and 45-minute (+05:45, +08:45, +12:45, +13:45) offsets.
const OFFSETS_MIN: [i32; 19] = [
    -720, -660, -600, -570, -480, -300, -210, -60, 0, 60, 330, 345, 525, 570, 630, 765, 780, 825,
    840,
];

/// `computeToday(hourOffset)`: the local date of `now + offset − delay`.
/// One millisecond before local midnight (03:00 with the delay) is still
/// the old day; midnight itself is the new one.
#[test]
fn today_flips_at_local_midnight_in_every_offset() {
    let day = date(2026, 12, 1);
    for offset in OFFSETS_MIN {
        for delayed in [false, true] {
            let zone = Zone::Fixed(offset);
            let boundary = if delayed { 3 } else { 0 };
            let mut shell = Shell::at_local(zone, day, 12, 0)
                .not_first_run()
                .with_pref(keys::MIDNIGHT_DELAY, delay(delayed))
                .start();
            let what = format!("UTC{offset:+} min, delay {delayed}");
            assert_eq!(shell.today(), day, "{what}");

            let next = zone.instant(day.plus(1), boundary, 0);
            shell.foreground_at(next - 1);
            assert_eq!(shell.today(), day, "{what}: 1 ms before the boundary");
            assert_eq!(shell.view().list.days[0].date, day.0, "{what}");

            shell.foreground_at(next);
            assert_eq!(shell.today(), day.plus(1), "{what}: at the boundary");
            let days = shell.view().list.days;
            assert_eq!(days[0].date, day.plus(1).0, "{what}");
            assert_eq!(days[1].date, day.0, "{what}");
            assert_eq!(days[0].day, "2", "{what}");
            assert_eq!(days[0].weekday, "WED", "{what}");
        }
    }
}

/// With the app open and nothing else happening, the midnight timer moves
/// "today" one second after each local midnight (03:00 with the delay), as
/// upstream's `MidnightTimer`, day after day.
#[test]
fn midnight_timer_moves_today_while_the_app_stays_open() {
    let day = date(2026, 12, 1);
    for offset in OFFSETS_MIN {
        for delayed in [false, true] {
            let zone = Zone::Fixed(offset);
            let boundary = if delayed { 3 } else { 0 };
            let mut shell = Shell::at_local(zone, day, 21, 0)
                .not_first_run()
                .with_pref(keys::MIDNIGHT_DELAY, delay(delayed))
                .start();
            for k in 1..=3 {
                let what = format!("UTC{offset:+} min, delay {delayed}, day {k}");
                let next = zone.instant(day.plus(k), boundary, 0);
                shell.advance_to(next - 1);
                assert_eq!(shell.today(), day.plus(k - 1), "{what}: before");
                shell.advance_to(next + 1_001);
                assert_eq!(shell.today(), day.plus(k), "{what}: after");
                assert_eq!(shell.view().list.days[0].date, day.plus(k).0, "{what}");
            }
        }
    }
}

/// The day rolls over with the app open: the header shifts, yesterday's
/// check moves to the second column, and completion is recomputed for the
/// new day — here a new week for a weekly target — so "hide completed"
/// shows both habits again. Widgets and reminders move to the new day.
#[test]
fn rollover_while_open_shifts_the_list_and_recomputes_completion() {
    let zone = Zone::Fixed(-300);
    let saturday = date(2026, 11, 28);
    assert_eq!(saturday.day_of_week(), DayOfWeek::Saturday);
    let daily = with_reminder(habit(1, "Daily"), 9, 0);
    let mut weekly = with_reminder(habit(2, "Weekly"), 9, 0);
    weekly.habit_type = HabitType::Numerical;
    weekly.frequency = Frequency::new(1, 7);
    weekly.target_value = 10.0;
    let habits = vec![
        (daily.clone(), vec![Entry::new(saturday, Entry::YES_MANUAL)]),
        (weekly.clone(), vec![Entry::new(saturday.minus(3), 12_000)]),
    ];
    let mut shell = Shell::at_local(zone, saturday, 23, 0)
        .with_habits(&habits)
        .not_first_run()
        .with_pref(keys::SHOW_COMPLETED, "false")
        .with_pref(keys::FIRST_WEEKDAY, "1")
        .start();
    assert!(shell.habit_rows().is_empty(), "both are done this week");
    let widgets = shell.widget_updates;
    let schedules = shell.schedules.len();

    shell.advance_to(zone.instant(saturday.plus(1), 0, 0) + 1_001);
    let sunday = saturday.plus(1);
    assert_eq!(shell.today(), sunday);
    let view = shell.view();
    assert_eq!(view.list.days[0].date, sunday.0);
    assert_eq!(view.list.days[0].weekday, "SUN");
    assert_eq!(shell.habit_rows().len(), 2, "a new day and a new week");
    assert_eq!(check(&shell, &daily.uuid, 1), CHECKED, "yesterday's check");
    assert_ne!(check(&shell, &daily.uuid, 0), CHECKED);
    let weekly_row = shell.row(&weekly.uuid).expect("weekly row");
    assert_eq!(weekly_row.cells[4].date, date(2026, 11, 25).0);
    assert!(shell.widget_updates > widgets, "widgets redrawn");
    let plan = &shell.schedules[schedules..];
    assert!(!plan.is_empty(), "reminders replanned");
    let first = &plan.last().unwrap().fires[0];
    assert_eq!((first.at.day, first.at.hour), (sunday.0, 9));
}

// ─────────────────────────── time zone changes ───────────────────────────

/// Flying west on the same calendar day: "today" stays, and the next day
/// starts at the new zone's midnight, not the old one's.
#[test]
fn time_zone_change_on_the_same_day() {
    let day = date(2026, 12, 1);
    let paris = Zone::Fixed(60);
    let new_york = Zone::Fixed(-300);
    let mut shell = Shell::at_local(paris, day, 10, 0).not_first_run().start();
    shell.zone = new_york;
    shell.foreground_at(shell.now_ms);
    assert_eq!(shell.today(), day, "04:00 in New York");

    // Paris midnight passes: still the 1st in New York.
    shell.advance_to(paris.instant(day.plus(1), 0, 0) + 2_000);
    assert_eq!(shell.today(), day);
    shell.advance_to(new_york.instant(day.plus(1), 0, 0) - 1);
    assert_eq!(shell.today(), day);
    shell.advance_to(new_york.instant(day.plus(1), 0, 0) + 1_001);
    assert_eq!(shell.today(), day.plus(1));
}

/// Flying east across midnight: the app comes back on the next day, and a
/// check of "today" is that day's. Flying back west, "today" is the earlier
/// day again (the device's local date decides, as upstream).
#[test]
fn time_zone_change_across_a_day_boundary() {
    let day = date(2026, 12, 1);
    let new_york = Zone::Fixed(-300);
    let tokyo = Zone::Fixed(540);
    let h = habit(1, "Stretch");
    let mut shell = Shell::at_local(new_york, day, 22, 0)
        .with_habits(&[(h.clone(), Vec::new())])
        .not_first_run()
        .start();
    shell.zone = tokyo;
    shell.foreground_at(shell.now_ms + 13 * HOUR);
    assert_eq!(shell.now_ms, tokyo.instant(day.plus(2), 1, 0));
    assert_eq!(shell.today(), day.plus(2));
    assert_eq!(shell.view().list.days[0].date, day.plus(2).0);

    shell.send(Event::List(ListEvent::CellLongPressed {
        uuid: h.uuid.clone(),
        date: shell.today().0,
        x: 0.0,
        y: 0.0,
    }));
    assert_eq!(
        shell.local_entry_changes(&h.uuid),
        vec![(day.plus(2), Entry::YES_MANUAL)]
    );
    assert_eq!(check(&shell, &h.uuid, 0), CHECKED);

    shell.zone = new_york;
    shell.foreground_at(shell.now_ms);
    assert_eq!(shell.today(), day.plus(1), "11:00 on the 2nd in New York");
    assert_ne!(check(&shell, &h.uuid, 0), CHECKED, "the 3rd is ahead");
}

/// A time zone change the core first sees through an edit (no foreground):
/// the tapped day keeps the entry, "today" follows the new zone, and the
/// next day starts at the new zone's midnight even when that comes before
/// the old zone's.
#[test]
fn time_zone_change_noticed_by_an_edit() {
    let day = date(2026, 12, 1);
    let london = Zone::Fixed(0);
    let new_york = Zone::Fixed(-300);
    let h = habit(1, "Read");
    let mut shell = Shell::at_local(london, day, 1, 0)
        .with_habits(&[(h.clone(), Vec::new())])
        .not_first_run()
        .start();
    let tapped = shell.view().list.days[0].date;
    assert_eq!(tapped, day.0);
    // The phone switched to New York time (20:00 on the 30th) meanwhile.
    shell.zone = new_york;
    shell.send(Event::List(ListEvent::CellLongPressed {
        uuid: h.uuid.clone(),
        date: tapped,
        x: 0.0,
        y: 0.0,
    }));
    assert_eq!(
        shell.local_entry_changes(&h.uuid),
        vec![(day, Entry::YES_MANUAL)],
        "the day the user tapped"
    );
    assert_eq!(shell.today(), day.minus(1));

    // New York's midnight comes 19 h before London's next one.
    shell.advance_to(new_york.instant(day, 0, 0) + 1_001);
    assert_eq!(shell.today(), day, "the 1st began in New York");
}

// ────────────────────────────────── DST ──────────────────────────────────

/// Walks the clock across a DST change in 5-minute steps, reading the time
/// at each one (`Foreground`): "today" is the local date of `now − delay`,
/// never goes back, and steps through consecutive days.
fn walk(zone: Zone, from: i64, to: i64, delayed: bool) {
    let mut shell = Shell::new(zone, from)
        .not_first_run()
        .with_pref(keys::MIDNIGHT_DELAY, delay(delayed))
        .start();
    let delay_ms = if delayed { 3 * HOUR } else { 0 };
    let mut last = shell.today();
    let mut t = from;
    while t <= to {
        shell.foreground_at(t);
        let expected = LocalDate::from_unix_time_ms(zone.local(t) - delay_ms);
        let today = shell.today();
        assert_eq!(today, expected, "{zone:?} at {t} (delay {delayed})");
        assert!(
            today == last || today == last.plus(1),
            "{zone:?}: {last} then {today} (delay {delayed})"
        );
        last = today;
        t += 5 * MINUTE;
    }
}

#[test]
fn dst_changes_never_skip_or_repeat_a_day() {
    for zone in [Zone::Chicago, Zone::London] {
        let (spring, fall) = zone.dst(2026).unwrap();
        for delayed in [false, true] {
            walk(zone, spring - DAY, spring + DAY, delayed);
            walk(zone, fall - DAY, fall + DAY, delayed);
        }
    }
}

/// The repeated hour of a fall-back change is the same day both times,
/// with and without the delay.
#[test]
fn the_repeated_hour_is_one_day() {
    let first = Zone::Chicago.instant(date(2026, 11, 1), 1, 30);
    let second = first + HOUR;
    assert_eq!(Zone::Chicago.local(first), Zone::Chicago.local(second));
    for (delayed, expected) in [(false, date(2026, 11, 1)), (true, date(2026, 10, 31))] {
        let mut shell = Shell::new(Zone::Chicago, first)
            .not_first_run()
            .with_pref(keys::MIDNIGHT_DELAY, delay(delayed))
            .start();
        assert_eq!(shell.today(), expected);
        shell.foreground_at(second);
        assert_eq!(shell.today(), expected);
    }
}

/// The open app's midnight timer across DST nights: the next day starts one
/// second after the local boundary, never an hour late, and only once. With
/// the midnight delay the boundary (03:00) comes after the change, so the
/// core, which only knows the current UTC offset, must not wait the
/// pre-change hour count on a spring-forward night.
#[test]
fn midnight_timer_across_dst_nights() {
    for zone in [Zone::Chicago, Zone::London] {
        let (spring, fall) = zone.dst(2026).unwrap();
        for change in [spring, fall] {
            let change_day = LocalDate::from_unix_time_ms(zone.local(change));
            for delayed in [false, true] {
                let what = format!("{zone:?} {change_day} delay {delayed}");
                let boundary = zone.instant(change_day, if delayed { 3 } else { 0 }, 0);
                let mut shell = Shell::at_local(zone, change_day.minus(1), 20, 0)
                    .not_first_run()
                    .with_pref(keys::MIDNIGHT_DELAY, delay(delayed))
                    .start();
                let before = shell.today();
                assert_eq!(before, change_day.minus(1), "{what}");
                shell.advance_to(boundary - 1);
                assert_eq!(shell.today(), before, "{what}: early");
                shell.advance_to(boundary + 1_001);
                assert_eq!(shell.today(), change_day, "{what}: on time");
                shell.advance_to(boundary + 20 * HOUR);
                assert_eq!(shell.today(), change_day, "{what}: once");
            }
        }
    }
}

// ───────────────────────────── reminders and DST ─────────────────────────────

/// Runs a shell with one daily reminder at `hour:minute` from noon the day
/// before `day` to noon the day after, returning the instants it showed a
/// notification for `day`.
fn reminders_on(
    zone: Zone,
    day: LocalDate,
    hour: i32,
    minute: i32,
    past: PastAlarms,
    replan_at: &[i64],
) -> Vec<i64> {
    let h = with_reminder(habit(7, "Pills"), hour, minute);
    let mut shell = Shell::at_local(zone, day.minus(1), 12, 0)
        .with_habits(&[(h.clone(), Vec::new())])
        .not_first_run();
    shell.past_alarms = past;
    let mut shell = shell.start();
    for &t in replan_at {
        shell.advance_to(t);
        shell.send(Event::App(AppEvent::Foreground));
    }
    shell.advance_to(zone.instant(day.plus(1), 12, 0));
    // The core lists the reminder at its local time, never shifted.
    for schedule in &shell.schedules {
        for fire in &schedule.fires {
            assert_eq!((fire.at.hour, fire.at.minute), (hour, minute));
        }
    }
    shell
        .shown_for(&h.uuid)
        .iter()
        .filter(|s| s.day == day.0)
        .map(|s| s.at_ms)
        .collect()
}

/// A 02:30 reminder on spring-forward day (02:00 → 03:00): 02:30 doesn't
/// exist; it shows once, at 03:00 (the first instant after the gap), even
/// when the app replans just before and just after the change.
#[test]
fn reminder_in_the_spring_forward_gap_fires_once_at_the_end_of_the_gap() {
    let day = date(2026, 3, 8);
    let (change, _) = Zone::Chicago.dst(2026).unwrap();
    for replans in [vec![], vec![change - MINUTE, change + 10 * MINUTE]] {
        let shown = reminders_on(Zone::Chicago, day, 2, 30, PastAlarms::Drop, &replans);
        assert_eq!(shown.len(), 1, "replans {replans:?}: {shown:?}");
        assert_eq!(shown[0] - common::ALARM_LATENCY_MS, change);
    }
    // London: 01:30 on 29 March doesn't exist (01:00 → 02:00).
    let (change, _) = Zone::London.dst(2026).unwrap();
    let shown = reminders_on(
        Zone::London,
        date(2026, 3, 29),
        1,
        30,
        PastAlarms::Drop,
        &[],
    );
    assert_eq!(shown, vec![change + common::ALARM_LATENCY_MS]);
}

/// A 01:30 reminder on fall-back day (02:00 → 01:00): 01:30 happens twice;
/// it shows once, the first time, even when the app replans during the
/// repeated hour.
#[test]
fn reminder_in_the_fall_back_overlap_fires_once_the_first_time() {
    let day = date(2026, 11, 1);
    let first = Zone::Chicago.instant(day, 1, 30);
    for replans in [vec![], vec![first + 10 * MINUTE, first + 45 * MINUTE]] {
        let shown = reminders_on(Zone::Chicago, day, 1, 30, PastAlarms::Drop, &replans);
        assert_eq!(
            shown,
            vec![first + common::ALARM_LATENCY_MS],
            "replans {replans:?}"
        );
    }
    let day = date(2026, 10, 25);
    let first = Zone::London.instant(day, 1, 30);
    let shown = reminders_on(
        Zone::London,
        day,
        1,
        30,
        PastAlarms::Drop,
        &[first + 45 * MINUTE],
    );
    assert_eq!(shown, vec![first + common::ALARM_LATENCY_MS]);
}

/// The replan that follows a reminder (`ReminderDue` → reschedule) happens
/// within the reminder's minute; it must not list that reminder again, or
/// an `AlarmManager` shell, which fires a past alarm at once, shows it over
/// and over until the minute ends. Upstream's `getUpcomingTimeInMillis`
/// moves a time already passed (by a millisecond) to the next day.
#[test]
fn a_reminder_shows_once_even_if_the_shell_fires_past_alarms() {
    let day = date(2026, 12, 1);
    for zone in [Zone::Fixed(0), Zone::Chicago, Zone::Fixed(345)] {
        let shown = reminders_on(zone, day, 8, 30, PastAlarms::FireNow, &[]);
        assert_eq!(shown.len(), 1, "{zone:?}: shown {} times", shown.len());
        assert_eq!(
            shown[0],
            zone.instant(day, 8, 30) + common::ALARM_LATENCY_MS
        );
    }
}

// ─────────────────────────── sync keys across zones ───────────────────────────

fn changes_of(shell: &Shell) -> Vec<Change> {
    shell.store.outbox.iter().map(|(_, c)| c.clone()).collect()
}

/// Restarts a device with `incoming` merged into its store (what a sync
/// round leaves behind).
fn synced(shell: &Shell, incoming: &[Change]) -> Shell {
    let mut store = shell.store.clone();
    store.state.apply_all(incoming);
    let mut restarted = Shell::new(shell.zone, shell.now_ms);
    restarted.store = store;
    restarted.start()
}

/// At 09:30 UTC on 1 December it is 23:30 on the 1st in Kiritimati (+14) and
/// 23:30 on 30 November in Honolulu (−10). Each device checks "today": the
/// entries are keyed by each device's local date, so they are different
/// entries and both survive the sync (no conflict). Honolulu shows the 1st
/// once its own day turns; the HLCs carry UTC wall time.
#[test]
fn two_devices_in_different_zones_check_today_near_midnight() {
    let kiritimati = Zone::Fixed(14 * 60);
    let honolulu = Zone::Fixed(-10 * 60);
    let now = utc_midnight(2026, 12, 1) + 9 * HOUR + 30 * MINUTE;
    let h = habit(1, "Journal");
    let seed = [(h.clone(), Vec::new())];
    let mut a = Shell::new(kiritimati, now)
        .with_habits(&seed)
        .not_first_run()
        .start();
    let mut b = Shell::new(honolulu, now).with_habits(&seed).not_first_run();
    b.store.node = 0xb;
    let mut b = b.start();
    assert_eq!(a.today(), date(2026, 12, 1));
    assert_eq!(b.today(), date(2026, 11, 30));

    for device in [&mut a, &mut b] {
        let today = device.today().0;
        device.send(Event::List(ListEvent::CellLongPressed {
            uuid: h.uuid.clone(),
            date: today,
            x: 0.0,
            y: 0.0,
        }));
    }
    assert_eq!(
        a.local_entry_changes(&h.uuid),
        vec![(date(2026, 12, 1), Entry::YES_MANUAL)]
    );
    assert_eq!(
        b.local_entry_changes(&h.uuid),
        vec![(date(2026, 11, 30), Entry::YES_MANUAL)]
    );
    for c in changes_of(&a).iter().chain(&changes_of(&b)) {
        assert_eq!(c.hlc().wall_ms, now, "HLCs are UTC wall time");
    }

    let a2 = synced(&a, &changes_of(&b));
    let mut b2 = synced(&b, &changes_of(&a));
    // Kiritimati: its check today, Honolulu's yesterday.
    assert_eq!(check(&a2, &h.uuid, 0), CHECKED);
    assert_eq!(check(&a2, &h.uuid, 1), CHECKED);
    // Honolulu: its check today; the 1st is still ahead, off the list.
    assert_eq!(check(&b2, &h.uuid, 0), CHECKED);
    assert_ne!(check(&b2, &h.uuid, 1), CHECKED);
    assert_eq!(b2.view().list.days[0].date, date(2026, 11, 30).0);
    assert!(
        b2.row(&h.uuid)
            .unwrap()
            .cells
            .iter()
            .all(|c| c.date < date(2026, 12, 1).0)
    );
    // Half an hour later Honolulu's 1st begins, with Kiritimati's check.
    b2.advance_by(31 * MINUTE);
    assert_eq!(b2.today(), date(2026, 12, 1));
    assert_eq!(check(&b2, &h.uuid, 0), CHECKED);
    assert_eq!(check(&b2, &h.uuid, 1), CHECKED);
}

/// With the midnight delay, a check at 01:00 on the 2nd is the 1st's: the
/// delay only shifts which date is "today"; entries keep calendar dates.
#[test]
fn the_midnight_delay_keys_late_night_checks_to_the_evening_before() {
    let zone = Zone::Fixed(60);
    let h = habit(1, "Journal");
    let mut shell = Shell::at_local(zone, date(2026, 12, 2), 1, 0)
        .with_habits(&[(h.clone(), Vec::new())])
        .not_first_run()
        .with_pref(keys::MIDNIGHT_DELAY, "true")
        .start();
    assert_eq!(shell.today(), date(2026, 12, 1));
    let today = shell.today().0;
    shell.send(Event::List(ListEvent::CellLongPressed {
        uuid: h.uuid.clone(),
        date: today,
        x: 0.0,
        y: 0.0,
    }));
    assert_eq!(
        shell.local_entry_changes(&h.uuid),
        vec![(date(2026, 12, 1), Entry::YES_MANUAL)]
    );
}

/// A numerical reminder on a later day is judged as of that day: a weekly
/// target met this week (the 25-hour fall-back week) skips the rest of the
/// week's reminders and resumes on the first day of the next week.
#[test]
fn numerical_reminders_follow_the_week() {
    let zone = Zone::Chicago;
    // Wednesday 4 November 2026, the week after the fall-back change.
    let wednesday = date(2026, 11, 4);
    let mut h = with_reminder(habit(3, "Run"), 18, 0);
    h.habit_type = HabitType::Numerical;
    h.frequency = Frequency::new(1, 7);
    h.target_type = TargetType::AtLeast;
    h.target_value = 20.0;
    let shell = Shell::at_local(zone, wednesday, 12, 0)
        .with_habits(&[(h.clone(), vec![Entry::new(wednesday.minus(1), 21_000)])])
        .not_first_run()
        .with_pref(keys::FIRST_WEEKDAY, "1")
        .start();
    let plan = shell.schedules.last().expect("a plan");
    let days: Vec<i32> = plan.fires.iter().map(|f| f.at.day).collect();
    // Met this week (Sun 1 – Sat 7): the next reminder is Sunday the 8th.
    assert_eq!(days.first(), Some(&date(2026, 11, 8).0), "{days:?}");
}
