//! proptest strategies for realistic scenarios, and deterministic generation by
//! `(seed, index)` so `gen-corpus` and `diff` agree on case `i` of seed `S`.
//!
//! Coverage targets (see docs/oracle.md):
//! - every frequency form the upstream edit UI produces (1/1, 1/X, X/7, X/30,
//!   X/Y), legacy X/31, and numerical 1, 7, 30 (plus a numerator carried over
//!   from a yes/no edit, which the numerical picker never resets);
//! - AT_LEAST and AT_MOST, including target 0;
//! - entries mixing SKIP/YES_MANUAL/NO/UNKNOWN, numerical x1000 values incl. 0;
//! - sparse and dense histories up to about three years, occasionally a few
//!   entries after today;
//! - today near week, month and year boundaries; every first weekday.

use proptest::collection::vec;
use proptest::option;
use proptest::prelude::*;
use proptest::sample::select;
use proptest::strategy::ValueTree;
use proptest::test_runner::{Config, RngAlgorithm, TestRng, TestRunner};

use crate::dates::{days_since_2000, is_leap_year, month_length, start_of_week};
use crate::schema::{Day, Entry, Habit, HabitType, NumericalHabitType, Reminder, Scenario, value};

/// Case `index` of seed `seed`. Stable for a given proptest version (Cargo.lock).
pub fn generate(seed: u64, index: u64) -> Scenario {
    let mut bytes = [0u8; 32];
    bytes[..8].copy_from_slice(&seed.to_le_bytes());
    bytes[8..16].copy_from_slice(&index.to_le_bytes());
    bytes[16..24].copy_from_slice(b"uhabits!");
    let rng = TestRng::from_seed(RngAlgorithm::ChaCha, &bytes);
    let mut runner = TestRunner::new_with_rng(Config::default(), rng);
    scenario()
        .new_tree(&mut runner)
        .expect("the scenario strategy never rejects")
        .current()
}

/// A whole scenario: first weekday, today, and one to three habits with dense
/// positions (a permutation of 0..n, as SQLiteHabitList keeps them) and unique uuids.
pub fn scenario() -> impl Strategy<Value = Scenario> {
    (
        first_weekday_and_today(),
        prop_oneof![6 => Just(1usize), 3 => Just(2), 1 => Just(3)],
    )
        .prop_flat_map(|((first_weekday, today), n)| {
            let positions: Vec<i32> = (0..n as i32).collect();
            (
                Just(first_weekday),
                Just(today),
                vec(habit(today), n),
                Just(positions).prop_shuffle(),
                vec(any::<u128>(), n),
            )
        })
        .prop_map(|(first_weekday, today, mut habits, positions, uuids)| {
            for (i, h) in habits.iter_mut().enumerate() {
                h.position = positions[i];
                h.uuid = format!("{:030x}{:02x}", uuids[i] >> 8, i);
            }
            Scenario {
                today,
                first_weekday,
                habits,
            }
        })
}

#[derive(Debug, Clone, Copy)]
enum TodayKind {
    Any,
    MonthFirst,
    MonthSecond,
    MonthLastButOne,
    MonthLast,
    WeekFirst,
    WeekLast,
    YearFirst,
    YearLast,
    LeapDay,
}

/// (first weekday, today): today is often on a week, month or year boundary.
pub fn first_weekday_and_today() -> impl Strategy<Value = (u8, Day)> {
    let kind = prop_oneof![
        6 => Just(TodayKind::Any),
        2 => Just(TodayKind::MonthFirst),
        1 => Just(TodayKind::MonthSecond),
        1 => Just(TodayKind::MonthLastButOne),
        2 => Just(TodayKind::MonthLast),
        2 => Just(TodayKind::WeekFirst),
        2 => Just(TodayKind::WeekLast),
        1 => Just(TodayKind::YearFirst),
        1 => Just(TodayKind::YearLast),
        1 => Just(TodayKind::LeapDay),
    ];
    (1u8..=7, 2005i32..=2035, 1u32..=12, 0u32..31, kind).prop_map(
        |(first_weekday, year, month, r, kind)| {
            let len = month_length(year, month);
            let any = days_since_2000(year, month, 1 + r % len);
            let today = match kind {
                TodayKind::Any => any,
                TodayKind::MonthFirst => days_since_2000(year, month, 1),
                TodayKind::MonthSecond => days_since_2000(year, month, 2),
                TodayKind::MonthLastButOne => days_since_2000(year, month, len - 1),
                TodayKind::MonthLast => days_since_2000(year, month, len),
                TodayKind::WeekFirst => start_of_week(any, first_weekday),
                TodayKind::WeekLast => start_of_week(any, first_weekday) + 6,
                TodayKind::YearFirst => days_since_2000(year, 1, 1),
                TodayKind::YearLast => days_since_2000(year, 12, 31),
                TodayKind::LeapDay => {
                    let mut y = year;
                    while !is_leap_year(y) {
                        y += 1;
                    }
                    days_since_2000(y, 2, 29)
                }
            };
            (first_weekday, today)
        },
    )
}

const NAMES: &[&str] = &[
    "Meditate",
    "Wake up early",
    "Foo, Bar",
    "Read \"books\"",
    "Run 5km",
    "  Stretch  ",
    "日本語の習慣",
    "a/b\\c:d*e?f|g",
    "",
    "Ünïcödé ✓",
    "Drink water (2L)",
    "A very long habit name that goes on and on past the hundred character limit of the CSV directory name sanitizer",
];
const QUESTIONS: &[&str] = &[
    "",
    "Did you meditate this morning?",
    "How many km?",
    "Question, with \"quotes\"",
];
const DESCRIPTIONS: &[&str] = &["", "Some notes", "multi\nline\ndescription"];
const CATEGORIES: &[&str] = &["", "", "", "Books", "books", " Health, Wellness", "Zzz"];
const UNITS: &[&str] = &["", "km", "pages", "cups, large"];
const NOTES: &[&str] = &[
    "Sick",
    "Forgot to do it, really",
    "\"Vacation\"",
    "a,b",
    "line1\nline2",
    "tab\there",
    "ünïcödé ✓",
    "  padded  ",
    "x",
];

fn text(pool: &'static [&'static str]) -> impl Strategy<Value = String> {
    select(pool).prop_map(str::to_owned)
}

/// One habit with entries relative to `today`. Position and uuid are set by
/// [`scenario`].
pub fn habit(today: Day) -> impl Strategy<Value = Habit> {
    prop_oneof![3 => Just(HabitType::YesNo), 2 => Just(HabitType::Numerical)].prop_flat_map(
        move |habit_type| {
            (
                (
                    text(NAMES),
                    text(QUESTIONS),
                    text(DESCRIPTIONS),
                    text(CATEGORIES),
                ),
                (0i32..=19, prop::bool::weighted(0.1), reminder()),
                frequency(habit_type),
                target(habit_type),
                text(UNITS),
                entries(habit_type, today),
            )
                .prop_map(
                    move |(
                        (name, question, description, category),
                        (color, archived, reminder),
                        (freq_num, freq_den),
                        (target_type, target_value),
                        unit,
                        original_entries,
                    )| Habit {
                        id: None,
                        uuid: String::new(),
                        name,
                        question,
                        description,
                        category,
                        color,
                        habit_type,
                        freq_num,
                        freq_den,
                        target_type,
                        target_value,
                        unit: if habit_type == HabitType::Numerical {
                            unit
                        } else {
                            String::new()
                        },
                        archived,
                        position: 0,
                        reminder,
                        original_entries,
                    },
                )
        },
    )
}

fn reminder() -> impl Strategy<Value = Option<Reminder>> {
    option::weighted(
        0.3,
        (0i32..24, 0i32..60, 1i32..=127).prop_map(|(hour, minute, days)| Reminder {
            hour,
            minute,
            days,
        }),
    )
}

/// (numerator, denominator) as the upstream edit UI can produce them.
pub fn frequency(habit_type: HabitType) -> BoxedStrategy<(i32, i32)> {
    match habit_type {
        HabitType::YesNo => prop_oneof![
            3 => Just((1, 1)),
            2 => (2i32..=45).prop_map(|x| (1, x)),
            3 => (1i32..=6).prop_map(|x| (x, 7)),
            2 => (1i32..=29).prop_map(|x| (x, 30)),
            2 => (3i32..=60).prop_flat_map(|y| (2..y).prop_map(move |x| (x, y))),
            // Monthly habits from old databases use 31 (EntryList.buildIntervals handles both).
            1 => (1i32..=30).prop_map(|x| (x, 31)),
        ]
        .boxed(),
        HabitType::Numerical => prop_oneof![
            8 => select(&[1, 7, 30][..]).prop_map(|den| (1, den)),
            // The numerical picker only sets the denominator, so a numerator from an
            // earlier yes/no frequency survives.
            1 => (2i32..=6).prop_map(|x| (x, 7)),
            1 => (2i32..=29).prop_map(|x| (x, 30)),
        ]
        .boxed(),
    }
}

fn target_value() -> impl Strategy<Value = f64> {
    prop_oneof![
        2 => Just(0.0),
        3 => (1i32..=10).prop_map(f64::from),
        2 => (1i32..=400).prop_map(|x| f64::from(x) / 4.0),
        1 => (1i32..=999).prop_map(|x| f64::from(x) / 10.0),
        1 => (1000i32..=20_000).prop_map(f64::from),
    ]
}

fn target(habit_type: HabitType) -> BoxedStrategy<(NumericalHabitType, f64)> {
    let numerical = (
        prop_oneof![
            Just(NumericalHabitType::AtLeast),
            Just(NumericalHabitType::AtMost)
        ],
        target_value(),
    );
    match habit_type {
        HabitType::Numerical => numerical.boxed(),
        // Yes/no habits keep the defaults unless they were numerical before.
        HabitType::YesNo => prop_oneof![
            9 => Just((NumericalHabitType::AtLeast, 0.0)),
            1 => numerical,
        ]
        .boxed(),
    }
}

fn entry_value(habit_type: HabitType) -> BoxedStrategy<i32> {
    match habit_type {
        HabitType::YesNo => prop_oneof![
            12 => Just(value::YES_MANUAL),
            4 => Just(value::NO),
            2 => Just(value::SKIP),
            2 => Just(value::UNKNOWN),
        ]
        .boxed(),
        HabitType::Numerical => prop_oneof![
            2 => Just(0),
            4 => (1i32..=20).prop_map(|x| x * 1000),
            3 => 1i32..=100_000,
            2 => 1i32..=999,
            1 => Just(value::SKIP),
            1 => Just(value::UNKNOWN),
        ]
        .boxed(),
    }
}

fn notes() -> impl Strategy<Value = String> {
    prop_oneof![17 => Just(String::new()), 3 => text(NOTES)]
}

/// Original entries, newest first, unique days. History spans up to ~3 years
/// with densities from sparse to every day; 1 in 20 habits also has a few
/// entries after today.
pub fn entries(habit_type: HabitType, today: Day) -> impl Strategy<Value = Vec<Entry>> {
    let span = prop_oneof![
        2 => 0i32..=14,
        3 => 15i32..=120,
        2 => 121i32..=400,
        1 => 401i32..=1100,
    ];
    let density = select(&[0.03, 0.15, 0.4, 0.7, 0.95, 1.0][..]);
    let future = option::weighted(
        0.05,
        vec((1i32..=10, entry_value(habit_type), notes()), 1..=3),
    );
    (span, density, future).prop_flat_map(move |(span, density, future)| {
        let entry = (entry_value(habit_type), notes());
        // option::weighted needs p < 1; density 1.0 means every day.
        let slot = if density >= 1.0 {
            entry.prop_map(Some).boxed()
        } else {
            option::weighted(density, entry).boxed()
        };
        let past = vec(slot, span as usize + 1);
        (past, Just(future)).prop_map(move |(past, future)| {
            let mut out: Vec<Entry> = Vec::new();
            for (offset, value, notes) in future.unwrap_or_default() {
                if out.iter().all(|e| e.day != today + offset) {
                    out.push(Entry {
                        day: today + offset,
                        value,
                        notes,
                    });
                }
            }
            out.sort_by_key(|e| std::cmp::Reverse(e.day));
            for (offset, slot) in past.into_iter().enumerate() {
                if let Some((value, notes)) = slot {
                    out.push(Entry {
                        day: today - offset as Day,
                        value,
                        notes,
                    });
                }
            }
            out
        })
    })
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    #[test]
    fn generation_is_deterministic() {
        for i in 0..20 {
            assert_eq!(generate(7, i), generate(7, i));
        }
        assert_ne!(generate(7, 0), generate(8, 0));
    }

    #[test]
    fn generated_scenarios_are_well_formed() {
        let mut forms = HashSet::new();
        for i in 0..300 {
            let s = generate(1, i);
            assert!((1..=7).contains(&s.first_weekday));
            assert!(!s.habits.is_empty() && s.habits.len() <= 3);
            let mut positions: Vec<i32> = s.habits.iter().map(|h| h.position).collect();
            positions.sort_unstable();
            assert_eq!(positions, (0..s.habits.len() as i32).collect::<Vec<_>>());
            let uuids: HashSet<&str> = s.habits.iter().map(|h| h.uuid.as_str()).collect();
            assert_eq!(uuids.len(), s.habits.len());
            for h in &s.habits {
                assert!(
                    (h.freq_num >= 1 && h.freq_num < h.freq_den)
                        || (h.freq_num, h.freq_den) == (1, 1)
                );
                assert!((0..=19).contains(&h.color));
                let days: HashSet<Day> = h.original_entries.iter().map(|e| e.day).collect();
                assert_eq!(days.len(), h.original_entries.len(), "unique days");
                assert!(
                    h.original_entries.windows(2).all(|w| w[0].day > w[1].day),
                    "newest first"
                );
                assert!(
                    h.original_entries
                        .iter()
                        .all(|e| e.day >= s.today - 1100 && e.day <= s.today + 10)
                );
                if h.habit_type == HabitType::YesNo {
                    assert!(
                        h.original_entries
                            .iter()
                            .all(|e| [-1, 0, 2, 3].contains(&e.value))
                    );
                }
                forms.insert((
                    h.habit_type == HabitType::Numerical,
                    h.freq_num == 1,
                    h.freq_den,
                ));
            }
        }
        // Daily, weekly and monthly numerical habits all show up.
        for den in [1, 7, 30] {
            assert!(forms.contains(&(true, true, den)), "numerical 1/{den}");
        }
    }
}
