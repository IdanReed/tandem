//! The M4 performance dataset (PLAN.md §9): 30 habits × 10 years of dense
//! daily entries, yes/no and numerical, every frequency form the edit screen
//! offers, some reminders, notes, categories and archived habits.
//!
//! Deterministic (a fixed SplitMix64 seed), so every run measures the same
//! data. Shared by the domain and core benches and the core's perf guard
//! (`#[path]`-included there); it depends on `habits_domain` only.

#![allow(dead_code)]

use habits_domain::{
    Entry, Frequency, Habit, HabitType, LocalDate, PaletteColor, Reminder, TargetType, WeekdayList,
};

/// Habits in the dataset.
pub const HABITS: usize = 30;
/// Years of daily entries, ending today.
pub const YEARS: i32 = 10;

/// SplitMix64.
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Rng(seed)
    }

    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Uniform in `0..n`.
    pub fn below(&mut self, n: u64) -> u64 {
        self.next_u64() % n
    }

    /// True with probability `p`.
    pub fn chance(&mut self, p: f64) -> bool {
        ((self.next_u64() >> 11) as f64 / (1u64 << 53) as f64) < p
    }
}

/// One habit's definition in the dataset.
struct Spec {
    name: &'static str,
    numerical: bool,
    num: i32,
    den: i32,
    target_type: TargetType,
    /// Numerical target per period.
    target: f64,
    unit: &'static str,
    category: &'static str,
    /// `(hour, minute, packed weekdays)`.
    reminder: Option<(i32, i32, i32)>,
    archived: bool,
}

const fn yes_no(name: &'static str, num: i32, den: i32) -> Spec {
    Spec {
        name,
        numerical: false,
        num,
        den,
        target_type: TargetType::AtLeast,
        target: 0.0,
        unit: "",
        category: "",
        reminder: None,
        archived: false,
    }
}

const fn numerical(
    name: &'static str,
    num: i32,
    den: i32,
    target_type: TargetType,
    target: f64,
    unit: &'static str,
) -> Spec {
    Spec {
        name,
        numerical: true,
        num,
        den,
        target_type,
        target,
        unit,
        category: "",
        reminder: None,
        archived: false,
    }
}

const fn reminder(mut s: Spec, hour: i32, minute: i32, days: i32) -> Spec {
    s.reminder = Some((hour, minute, days));
    s
}

const fn category(mut s: Spec, category: &'static str) -> Spec {
    s.category = category;
    s
}

const fn archived(mut s: Spec) -> Spec {
    s.archived = true;
    s
}

const EVERY_DAY: i32 = 127;
/// Monday to Friday (bit 0 is Saturday).
const WEEKDAYS: i32 = 0b111_1100;

fn specs() -> [Spec; HABITS] {
    use TargetType::{AtLeast, AtMost};
    [
        // Yes/no: every frequency form of the picker.
        reminder(yes_no("Wake up early", 1, 1), 6, 30, EVERY_DAY),
        reminder(
            category(yes_no("Meditate", 1, 1), "Health"),
            7,
            0,
            EVERY_DAY,
        ),
        category(yes_no("Floss", 1, 1), "Health"),
        reminder(yes_no("Water plants", 1, 2), 8, 0, EVERY_DAY),
        yes_no("Call parents", 1, 3),
        reminder(yes_no("Clean the kitchen", 1, 7), 19, 0, 0b100_0001),
        category(yes_no("Gym", 3, 7), "Health"),
        reminder(category(yes_no("Run", 2, 7), "Health"), 18, 15, WEEKDAYS),
        yes_no("Read a book", 5, 7),
        category(yes_no("Deep work", 6, 7), "Work"),
        reminder(category(yes_no("Inbox zero", 4, 7), "Work"), 9, 0, WEEKDAYS),
        yes_no("Board games", 2, 30),
        yes_no("Visit a museum", 1, 30),
        reminder(yes_no("Budget review", 4, 30), 20, 30, EVERY_DAY),
        yes_no("Swim", 3, 5),
        yes_no("Bake bread", 2, 10),
        yes_no("Learn a song", 1, 14),
        category(yes_no("Code review", 12, 30), "Work"),
        archived(yes_no("Old habit", 1, 1)),
        archived(category(yes_no("Retired routine", 3, 7), "Work")),
        // Numerical: daily, weekly and monthly targets, at least and at most.
        reminder(
            numerical("Steps", 1, 1, AtLeast, 8000.0, "steps"),
            21,
            0,
            EVERY_DAY,
        ),
        reminder(
            category(numerical("Water", 1, 1, AtLeast, 2.5, "L"), "Health"),
            12,
            0,
            EVERY_DAY,
        ),
        numerical("Pages read", 1, 7, AtLeast, 150.0, "pages"),
        reminder(
            numerical("Running distance", 1, 7, AtLeast, 20.0, "km"),
            17,
            30,
            WEEKDAYS,
        ),
        numerical("Coffee", 1, 1, AtMost, 2.0, "cups"),
        reminder(
            numerical("Screen time", 1, 1, AtMost, 3.0, "h"),
            22,
            0,
            EVERY_DAY,
        ),
        category(numerical("Savings", 1, 30, AtLeast, 500.0, "EUR"), "Work"),
        numerical("Takeaway", 1, 30, AtMost, 4.0, "meals"),
        // The numerical picker keeps an old numerator (PLAN §5 quirk).
        numerical("Practice", 3, 7, AtLeast, 5.0, "h"),
        reminder(
            numerical("Push-ups", 1, 1, AtLeast, 50.0, "reps"),
            7,
            45,
            0b011_1110,
        ),
    ]
}

/// The dataset's habit uuids, in manual order.
pub fn uuid(index: usize) -> String {
    format!("{:032x}", 0xda7a_0000_u64 + index as u64)
}

/// 30 habits in manual order, each with an entry on every day of the
/// [`YEARS`] years ending `today` (inclusive).
pub fn habits(today: LocalDate) -> Vec<(Habit, Vec<Entry>)> {
    let mut rng = Rng::new(0x5eed_2026_1201);
    let first = today.minus(365 * YEARS + YEARS / 4);
    specs()
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let mut habit = Habit::new(uuid(i));
            habit.name = s.name.to_owned();
            habit.question = format!("Did you {}?", s.name.to_lowercase());
            habit.description = if i % 4 == 0 {
                format!("Notes about {}", s.name)
            } else {
                String::new()
            };
            habit.category = s.category.to_owned();
            habit.color = PaletteColor((i * 7 % 20) as i32);
            habit.frequency = Frequency::new(s.num, s.den);
            habit.habit_type = if s.numerical {
                HabitType::Numerical
            } else {
                HabitType::YesNo
            };
            habit.target_type = s.target_type;
            habit.target_value = s.target;
            habit.unit = s.unit.to_owned();
            habit.archived = s.archived;
            habit.position = i as i32;
            habit.reminder = s.reminder.map(|(hour, minute, days)| Reminder {
                hour,
                minute,
                days: WeekdayList::from_packed(days),
            });
            let entries = (first.0..=today.0)
                .map(|d| entry(&mut rng, s, LocalDate(d)))
                .collect();
            (habit, entries)
        })
        .collect()
}

fn entry(rng: &mut Rng, s: &Spec, date: LocalDate) -> Entry {
    let value = if s.numerical {
        // Per-day amount around the target's daily share, ×1000.
        let daily = s.target * f64::from(s.num) / f64::from(s.den);
        match rng.below(100) {
            0..=2 => Entry::SKIP,
            3..=7 => Entry::UNKNOWN,
            _ => {
                let factor = rng.below(2000) as f64 / 1000.0;
                (daily * factor * 1000.0).round() as i32
            }
        }
    } else {
        // Done about as often as the frequency asks, some skips and blanks.
        let p_yes = (1.1 * f64::from(s.num) / f64::from(s.den)).min(0.9);
        if rng.chance(0.03) {
            Entry::SKIP
        } else if rng.chance(0.05) {
            Entry::UNKNOWN
        } else if rng.chance(p_yes) {
            Entry::YES_MANUAL
        } else {
            Entry::NO
        }
    };
    let notes = if rng.chance(0.02) {
        format!("Note for {}", date.to_csv_string())
    } else {
        String::new()
    };
    Entry::with_notes(date, value, notes)
}

/// Entries in the dataset.
pub fn entry_count(habits: &[(Habit, Vec<Entry>)]) -> usize {
    habits.iter().map(|(_, e)| e.len()).sum()
}
