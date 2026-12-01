//! Realistic habits for the ViewModel snapshots and the shells' screenshot
//! fixtures. Built on upstream's `HabitFixtures` with today = 2015-01-25 (a
//! Sunday, first weekday Sunday), so they line up with the ported tests.

use habits_domain::testing::{FixtureHabit, HabitFixtures, upstream_clock};
use habits_domain::{
    Clock, Entry, Frequency, HabitType, LocalDate, PaletteColor, Reminder, TargetType, WeekdayList,
};

pub fn clock() -> Clock {
    upstream_clock()
}

pub fn fixtures() -> HabitFixtures {
    HabitFixtures::new(clock())
}

/// Reminder weekdays from `[sat, sun, mon, tue, wed, thu, fri]` flags (the
/// `WeekdayList` order).
pub fn days(flags: [bool; 7]) -> WeekdayList {
    WeekdayList(flags)
}

/// Monday to Friday.
pub const WEEKDAYS: [bool; 7] = [false, false, true, true, true, true, true];

/// A tiny deterministic generator (PCG-style LCG) for plausible data.
pub struct Lcg(u64);

impl Lcg {
    pub fn new(seed: u64) -> Self {
        Lcg(seed)
    }

    pub fn below(&mut self, n: u32) -> u32 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        ((self.0 >> 33) as u32) % n
    }
}

fn add(h: &mut FixtureHabit, date: LocalDate, value: i32) {
    h.original_entries.add(Entry::new(date, value));
}

fn add_with_notes(h: &mut FixtureHabit, date: LocalDate, value: i32, notes: &str) {
    h.original_entries
        .add(Entry::with_notes(date, value, notes));
}

/// "Meditate": a daily yes/no habit with ~11 months of history, a couple of
/// lapses, skipped vacation days with a note, and a 07:30 reminder every day.
/// Done today.
pub fn yes_no_daily(f: &mut HabitFixtures) -> FixtureHabit {
    let today = f.clock.today;
    let mut h = f.create_empty_habit();
    h.habit.color = PaletteColor(7);
    h.habit.reminder = Some(Reminder {
        hour: 7,
        minute: 30,
        days: WeekdayList::EVERY_DAY,
    });
    let mut rng = Lcg::new(7);
    for offset in 0..330 {
        // Weaker stretches every ~4 months.
        let p = if (offset / 40) % 3 == 1 { 45 } else { 88 };
        let roll = rng.below(100);
        if roll < p {
            add(&mut h, today.minus(offset), Entry::YES_MANUAL);
        } else if roll < p + 5 {
            add(&mut h, today.minus(offset), Entry::NO);
        }
    }
    for offset in 20..24 {
        add_with_notes(&mut h, today.minus(offset), Entry::SKIP, "Vacation");
    }
    add(&mut h, today, Entry::YES_MANUAL);
    add_with_notes(
        &mut h,
        today.minus(2),
        Entry::YES_MANUAL,
        "Twenty minutes today",
    );
    h.recompute();
    h
}

/// Upstream `createLongHabit()` (3 times per week, 121 days) with a
/// Mon/Wed/Fri 18:00 reminder and a category.
pub fn three_per_week(f: &mut HabitFixtures) -> FixtureHabit {
    let mut h = f.create_long_habit();
    h.habit.name = "Gym".to_owned();
    h.habit.question = "Did you go to the gym today?".to_owned();
    h.habit.category = "Health".to_owned();
    h.habit.reminder = Some(Reminder {
        hour: 18,
        minute: 0,
        days: days([false, false, true, false, true, false, true]),
    });
    h.recompute();
    h
}

/// "Push-ups": at least 150 reps per week, ~5 months of data, weekday
/// reminders at 19:00.
pub fn numerical_at_least_weekly(f: &mut HabitFixtures) -> FixtureHabit {
    let today = f.clock.today;
    let mut h = f.create_empty_numerical_habit(TargetType::AtLeast);
    h.habit.name = "Push-ups".to_owned();
    h.habit.question = "How many push-ups did you do today?".to_owned();
    h.habit.unit = "reps".to_owned();
    h.habit.frequency = Frequency::WEEKLY;
    h.habit.target_value = 150.0;
    h.habit.color = PaletteColor(11);
    h.habit.reminder = Some(Reminder {
        hour: 19,
        minute: 0,
        days: days(WEEKDAYS),
    });
    let mut rng = Lcg::new(11);
    for offset in 1..150 {
        if rng.below(100) < 55 {
            let reps = 15 + rng.below(40) as i32;
            add(&mut h, today.minus(offset), reps * 1000);
        }
    }
    add_with_notes(&mut h, today.minus(3), 52_500, "New record");
    add(&mut h, today.minus(40), Entry::SKIP);
    h.recompute();
    h
}

/// "Coffee": at most 2 cups a day, two months of data, no reminder.
pub fn at_most(f: &mut HabitFixtures) -> FixtureHabit {
    let today = f.clock.today;
    let mut h = f.create_empty_numerical_habit(TargetType::AtMost);
    h.habit.name = "Coffee".to_owned();
    h.habit.question = "How many cups of coffee did you drink?".to_owned();
    h.habit.unit = "cups".to_owned();
    h.habit.target_value = 2.0;
    h.habit.color = PaletteColor(16);
    let mut rng = Lcg::new(16);
    for offset in 0..60 {
        let cups = [0, 1, 1, 2, 2, 2, 3, 4][rng.below(8) as usize];
        add(&mut h, today.minus(offset), cups * 1000);
    }
    add(&mut h, today.minus(9), 1500);
    h.recompute();
    h
}

/// Upstream `createNumericalHabit()` ("Run"), archived.
pub fn archived(f: &mut HabitFixtures) -> FixtureHabit {
    let mut h = f.create_numerical_habit();
    h.habit.archived = true;
    h.habit.reminder = Some(Reminder {
        hour: 6,
        minute: 15,
        days: WeekdayList::EVERY_DAY,
    });
    h.recompute();
    h
}

/// Upstream `createShortHabit()` ("Wake up early", 2 times in 3 days, entry
/// notes) with a description and a category.
pub fn with_notes(f: &mut HabitFixtures) -> FixtureHabit {
    let mut h = f.create_short_habit();
    h.habit.description = "Alarm at 5:45, phone charging in the kitchen.".to_owned();
    h.habit.category = "Morning".to_owned();
    h.habit.color = PaletteColor(14);
    h.recompute();
    h
}

/// Upstream `createEmptyHabit()`: no entries, no reminder.
pub fn empty(f: &mut HabitFixtures) -> FixtureHabit {
    let mut h = f.create_empty_habit();
    h.recompute();
    h
}

/// "Read": 5 times per week over three years (the history chart's widest).
pub fn long_history(f: &mut HabitFixtures) -> FixtureHabit {
    let today = f.clock.today;
    let mut h = f.build_habit();
    h.habit.name = "Read".to_owned();
    h.habit.question = "Did you read before bed?".to_owned();
    h.habit.habit_type = HabitType::YesNo;
    h.habit.frequency = Frequency::new(5, 7);
    h.habit.color = PaletteColor(13);
    h.habit.reminder = Some(Reminder {
        hour: 22,
        minute: 15,
        days: WeekdayList::EVERY_DAY,
    });
    let mut rng = Lcg::new(13);
    for offset in 0..(3 * 365) {
        let p = if offset > 700 { 55 } else { 72 };
        if rng.below(100) < p {
            add(&mut h, today.minus(offset), Entry::YES_MANUAL);
        }
    }
    h.recompute();
    h
}
