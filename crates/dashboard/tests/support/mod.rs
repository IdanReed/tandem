//! Fixtures shared by the router tests and `examples/demo.rs`: replica states
//! built through `habits_sync` changes, from upstream's `HabitFixtures` (tests)
//! or from a deterministic year-long generator (demo).
#![allow(dead_code)]

use habits_dashboard::MemoryData;
use habits_domain::testing::{FixtureHabit, HabitFixtures};
use habits_domain::{
    Clock, DayOfWeek, Entry, EntryList, Frequency, Habit, HabitType, LocalDate, PaletteColor,
    Reminder, TargetType, WeekdayList,
};
use habits_sync::{Change, HabitField, Hlc, ReplicaState, habit_changes, key_between};

/// The tests' fixed "today": Monday 2026-11-30, weeks starting on Sunday.
pub fn clock() -> Clock {
    Clock::new(LocalDate::from_ymd(2026, 11, 30), DayOfWeek::Sunday)
}

/// Builds a [`ReplicaState`] the way a device would: one HLC tick per edit,
/// habits appended in manual order with fractional order keys.
pub struct StateBuilder {
    state: ReplicaState,
    wall_ms: i64,
    last_key: Option<String>,
}

impl Default for StateBuilder {
    fn default() -> Self {
        Self::new()
    }
}

impl StateBuilder {
    pub fn new() -> Self {
        StateBuilder {
            state: ReplicaState::new(),
            wall_ms: 1_700_000_000_000,
            last_key: None,
        }
    }

    fn tick(&mut self) -> Hlc {
        self.wall_ms += 1;
        Hlc {
            wall_ms: self.wall_ms,
            counter: 0,
            node: 7,
        }
    }

    /// Appends a habit (at the end of the manual order) and its entries.
    pub fn habit(&mut self, habit: &Habit, entries: &EntryList) -> &mut Self {
        let hlc = self.tick();
        let key = key_between(self.last_key.as_deref(), None)
            .expect("appending after the last key always has room");
        let mut changes = habit_changes(None, habit, hlc);
        changes.push(Change::Habit {
            habit: habit.uuid.clone(),
            field: HabitField::OrderKey(key.clone()),
            hlc,
        });
        self.last_key = Some(key);
        let hlc = self.tick();
        for e in entries.get_known() {
            changes.push(Change::EntryValue {
                habit: habit.uuid.clone(),
                day: e.date,
                value: e.value,
                hlc,
            });
            if !e.notes.is_empty() {
                changes.push(Change::EntryNotes {
                    habit: habit.uuid.clone(),
                    day: e.date,
                    notes: e.notes.clone(),
                    hlc,
                });
            }
        }
        self.apply(&changes);
        self
    }

    /// Applies changes the way the server does: each must pass
    /// `Change::validate`, so the fixtures are data a device could sync.
    fn apply(&mut self, changes: &[Change]) {
        for c in changes {
            c.validate(self.wall_ms)
                .unwrap_or_else(|e| panic!("invalid fixture change {c:?}: {e:?}"));
        }
        self.state.apply_all(changes);
    }

    pub fn fixture(&mut self, f: &FixtureHabit) -> &mut Self {
        self.habit(&f.habit, &f.original_entries)
    }

    /// Tombstones a habit.
    pub fn delete(&mut self, uuid: &str) -> &mut Self {
        let hlc = self.tick();
        self.apply(&[Change::Habit {
            habit: uuid.to_owned(),
            field: HabitField::Deleted(true),
            hlc,
        }]);
        self
    }

    pub fn build(&mut self) -> ReplicaState {
        self.state.clone()
    }
}

/// The router tests' data: alice and bob, with upstream's fixture habits.
pub struct Fixture {
    pub data: MemoryData,
    /// Upstream `createLongHabit` (yes/no, 3 times per week).
    pub yes_no: String,
    /// Upstream `createShortHabit` (yes/no, 2 times in 3 days, notes).
    pub short: String,
    /// Upstream `createNumericalHabit` (AT_LEAST 2 miles).
    pub at_least: String,
    /// AT_MOST 1 can a day.
    pub at_most: String,
    pub archived: String,
    pub deleted: String,
    /// bob's upstream `createLongNumericalHabit`.
    pub walk: String,
}

pub fn fixture() -> Fixture {
    let clock = clock();
    let today = clock.today;
    let mut fx = HabitFixtures::new(clock);

    let mut read = fx.create_empty_habit_with("Read", PaletteColor(11), 0, "");
    read.habit.question = "Did you read today?".to_owned();
    for d in [0, 1, 2, 4, 5, 9] {
        read.original_entries
            .add(Entry::new(today.minus(d), Entry::YES_MANUAL));
    }
    read.original_entries
        .add(Entry::new(today.minus(3), Entry::SKIP));
    read.original_entries
        .add(Entry::new(today.minus(6), Entry::NO));

    let mut meditate = fx.create_long_habit();
    meditate.habit.category = "Mind".to_owned();
    meditate.habit.description = "Ten minutes, eyes closed.\nNo apps.".to_owned();
    meditate.habit.reminder = Some(Reminder {
        hour: 7,
        minute: 30,
        days: WeekdayList::EVERY_DAY,
    });
    meditate.original_entries.add(Entry::with_notes(
        today.minus(1),
        Entry::YES_MANUAL,
        "Felt <calm> & rested",
    ));

    let mut wake = fx.create_short_habit();
    wake.habit.category = "Mind".to_owned();

    let mut floss = fx.create_empty_habit_with("Floss", PaletteColor(13), 0, "Mind");
    floss.habit.archived = true;
    floss
        .original_entries
        .add(Entry::new(today.minus(40), Entry::YES_MANUAL));

    let mut ghost = fx.create_empty_habit_with("Ghost", PaletteColor(0), 0, "");
    ghost
        .original_entries
        .add(Entry::new(today, Entry::YES_MANUAL));

    let mut run = fx.create_numerical_habit();
    run.habit.category = "Fitness".to_owned();
    run.original_entries
        .add(Entry::with_notes(today.minus(2), Entry::SKIP, "Rain"));

    let mut soda = fx.create_empty_numerical_habit(TargetType::AtMost);
    soda.habit.name = "Soda".to_owned();
    soda.habit.question = "How many cans of soda today?".to_owned();
    soda.habit.unit = "cans".to_owned();
    soda.habit.target_value = 1.0;
    soda.habit.color = PaletteColor(16);
    soda.habit.category = "Fitness".to_owned();
    for (d, v) in [
        (0, 0),
        (1, 2000),
        (2, 1000),
        (3, 500),
        (5, 3000),
        (8, 0),
        (12, 1000),
    ] {
        soda.original_entries.add(Entry::new(today.minus(d), v));
    }

    let mut alice = StateBuilder::new();
    for f in [&read, &meditate, &wake, &floss, &ghost, &run, &soda] {
        alice.fixture(f);
    }
    alice.delete(&ghost.habit.uuid);

    let walk = fx.create_long_numerical_habit(today);
    let mut journal = fx.create_empty_habit_with("Journal", PaletteColor(5), 0, "");
    for d in (0..30).step_by(2) {
        journal
            .original_entries
            .add(Entry::new(today.minus(d), Entry::YES_MANUAL));
    }
    let stretch = fx.create_empty_habit_with("Stretch", PaletteColor(7), 0, "");
    let mut bob = StateBuilder::new();
    for f in [&walk, &journal, &stretch] {
        bob.fixture(f);
    }

    Fixture {
        data: MemoryData::new()
            .with_user(1, "alice", alice.build())
            .with_user(2, "bob", bob.build()),
        yes_no: meditate.habit.uuid.clone(),
        short: wake.habit.uuid.clone(),
        at_least: run.habit.uuid.clone(),
        at_most: soda.habit.uuid.clone(),
        archived: floss.habit.uuid.clone(),
        deleted: ghost.habit.uuid.clone(),
        walk: walk.habit.uuid.clone(),
    }
}

// ------------------------------------------------------------------- demo

/// SplitMix64: a tiny deterministic generator for the demo histories.
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Rng(seed)
    }

    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    /// Uniform in `[0, 1)`.
    pub fn unit(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 / (1u64 << 53) as f64
    }

    pub fn chance(&mut self, p: f64) -> bool {
        self.unit() < p
    }

    pub fn range(&mut self, lo: f64, hi: f64) -> f64 {
        lo + (hi - lo) * self.unit()
    }
}

const NOTES: [&str; 10] = [
    "Felt great",
    "Late start",
    "With a friend",
    "Short one today",
    "Travelling",
    "Tired but did it",
    "Rainy morning",
    "New personal best",
    "Busy day at work",
    "Back on track",
];

struct DemoHabit {
    habit: Habit,
    /// Probability of a yes / a value on day `age` (days before today) and weekday.
    rate: fn(i32, DayOfWeek) -> f64,
    /// Numerical amount range (×1 in the unit), or `None` for yes/no.
    amount: Option<(f64, f64)>,
    /// Days of history.
    days: i32,
    /// Stop logging this many days ago (archived habits).
    stopped: i32,
}

#[allow(clippy::too_many_arguments)]
fn habit(
    uuid: &str,
    name: &str,
    question: &str,
    color: i32,
    category: &str,
    frequency: Frequency,
    reminder: Option<(i32, i32)>,
) -> Habit {
    let mut h = Habit::new(uuid);
    h.name = name.to_owned();
    h.question = question.to_owned();
    h.color = PaletteColor(color);
    h.category = category.to_owned();
    h.frequency = frequency;
    h.reminder = reminder.map(|(hour, minute)| Reminder {
        hour,
        minute,
        days: WeekdayList::EVERY_DAY,
    });
    h
}

fn numerical(mut h: Habit, unit: &str, target: f64, target_type: TargetType) -> Habit {
    h.habit_type = HabitType::Numerical;
    h.unit = unit.to_owned();
    h.target_value = target;
    h.target_type = target_type;
    h
}

fn weekend(d: DayOfWeek) -> bool {
    matches!(d, DayOfWeek::Saturday | DayOfWeek::Sunday)
}

fn generate(d: &DemoHabit, today: LocalDate, rng: &mut Rng) -> EntryList {
    let mut list = EntryList::new();
    // A week-long break (skips) about four months ago, like a holiday.
    let holiday = 118..125;
    for age in (d.stopped..d.days).rev() {
        let date = today.minus(age);
        let wd = date.day_of_week();
        let note = if rng.chance(0.035) {
            NOTES[(rng.next_u64() % NOTES.len() as u64) as usize]
        } else {
            ""
        };
        let value = if holiday.contains(&age) && d.amount.is_none() {
            if rng.chance(0.7) {
                Entry::SKIP
            } else {
                continue;
            }
        } else if let Some((lo, hi)) = d.amount {
            if !rng.chance((d.rate)(age, wd)) {
                if rng.chance(0.3) {
                    0
                } else {
                    continue;
                }
            } else {
                (rng.range(lo, hi) * 1000.0).round() as i32
            }
        } else if rng.chance((d.rate)(age, wd)) {
            Entry::YES_MANUAL
        } else if rng.chance(0.35) {
            Entry::NO
        } else {
            continue;
        };
        list.add(Entry::with_notes(date, value, note));
    }
    list
}

/// Two users with about a year of realistic history each, relative to
/// `today`. Deterministic for a given `today`.
pub fn demo_data(today: LocalDate) -> MemoryData {
    let idan = vec![
        DemoHabit {
            habit: habit(
                "d0000000000000000000000000000001",
                "Wake up early",
                "Did you wake up before 7am?",
                11,
                "",
                Frequency::DAILY,
                Some((6, 45)),
            ),
            rate: |_, wd| if weekend(wd) { 0.35 } else { 0.8 },
            amount: None,
            days: 380,
            stopped: 0,
        },
        DemoHabit {
            habit: {
                let mut h = habit(
                    "d0000000000000000000000000000002",
                    "Meditate",
                    "Did you meditate for at least 10 minutes today?",
                    15,
                    "",
                    Frequency::DAILY,
                    Some((7, 30)),
                );
                h.description = "Ten minutes after coffee. Headspace or silent.".to_owned();
                h
            },
            rate: |age, _| 0.88 - f64::from(age) / 365.0 * 0.45,
            amount: None,
            days: 370,
            stopped: 0,
        },
        DemoHabit {
            habit: numerical(
                habit(
                    "d0000000000000000000000000000003",
                    "Run",
                    "How many km did you run?",
                    1,
                    "",
                    Frequency::new(1, 7),
                    None,
                ),
                "km",
                15.0,
                TargetType::AtLeast,
            ),
            rate: |_, wd| match wd {
                DayOfWeek::Tuesday | DayOfWeek::Thursday | DayOfWeek::Sunday => 0.8,
                _ => 0.08,
            },
            amount: Some((3.0, 9.5)),
            days: 300,
            stopped: 0,
        },
        DemoHabit {
            habit: numerical(
                habit(
                    "d0000000000000000000000000000004",
                    "Drink water",
                    "How many glasses of water?",
                    9,
                    "Health",
                    Frequency::DAILY,
                    None,
                ),
                "glasses",
                8.0,
                TargetType::AtLeast,
            ),
            rate: |_, _| 0.9,
            amount: Some((4.0, 11.0)),
            days: 200,
            stopped: 0,
        },
        DemoHabit {
            habit: numerical(
                habit(
                    "d0000000000000000000000000000005",
                    "Coffee",
                    "How many cups of coffee?",
                    16,
                    "Health",
                    Frequency::DAILY,
                    None,
                ),
                "cups",
                2.0,
                TargetType::AtMost,
            ),
            rate: |_, _| 0.85,
            amount: Some((0.0, 3.6)),
            days: 240,
            stopped: 0,
        },
        DemoHabit {
            habit: numerical(
                habit(
                    "d0000000000000000000000000000006",
                    "Read books",
                    "How many pages did you read?",
                    2,
                    "Learning",
                    Frequency::DAILY,
                    Some((21, 30)),
                ),
                "pages",
                20.0,
                TargetType::AtLeast,
            ),
            rate: |_, wd| if weekend(wd) { 0.9 } else { 0.6 },
            amount: Some((8.0, 60.0)),
            days: 365,
            stopped: 0,
        },
        DemoHabit {
            habit: habit(
                "d0000000000000000000000000000007",
                "Learn French",
                "Did you practise French today?",
                3,
                "Learning",
                Frequency::new(5, 7),
                Some((19, 0)),
            ),
            rate: |_, wd| if weekend(wd) { 0.4 } else { 0.78 },
            amount: None,
            days: 330,
            stopped: 0,
        },
        DemoHabit {
            habit: {
                let mut h = habit(
                    "d0000000000000000000000000000008",
                    "Practice guitar",
                    "Did you practise guitar?",
                    13,
                    "Learning",
                    Frequency::new(3, 7),
                    None,
                );
                h.archived = true;
                h
            },
            rate: |_, _| 0.45,
            amount: None,
            days: 360,
            stopped: 120,
        },
    ];
    let mia = vec![
        DemoHabit {
            habit: habit(
                "e0000000000000000000000000000001",
                "Yoga",
                "Did you do yoga today?",
                14,
                "",
                Frequency::new(3, 7),
                Some((18, 0)),
            ),
            rate: |_, wd| match wd {
                DayOfWeek::Monday | DayOfWeek::Wednesday | DayOfWeek::Saturday => 0.85,
                _ => 0.12,
            },
            amount: None,
            days: 365,
            stopped: 0,
        },
        DemoHabit {
            habit: habit(
                "e0000000000000000000000000000002",
                "Journal",
                "Did you write in your journal?",
                5,
                "",
                Frequency::DAILY,
                Some((22, 15)),
            ),
            rate: |age, _| if age < 90 { 0.85 } else { 0.55 },
            amount: None,
            days: 365,
            stopped: 0,
        },
        DemoHabit {
            habit: numerical(
                habit(
                    "e0000000000000000000000000000003",
                    "Steps",
                    "How many steps today?",
                    7,
                    "",
                    Frequency::DAILY,
                    None,
                ),
                "steps",
                8000.0,
                TargetType::AtLeast,
            ),
            rate: |_, _| 0.97,
            amount: Some((3500.0, 14000.0)),
            days: 365,
            stopped: 0,
        },
        DemoHabit {
            habit: habit(
                "e0000000000000000000000000000004",
                "Water plants",
                "Did you water the plants?",
                8,
                "Home",
                Frequency::new(1, 3),
                None,
            ),
            rate: |age, _| if age % 3 == 0 { 0.9 } else { 0.1 },
            amount: None,
            days: 280,
            stopped: 0,
        },
        DemoHabit {
            habit: habit(
                "e0000000000000000000000000000005",
                "Call mom",
                "Did you call mom this week?",
                12,
                "Home",
                Frequency::WEEKLY,
                Some((17, 0)),
            ),
            rate: |_, wd| if wd == DayOfWeek::Sunday { 0.85 } else { 0.03 },
            amount: None,
            days: 365,
            stopped: 0,
        },
        DemoHabit {
            habit: habit(
                "e0000000000000000000000000000006",
                "No phone in bed",
                "Did you keep the phone out of bed?",
                0,
                "Mind",
                Frequency::DAILY,
                None,
            ),
            rate: |age, _| 0.4 + 0.5 * (1.0 - f64::from(age) / 365.0),
            amount: None,
            days: 250,
            stopped: 0,
        },
        DemoHabit {
            habit: {
                let mut h = habit(
                    "e0000000000000000000000000000007",
                    "Duolingo",
                    "Did you do a lesson?",
                    6,
                    "Mind",
                    Frequency::DAILY,
                    None,
                );
                h.archived = true;
                h
            },
            rate: |_, _| 0.7,
            amount: None,
            days: 300,
            stopped: 150,
        },
    ];

    let mut rng = Rng::new(0x5eed_0000 + today.0 as u64);
    let mut build = |habits: Vec<DemoHabit>| {
        let mut b = StateBuilder::new();
        for d in &habits {
            let entries = generate(d, today, &mut rng);
            b.habit(&d.habit, &entries);
        }
        b.build()
    };
    let idan = build(idan);
    let mia = build(mia);
    MemoryData::new()
        .with_user(1, "idan", idan)
        .with_user(2, "mia", mia)
}
