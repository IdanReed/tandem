//! The T5 visual-parity dataset (`fixtures/parity/`): one Loop `.db` that
//! both upstream and our app are loaded with before being screenshotted,
//! plus `dataset.json`, which records the device clock the screenshots
//! assume and the habit ids the capture scripts navigate by.
//!
//! Everything is deterministic: fixed dates relative to [`TODAY`], and a
//! seeded PRNG for the long histories. `cargo run -p habits-parity-data`
//! rewrites the fixtures; the `fixture_is_current` test fails when the
//! committed files drift from this code.

use std::fs;
use std::io;
use std::path::Path;

use habits_domain::testing::{
    FixtureHabit, HabitFixtures, LONG_NUMERICAL_TIMES, LONG_NUMERICAL_VALUES,
};
use habits_domain::{
    Clock, DayOfWeek, Entry, EntryList, Frequency, Habit, HabitType, LocalDate, PaletteColor,
    Reminder, TargetType, WeekdayList,
};
use serde::{Deserialize, Serialize};

/// The device date every screenshot is taken on (a Wednesday).
pub const TODAY: (i32, i32, i32) = (2026, 11, 25);
/// Device wall-clock time during capture: midday, far from any day change.
pub const DEVICE_TIME: &str = "12:00:00";
/// Device time zone (no DST, so the date maths is plain).
pub const TIMEZONE: &str = "UTC";
/// Device locale. Upstream derives the first weekday from it (Sunday).
pub const LOCALE: &str = "en-US";
pub const FIRST_WEEKDAY: DayOfWeek = DayOfWeek::Sunday;

/// File names inside the fixture directory.
pub const DB_FILE: &str = "parity.db";
pub const MANIFEST_FILE: &str = "dataset.json";

pub fn today() -> LocalDate {
    LocalDate::from_ymd(TODAY.0, TODAY.1, TODAY.2)
}

pub fn clock() -> Clock {
    Clock::new(today(), FIRST_WEEKDAY)
}

/// One habit of the dataset, with the slug screen ids use.
pub struct ParityHabit {
    pub slug: &'static str,
    /// What this habit is in the dataset for (copied into `dataset.json`).
    pub covers: &'static str,
    pub fixture: FixtureHabit,
}

/// xorshift64*: tiny, seeded, stable across platforms and Rust versions.
struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }

    /// Uniform in `0..n`.
    fn below(&mut self, n: u32) -> u32 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        let x = self.0.wrapping_mul(0x2545_F491_4F6C_DD1D);
        ((x >> 32) % u64::from(n)) as u32
    }
}

fn weekdays(days: &[DayOfWeek]) -> WeekdayList {
    let mut list = [false; 7];
    for d in days {
        // Index 0 is Saturday (upstream's bitmask quirk).
        list[((d.days_since_sunday() + 1) % 7) as usize] = true;
    }
    WeekdayList(list)
}

/// Stored value of a numerical amount (upstream stores ×1000).
fn amount(x: f64) -> i32 {
    (x * 1000.0).round() as i32
}

fn set(h: &mut FixtureHabit, day: i32, value: i32) {
    let date = h.clock.today.minus(day);
    h.original_entries.add(Entry::new(date, value));
}

fn note(h: &mut FixtureHabit, day: i32, value: i32, notes: &str) {
    let date = h.clock.today.minus(day);
    h.original_entries
        .add(Entry::with_notes(date, value, notes));
}

fn place(mut h: FixtureHabit, position: i32, category: &str) -> FixtureHabit {
    h.habit.position = position;
    h.habit.category = category.to_owned();
    h.recompute();
    h
}

/// Yes/no, daily, 420 days: YES/NO/SKIP mix, a two-week gap, notes,
/// a reminder and a description.
fn wake_up_early(fx: &mut HabitFixtures) -> FixtureHabit {
    let mut h = fx.create_empty_habit_with("Wake up early", PaletteColor(3), 0, "");
    h.habit.question = "Did you wake up before 6:30?".to_owned();
    h.habit.description = "Lights out by 22:30.\nNo phone in the bedroom.".to_owned();
    h.habit.reminder = Some(Reminder {
        hour: 6,
        minute: 15,
        days: WeekdayList::EVERY_DAY,
    });
    let mut rng = Rng::new(1);
    for day in 8..=420 {
        let r = rng.below(100);
        if (150..=163).contains(&day) {
            continue; // vacation: nothing recorded
        }
        match r {
            0..72 => set(&mut h, day, Entry::YES_MANUAL),
            72..80 => set(&mut h, day, Entry::NO),
            80..83 => set(&mut h, day, Entry::SKIP),
            _ => {}
        }
    }
    note(&mut h, 40, Entry::YES_MANUAL, "Sunrise hike");
    // The last week is fixed so the list's day columns are hand-checkable.
    set(&mut h, 0, Entry::YES_MANUAL);
    set(&mut h, 1, Entry::YES_MANUAL);
    set(&mut h, 2, Entry::SKIP);
    note(&mut h, 3, Entry::NO, "Late flight home");
    set(&mut h, 4, Entry::YES_MANUAL);
    set(&mut h, 5, Entry::YES_MANUAL);
    set(&mut h, 6, Entry::YES_MANUAL);
    set(&mut h, 7, Entry::YES_MANUAL);
    place(h, 0, "")
}

/// Upstream's `createLongHabit` fixture as is: 3 times per week, 121 days.
fn meditate(fx: &mut HabitFixtures) -> FixtureHabit {
    let mut h = fx.create_long_habit();
    h.habit.color = PaletteColor(13);
    note(&mut h, 1, Entry::YES_MANUAL, "10 minutes, guided");
    place(h, 1, "")
}

/// Yes/no, daily, never entered, no description.
fn read_books(fx: &mut HabitFixtures) -> FixtureHabit {
    let mut h = fx.create_empty_habit_with("Read books", PaletteColor(11), 0, "");
    h.habit.question = "Did you read today?".to_owned();
    place(h, 2, "")
}

/// Numerical AT_MOST, daily, 60 days including zero entries and gaps.
fn coffee(fx: &mut HabitFixtures) -> FixtureHabit {
    let mut h = fx.create_empty_numerical_habit(TargetType::AtMost);
    h.habit.name = "Coffee".to_owned();
    h.habit.question = "How many cups of coffee did you drink?".to_owned();
    h.habit.unit = "cups".to_owned();
    h.habit.target_value = 2.0;
    h.habit.color = PaletteColor(16);
    let mut rng = Rng::new(2);
    for day in 1..60 {
        let cups = match rng.below(20) {
            0..2 => continue, // not entered
            2..4 => 0,
            4..10 => 1,
            10..16 => 2,
            16..19 => 3,
            _ => 4,
        };
        set(&mut h, day, amount(f64::from(cups)));
    }
    note(&mut h, 5, amount(4.0), "Deadline day");
    set(&mut h, 0, amount(1.0));
    place(h, 3, "Diet")
}

/// Numerical AT_LEAST, daily, never entered.
fn drink_water(fx: &mut HabitFixtures) -> FixtureHabit {
    let mut h = fx.create_empty_numerical_habit(TargetType::AtLeast);
    h.habit.name = "Drink water".to_owned();
    h.habit.question = "How many glasses of water did you drink?".to_owned();
    h.habit.unit = "glasses".to_owned();
    h.habit.target_value = 8.0;
    h.habit.color = PaletteColor(9);
    place(h, 4, "Diet")
}

/// Numerical AT_LEAST, weekly target (1/7), runs three days a week over
/// ~200 days, a weekday reminder, a description and a note.
fn run(fx: &mut HabitFixtures) -> FixtureHabit {
    let mut h = fx.create_empty_numerical_habit(TargetType::AtLeast);
    h.habit.name = "Run".to_owned();
    h.habit.question = "How many km did you run today?".to_owned();
    h.habit.description = "Training for the spring 10K.".to_owned();
    h.habit.unit = "km".to_owned();
    h.habit.target_value = 15.0;
    h.habit.frequency = Frequency::WEEKLY;
    h.habit.color = PaletteColor(0);
    h.habit.reminder = Some(Reminder {
        hour: 7,
        minute: 0,
        days: weekdays(&[DayOfWeek::Monday, DayOfWeek::Wednesday, DayOfWeek::Friday]),
    });
    let today = h.clock.today;
    let mut rng = Rng::new(3);
    let mut skip_week = false;
    for day in 3..=200 {
        let weekday = today.minus(day).day_of_week();
        if weekday == DayOfWeek::Sunday {
            skip_week = rng.below(100) < 15;
        }
        let runs_today = matches!(
            weekday,
            DayOfWeek::Monday | DayOfWeek::Thursday | DayOfWeek::Saturday
        );
        if runs_today && !skip_week {
            let km = 3.0 + f64::from(rng.below(56)) / 10.0;
            set(&mut h, day, amount(km));
        }
    }
    // This week so far (today is a Wednesday): 5.2 km on Monday.
    note(&mut h, 2, amount(5.2), "Hill repeats");
    place(h, 5, "Fitness")
}

/// Numerical AT_LEAST, daily, 100 entries over 508 days: upstream's
/// `createLongNumericalHabit` offsets with its values scaled to steps.
fn steps(fx: &mut HabitFixtures) -> FixtureHabit {
    let mut h = fx.create_empty_numerical_habit(TargetType::AtLeast);
    h.habit.name = "Steps".to_owned();
    h.habit.question = "How many steps did you walk today?".to_owned();
    h.habit.unit = "steps".to_owned();
    h.habit.target_value = 8000.0;
    h.habit.color = PaletteColor(7);
    for (day, value) in LONG_NUMERICAL_TIMES.into_iter().zip(LONG_NUMERICAL_VALUES) {
        set(&mut h, day, amount(f64::from(value * 40)));
    }
    place(h, 6, "Fitness")
}

/// Upstream's `createShortHabit` fixture renamed: 2 times in 3 days, ten
/// days of YES/NO with notes (including quotes).
fn stretch(fx: &mut HabitFixtures) -> FixtureHabit {
    let mut h = fx.create_short_habit();
    h.habit.name = "Stretch".to_owned();
    h.habit.question = "Did you stretch for 10 minutes?".to_owned();
    h.habit.color = PaletteColor(8);
    place(h, 7, "Fitness")
}

/// Yes/no, daily, archived, with a history that ended a month ago.
fn learn_spanish(fx: &mut HabitFixtures) -> FixtureHabit {
    let mut h = fx.create_empty_habit_with("Learn Spanish", PaletteColor(14), 0, "");
    h.habit.question = "Did you practice Spanish?".to_owned();
    h.habit.description = "Paused until January.".to_owned();
    h.habit.archived = true;
    let mut rng = Rng::new(4);
    for day in 30..=150 {
        if rng.below(100) < 60 {
            set(&mut h, day, Entry::YES_MANUAL);
        }
    }
    place(h, 8, "Learning")
}

/// The dataset, in database id order (ids are `1..=n`).
pub fn habits() -> Vec<ParityHabit> {
    let mut fx = HabitFixtures::new(clock());
    let h = |slug, covers, fixture| ParityHabit {
        slug,
        covers,
        fixture,
    };
    vec![
        h(
            "wake_up_early",
            "yes/no daily; 420-day history with NO, SKIP, a gap and notes; reminder; description",
            wake_up_early(&mut fx),
        ),
        h(
            "meditate",
            "yes/no 3 times per week (upstream createLongHabit); a note",
            meditate(&mut fx),
        ),
        h(
            "read_books",
            "yes/no daily; empty history; no description",
            read_books(&mut fx),
        ),
        h(
            "coffee",
            "numerical AT_MOST daily; zero entries and gaps; a note",
            coffee(&mut fx),
        ),
        h(
            "drink_water",
            "numerical AT_LEAST daily; empty history",
            drink_water(&mut fx),
        ),
        h(
            "run",
            "numerical AT_LEAST weekly (1/7); weekday reminder; description; a note",
            run(&mut fx),
        ),
        h(
            "steps",
            "numerical AT_LEAST daily; long sparse history (508 days)",
            steps(&mut fx),
        ),
        h(
            "stretch",
            "yes/no 2 times in 3 days (upstream createShortHabit); short history with notes",
            stretch(&mut fx),
        ),
        h(
            "learn_spanish",
            "yes/no daily; archived; its own category",
            learn_spanish(&mut fx),
        ),
    ]
}

/// `dataset.json`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Manifest {
    pub today: String,
    pub weekday: String,
    pub time: String,
    pub timezone: String,
    pub locale: String,
    pub first_weekday: String,
    pub db: String,
    pub habits: Vec<ManifestHabit>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ManifestHabit {
    /// Row id in `parity.db` (upstream's `content://…/habit/<id>`).
    pub id: i64,
    pub slug: String,
    pub uuid: String,
    pub name: String,
    pub kind: String,
    pub frequency: String,
    pub category: String,
    pub color: i32,
    pub archived: bool,
    pub covers: String,
    pub stored_entries: usize,
    /// As computed by habits-domain, for the hide-completed screens.
    pub completed_today: bool,
    pub entered_today: bool,
    pub score_today_pct: f64,
}

fn iso(date: LocalDate) -> String {
    let (y, m, d) = date.ymd();
    format!("{y:04}-{m:02}-{d:02}")
}

pub fn manifest(habits: &[ParityHabit]) -> Manifest {
    let clock = clock();
    Manifest {
        today: iso(clock.today),
        weekday: format!("{:?}", clock.today.day_of_week()),
        time: DEVICE_TIME.to_owned(),
        timezone: TIMEZONE.to_owned(),
        locale: LOCALE.to_owned(),
        first_weekday: format!("{FIRST_WEEKDAY:?}"),
        db: DB_FILE.to_owned(),
        habits: habits
            .iter()
            .zip(1..)
            .map(|(p, id)| {
                let habit: &Habit = &p.fixture.habit;
                let computed = &p.fixture.computed;
                let kind = match (habit.habit_type, habit.target_type) {
                    (HabitType::YesNo, _) => "yes_no",
                    (HabitType::Numerical, TargetType::AtLeast) => "numerical_at_least",
                    (HabitType::Numerical, TargetType::AtMost) => "numerical_at_most",
                };
                let score = computed.score(clock.today).value;
                ManifestHabit {
                    id,
                    slug: p.slug.to_owned(),
                    uuid: habit.uuid.clone(),
                    name: habit.name.clone(),
                    kind: kind.to_owned(),
                    frequency: format!(
                        "{}/{}",
                        habit.frequency.numerator, habit.frequency.denominator
                    ),
                    category: habit.category.clone(),
                    color: habit.color.0,
                    archived: habit.archived,
                    covers: p.covers.to_owned(),
                    stored_entries: p.fixture.original_entries.len(),
                    completed_today: computed.is_completed_today(clock),
                    entered_today: computed.is_entered_today(clock),
                    score_today_pct: (score * 1000.0).round() / 10.0,
                }
            })
            .collect(),
    }
}

/// The habit/entry pairs `export_loop_db` takes.
pub fn db_rows(habits: &[ParityHabit]) -> Vec<(Habit, EntryList)> {
    habits
        .iter()
        .map(|p| (p.fixture.habit.clone(), p.fixture.original_entries.clone()))
        .collect()
}

/// Writes `parity.db` and `dataset.json` into `dir`.
pub fn write_fixtures(dir: &Path) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    let habits = habits();
    habits_io::export_loop_db(&dir.join(DB_FILE), &db_rows(&habits)).map_err(io::Error::other)?;
    let mut json = serde_json::to_string_pretty(&manifest(&habits)).map_err(io::Error::other)?;
    json.push('\n');
    fs::write(dir.join(MANIFEST_FILE), json)
}
