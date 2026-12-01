//! Port of `core/test/HabitFixtures.kt` (enabled by the `testing` feature),
//! for tests in this and other crates.
//!
//! Upstream habits are mutable objects that carry their entries and derived
//! lists; [`FixtureHabit`] bundles the same three parts. Upstream tests run
//! with today = 2015-01-25 ([`upstream_clock`]); `getToday()` inside the
//! fixtures is the fixture set's clock.

use crate::entries::EntryList;
use crate::habit::{Clock, ComputedHabit, recompute};
use crate::list::{ListHabit, ListHabitMut};
use crate::models::{Entry, Frequency, Habit, HabitType, PaletteColor, TargetType};
use crate::time::{DayOfWeek, LocalDate};

/// The clock upstream's `BaseUnitTest` sets up: today is 2015-01-25. The first
/// weekday is Sunday (the JVM's default locale in upstream's test runs).
pub fn upstream_clock() -> Clock {
    Clock::new(LocalDate::from_ymd(2015, 1, 25), DayOfWeek::Sunday)
}

/// A habit with its original entries and computed data, like upstream's
/// `Habit` object.
#[derive(Clone, Debug, PartialEq)]
pub struct FixtureHabit {
    pub habit: Habit,
    pub original_entries: EntryList,
    pub computed: ComputedHabit,
    /// The "today" that [`FixtureHabit::recompute`] uses.
    pub clock: Clock,
}

impl FixtureHabit {
    pub fn new(habit: Habit, clock: Clock) -> Self {
        FixtureHabit {
            habit,
            original_entries: EntryList::new(),
            computed: ComputedHabit::default(),
            clock,
        }
    }

    /// Upstream `habit.recompute()`.
    pub fn recompute(&mut self) {
        self.computed = recompute(&self.habit, &self.original_entries, self.clock);
    }
}

impl ListHabit for FixtureHabit {
    fn habit(&self) -> &Habit {
        &self.habit
    }
    fn computed(&self) -> &ComputedHabit {
        &self.computed
    }
}

impl ListHabitMut for FixtureHabit {
    fn habit_mut(&mut self) -> &mut Habit {
        &mut self.habit
    }
}

const NON_DAILY_HABIT_CHECKS: [bool; 10] = [
    true, false, false, true, true, true, false, false, true, true,
];

const NON_DAILY_HABIT_NOTES: [&str; 10] = [
    "",
    "Sick",
    "Forgot to do it, really",
    "",
    "",
    "",
    "\"Vacation\"",
    "",
    "",
    "",
];

/// Upstream `HabitFixtures`. Each habit gets a fresh, deterministic uuid
/// (upstream generates random ones).
#[derive(Clone, Debug)]
pub struct HabitFixtures {
    pub clock: Clock,
    next_uuid: u64,
}

impl Default for HabitFixtures {
    fn default() -> Self {
        Self::new(upstream_clock())
    }
}

impl HabitFixtures {
    pub fn new(clock: Clock) -> Self {
        HabitFixtures {
            clock,
            next_uuid: 0,
        }
    }

    /// Upstream `modelFactory.buildHabit()`: a habit with default attributes.
    pub fn build_habit(&mut self) -> FixtureHabit {
        self.next_uuid += 1;
        let uuid = format!("{:032x}", self.next_uuid);
        FixtureHabit::new(Habit::new(uuid), self.clock)
    }

    /// Upstream `createEmptyHabit()` with its default arguments.
    pub fn create_empty_habit(&mut self) -> FixtureHabit {
        self.create_empty_habit_with("Meditate", PaletteColor(3), 0, "")
    }

    /// Upstream `createEmptyHabit(name, color, position, category)`.
    pub fn create_empty_habit_with(
        &mut self,
        name: &str,
        color: PaletteColor,
        position: i32,
        category: &str,
    ) -> FixtureHabit {
        let mut h = self.build_habit();
        h.habit.name = name.to_owned();
        h.habit.category = category.to_owned();
        h.habit.question = "Did you meditate this morning?".to_owned();
        h.habit.color = color;
        h.habit.position = position;
        h.habit.frequency = Frequency::DAILY;
        h
    }

    /// Upstream `createEmptyNumericalHabit(targetType)`.
    pub fn create_empty_numerical_habit(&mut self, target_type: TargetType) -> FixtureHabit {
        let mut h = self.build_habit();
        h.habit.habit_type = HabitType::Numerical;
        h.habit.name = "Run".to_owned();
        h.habit.question = "How many miles did you run today?".to_owned();
        h.habit.unit = "miles".to_owned();
        h.habit.target_type = target_type;
        h.habit.target_value = 2.0;
        h.habit.color = PaletteColor(1);
        h
    }

    /// Upstream `createLongHabit()`: 3 times per week, 44 checks over 121 days.
    pub fn create_long_habit(&mut self) -> FixtureHabit {
        let mut h = self.create_empty_habit();
        h.habit.frequency = Frequency::new(3, 7);
        h.habit.color = PaletteColor(4);
        let today = self.clock.today;
        let marks = [
            0, 1, 3, 5, 7, 8, 9, 10, 12, 14, 15, 17, 19, 20, 26, 27, 28, 50, 51, 52, 53, 54, 58,
            60, 63, 65, 70, 71, 72, 73, 74, 75, 80, 81, 83, 89, 90, 91, 95, 102, 103, 108, 109,
            120,
        ];
        for mark in marks {
            h.original_entries
                .add(Entry::new(today.minus(mark), Entry::YES_MANUAL));
        }
        h.recompute();
        h
    }

    /// Upstream `createNumericalHabit()`: "Run", at least 2 miles a day.
    pub fn create_numerical_habit(&mut self) -> FixtureHabit {
        let mut h = self.build_habit();
        h.habit.habit_type = HabitType::Numerical;
        h.habit.name = "Run".to_owned();
        h.habit.question = "How many miles did you run today?".to_owned();
        h.habit.unit = "miles".to_owned();
        h.habit.target_type = TargetType::AtLeast;
        h.habit.target_value = 2.0;
        h.habit.color = PaletteColor(1);
        let today = self.clock.today;
        let times = [0, 1, 3, 5, 7, 8, 9, 10];
        let values = [100, 200, 300, 400, 500, 600, 700, 800];
        for (time, value) in times.into_iter().zip(values) {
            h.original_entries.add(Entry::new(today.minus(time), value));
        }
        h.recompute();
        h
    }

    /// Upstream `createLongNumericalHabit(reference)`: "Walk", at least 100
    /// steps a day, 100 entries over 508 days ending at `reference`.
    pub fn create_long_numerical_habit(&mut self, reference: LocalDate) -> FixtureHabit {
        let mut h = self.build_habit();
        h.habit.habit_type = HabitType::Numerical;
        h.habit.name = "Walk".to_owned();
        h.habit.question = "How many steps did you walk today?".to_owned();
        h.habit.unit = "steps".to_owned();
        h.habit.target_type = TargetType::AtLeast;
        h.habit.target_value = 100.0;
        h.habit.color = PaletteColor(1);
        for (time, value) in LONG_NUMERICAL_TIMES.into_iter().zip(LONG_NUMERICAL_VALUES) {
            h.original_entries
                .add(Entry::new(reference.minus(time), value));
        }
        h.recompute();
        h
    }

    /// Upstream `createShortHabit()`: "Wake up early", 2 times in 3 days, ten
    /// days of YES_MANUAL/NO entries with notes.
    pub fn create_short_habit(&mut self) -> FixtureHabit {
        let mut h = self.build_habit();
        h.habit.name = "Wake up early".to_owned();
        h.habit.question = "Did you wake up before 6am?".to_owned();
        h.habit.frequency = Frequency::new(2, 3);
        let mut timestamp = self.clock.today;
        for (check, note) in NON_DAILY_HABIT_CHECKS
            .into_iter()
            .zip(NON_DAILY_HABIT_NOTES)
        {
            let value = if check { Entry::YES_MANUAL } else { Entry::NO };
            h.original_entries
                .add(Entry::with_notes(timestamp, value, note));
            timestamp = timestamp.minus(1);
        }
        h.recompute();
        h
    }
}

/// Day offsets of [`HabitFixtures::create_long_numerical_habit`] (also used
/// verbatim by upstream's `EntryListTest.testGroupBy*`).
pub const LONG_NUMERICAL_TIMES: [i32; 100] = [
    0, 5, 9, 15, 17, 21, 23, 27, 28, 35, 41, 45, 47, 53, 56, 62, 70, 73, 78, 83, 86, 94, 101, 106,
    113, 114, 120, 126, 130, 133, 141, 143, 148, 151, 157, 164, 166, 171, 173, 176, 179, 183, 191,
    259, 264, 268, 270, 275, 282, 284, 289, 295, 302, 306, 310, 315, 323, 325, 328, 335, 343, 349,
    351, 353, 357, 359, 360, 367, 372, 376, 380, 385, 393, 400, 404, 412, 415, 418, 422, 425, 433,
    437, 444, 449, 455, 460, 462, 465, 470, 471, 479, 481, 485, 489, 494, 495, 500, 501, 503, 507,
];

/// Values of [`HabitFixtures::create_long_numerical_habit`].
pub const LONG_NUMERICAL_VALUES: [i32; 100] = [
    230, 306, 148, 281, 134, 285, 104, 158, 325, 236, 303, 210, 118, 124, 301, 201, 156, 376, 347,
    367, 396, 134, 160, 381, 155, 354, 231, 134, 164, 354, 236, 398, 199, 221, 208, 397, 253, 276,
    214, 341, 299, 221, 353, 250, 341, 168, 374, 205, 182, 217, 297, 321, 104, 237, 294, 110, 136,
    229, 102, 271, 250, 294, 158, 319, 379, 126, 282, 155, 288, 159, 215, 247, 207, 226, 244, 158,
    371, 219, 272, 228, 350, 153, 356, 279, 394, 202, 213, 214, 112, 248, 139, 245, 165, 256, 370,
    187, 208, 231, 341, 312,
];
