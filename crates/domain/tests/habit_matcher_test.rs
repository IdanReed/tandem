//! Port of `uhabits-core/src/commonTest/.../core/models/HabitMatcherTest.kt`.

use std::collections::BTreeSet;

use habits_domain::list::HabitMatcher;
use habits_domain::testing::{FixtureHabit, HabitFixtures};

fn build_habit(
    fixtures: &mut HabitFixtures,
    name: &str,
    question: &str,
    description: &str,
) -> FixtureHabit {
    let mut habit = fixtures.build_habit();
    habit.habit.name = name.to_owned();
    habit.habit.question = question.to_owned();
    habit.habit.description = description.to_owned();
    habit
}

#[test]
fn test_search() {
    let mut f = HabitFixtures::default();
    let yoga_practice = build_habit(&mut f, "Yoga practice", "", "");
    let running = build_habit(&mut f, "Running", "Did you run today?", "daily jog");
    let exercise = build_habit(&mut f, "Exercise", "Did you do yoga today?", "");
    let mediter = build_habit(&mut f, "Méditer", "", "mindfulness session");
    let stretching = build_habit(&mut f, "🧘 Stretching", "", "");
    let run10k = build_habit(&mut f, "10k Run", "", "");

    let habits = [
        &yoga_practice,
        &running,
        &exercise,
        &mediter,
        &stretching,
        &run10k,
    ];

    // Match by name
    assert_matches(&habits, "yoga", &[&yoga_practice, &exercise]);

    // Match by question only
    assert_matches(&habits, "run", &[&running, &run10k]);

    // Match by description only
    assert_matches(&habits, "jog", &[&running]);

    // Case-insensitive
    assert_matches(&habits, "YOGA", &[&yoga_practice, &exercise]);

    // Leading/trailing whitespace
    assert_matches(&habits, "  yoga  ", &[&yoga_practice, &exercise]);

    // Empty query matches all
    assert_matches(
        &habits,
        "",
        &[
            &yoga_practice,
            &running,
            &exercise,
            &mediter,
            &stretching,
            &run10k,
        ],
    );

    // Whitespace-only query matches all
    assert_matches(
        &habits,
        "   ",
        &[
            &yoga_practice,
            &running,
            &exercise,
            &mediter,
            &stretching,
            &run10k,
        ],
    );

    // Accented character
    assert_matches(&habits, "méditer", &[&mediter]);

    // Case-insensitive accented
    assert_matches(&habits, "MÉDITER", &[&mediter]);

    // Unaccented query does NOT match accented habit
    assert_matches(&habits, "mediter", &[]);

    // Emoji in habit name doesn't block text match
    assert_matches(&habits, "stretching", &[&stretching]);

    // Numbers in name
    assert_matches(&habits, "10k", &[&run10k]);

    // Single character
    assert_matches(&habits, "y", &[&yoga_practice, &running, &exercise]);

    // Query longer than all fields
    assert_matches(&habits, &"a".repeat(100), &[]);

    // No match
    assert_matches(&habits, "swimming", &[]);
}

#[track_caller]
fn assert_matches(habits: &[&FixtureHabit], query: &str, expected: &[&FixtureHabit]) {
    let matcher = HabitMatcher {
        search_query: query.to_owned(),
        ..Default::default()
    };
    let actual: BTreeSet<&str> = habits
        .iter()
        .filter(|h| matcher.matches(&h.habit, &h.computed, h.clock.today))
        .map(|h| h.habit.uuid.as_str())
        .collect();
    let expected: BTreeSet<&str> = expected.iter().map(|h| h.habit.uuid.as_str()).collect();
    assert_eq!(expected, actual, "query '{query}'");
}
