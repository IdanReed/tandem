//! Port of the small value types in `org.isoron.uhabits.core.models`.

use serde::{Deserialize, Serialize};

use crate::time::LocalDate;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[repr(i32)]
pub enum HabitType {
    #[default]
    YesNo = 0,
    Numerical = 1,
}

impl HabitType {
    pub fn from_i32(v: i32) -> Option<Self> {
        match v {
            0 => Some(HabitType::YesNo),
            1 => Some(HabitType::Numerical),
            _ => None,
        }
    }
}

/// Upstream `NumericalHabitType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[repr(i32)]
pub enum TargetType {
    #[default]
    AtLeast = 0,
    AtMost = 1,
}

impl TargetType {
    pub fn from_i32(v: i32) -> Option<Self> {
        match v {
            0 => Some(TargetType::AtLeast),
            1 => Some(TargetType::AtMost),
            _ => None,
        }
    }
}

/// `numerator` times per `denominator` days. Equal parts normalise to 1/1, as
/// upstream's `init` block does.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Frequency {
    pub numerator: i32,
    pub denominator: i32,
}

impl Frequency {
    pub const DAILY: Frequency = Frequency {
        numerator: 1,
        denominator: 1,
    };
    pub const THREE_TIMES_PER_WEEK: Frequency = Frequency {
        numerator: 3,
        denominator: 7,
    };
    pub const TWO_TIMES_PER_WEEK: Frequency = Frequency {
        numerator: 2,
        denominator: 7,
    };
    pub const WEEKLY: Frequency = Frequency {
        numerator: 1,
        denominator: 7,
    };

    pub fn new(numerator: i32, denominator: i32) -> Self {
        if numerator == denominator {
            Self::DAILY
        } else {
            Frequency {
                numerator,
                denominator,
            }
        }
    }

    pub fn to_f64(self) -> f64 {
        self.numerator as f64 / self.denominator as f64
    }
}

impl Default for Frequency {
    fn default() -> Self {
        Self::DAILY
    }
}

pub const PALETTE_SIZE: usize = 20;
const PALETTE_CSV: [&str; PALETTE_SIZE] = [
    "#D32F2F", "#E64A19", "#F57C00", "#FF8F00", "#F9A825", "#AFB42B", "#7CB342", "#388E3C",
    "#00897B", "#00ACC1", "#039BE5", "#1976D2", "#303F9F", "#5E35B1", "#8E24AA", "#D81B60",
    "#5D4037", "#303030", "#757575", "#aaaaaa",
];

/// Index into upstream's 20-colour palette.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct PaletteColor(pub i32);

impl PaletteColor {
    /// Upstream default for new `Habit` objects (the edit screen uses 11).
    pub const DEFAULT: PaletteColor = PaletteColor(8);

    /// Hex colour as written in `Habits.csv`. Panics on an out-of-range index,
    /// like upstream.
    pub fn to_csv_color(self) -> &'static str {
        PALETTE_CSV[self.0 as usize]
    }
}

impl Default for PaletteColor {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// Seven booleans packed into an int. **Index 0 is Saturday**, then Sunday …
/// Friday (index = `(daysSinceSunday + 1) % 7`), matching upstream.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct WeekdayList(pub [bool; 7]);

impl WeekdayList {
    pub const EVERY_DAY: WeekdayList = WeekdayList([true; 7]);

    pub fn from_packed(packed: i32) -> Self {
        WeekdayList(std::array::from_fn(|i| packed & (1 << i) != 0))
    }

    pub fn to_packed(self) -> i32 {
        self.0
            .iter()
            .enumerate()
            .fold(0, |acc, (i, &on)| if on { acc | (1 << i) } else { acc })
    }

    pub fn is_empty(self) -> bool {
        !self.0.iter().any(|&d| d)
    }

    /// Upstream `toArray()`.
    pub fn to_array(self) -> [bool; 7] {
        self.0
    }
}

impl std::fmt::Display for WeekdayList {
    /// Upstream `toString()`: `{weekdays: [false,true,…]}`.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let days: Vec<&str> = self
            .0
            .iter()
            .map(|&d| if d { "true" } else { "false" })
            .collect();
        write!(f, "{{weekdays: [{}]}}", days.join(","))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Reminder {
    pub hour: i32,
    pub minute: i32,
    pub days: WeekdayList,
}

/// Habit definition: the persisted fields of upstream `Habit`, without its
/// derived lists (see [`crate::habit::ComputedHabit`]).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Habit {
    /// Stable identity across devices and in Loop `.db` files (32 hex chars upstream).
    pub uuid: String,
    pub name: String,
    pub question: String,
    /// Shown as "Notes" in the UI.
    pub description: String,
    /// `""` means uncategorised.
    pub category: String,
    pub color: PaletteColor,
    pub frequency: Frequency,
    pub habit_type: HabitType,
    pub target_type: TargetType,
    pub target_value: f64,
    pub unit: String,
    pub archived: bool,
    pub position: i32,
    pub reminder: Option<Reminder>,
}

impl Habit {
    pub fn new(uuid: impl Into<String>) -> Self {
        Habit {
            uuid: uuid.into(),
            name: String::new(),
            question: String::new(),
            description: String::new(),
            category: String::new(),
            color: PaletteColor::DEFAULT,
            frequency: Frequency::DAILY,
            habit_type: HabitType::YesNo,
            target_type: TargetType::AtLeast,
            target_value: 0.0,
            unit: String::new(),
            archived: false,
            position: 0,
            reminder: None,
        }
    }

    pub fn is_numerical(&self) -> bool {
        self.habit_type == HabitType::Numerical
    }

    pub fn has_reminder(&self) -> bool {
        self.reminder.is_some()
    }

    /// Upstream `copyFrom`: every persisted attribute, including the uuid.
    /// (Upstream's local row `id` is not part of this model.)
    pub fn copy_from(&mut self, other: &Habit) {
        self.clone_from(other);
    }
}

/// One day's value for a habit. For numerical habits `value` is the amount
/// ×1000; otherwise one of the `Entry::*` constants.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Entry {
    pub date: LocalDate,
    pub value: i32,
    pub notes: String,
    /// Only meaningful on computed entries (set by `recomputeCompletion`).
    pub completed: bool,
}

impl Entry {
    pub const SKIP: i32 = 3;
    pub const YES_MANUAL: i32 = 2;
    pub const YES_AUTO: i32 = 1;
    pub const NO: i32 = 0;
    pub const UNKNOWN: i32 = -1;

    pub fn new(date: LocalDate, value: i32) -> Self {
        Entry {
            date,
            value,
            notes: String::new(),
            completed: false,
        }
    }

    pub fn with_notes(date: LocalDate, value: i32, notes: impl Into<String>) -> Self {
        Entry {
            date,
            value,
            notes: notes.into(),
            completed: false,
        }
    }

    /// Upstream `Entry(date, value, notes, completed)`.
    pub fn full(date: LocalDate, value: i32, notes: impl Into<String>, completed: bool) -> Self {
        Entry {
            date,
            value,
            notes: notes.into(),
            completed,
        }
    }

    /// Upstream `formattedValue`.
    pub fn formatted_value(&self) -> String {
        match self.value {
            Entry::YES_MANUAL => "YES_MANUAL".to_owned(),
            Entry::YES_AUTO => "YES_AUTO".to_owned(),
            Entry::NO => "NO".to_owned(),
            Entry::SKIP => "SKIP".to_owned(),
            Entry::UNKNOWN => "UNKNOWN".to_owned(),
            v => v.to_string(),
        }
    }

    /// Upstream `Entry.nextToggleValue`.
    pub fn next_toggle_value(value: i32, skip_enabled: bool, question_marks_enabled: bool) -> i32 {
        match value {
            Entry::YES_AUTO => Entry::YES_MANUAL,
            Entry::YES_MANUAL if skip_enabled => Entry::SKIP,
            Entry::YES_MANUAL => Entry::NO,
            Entry::SKIP => Entry::NO,
            Entry::NO if question_marks_enabled => Entry::UNKNOWN,
            _ => Entry::YES_MANUAL,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn weekday_packing() {
        assert_eq!(WeekdayList::from_packed(127), WeekdayList::EVERY_DAY);
        for p in 0..128 {
            assert_eq!(WeekdayList::from_packed(p).to_packed(), p);
        }
        assert!(WeekdayList::from_packed(1).0[0]);
    }

    #[test]
    fn frequency_normalises() {
        assert_eq!(Frequency::new(7, 7), Frequency::DAILY);
        assert_eq!(Frequency::new(3, 7), Frequency::THREE_TIMES_PER_WEEK);
    }

    #[test]
    fn toggle_cycle() {
        use Entry as E;
        assert_eq!(
            E::next_toggle_value(E::YES_AUTO, false, false),
            E::YES_MANUAL
        );
        assert_eq!(E::next_toggle_value(E::YES_MANUAL, true, false), E::SKIP);
        assert_eq!(E::next_toggle_value(E::YES_MANUAL, false, false), E::NO);
        assert_eq!(E::next_toggle_value(E::SKIP, true, true), E::NO);
        assert_eq!(E::next_toggle_value(E::NO, false, true), E::UNKNOWN);
        assert_eq!(E::next_toggle_value(E::NO, false, false), E::YES_MANUAL);
        assert_eq!(
            E::next_toggle_value(E::UNKNOWN, false, false),
            E::YES_MANUAL
        );
        assert_eq!(E::next_toggle_value(42, false, false), E::YES_MANUAL);
    }
}
