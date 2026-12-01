//! Port of `uhabits-core/src/commonTest/.../ui/screens/habits/list/ListHabitsPresenterTest.kt`.
//!
//! Upstream rows carry the list-assigned id (insertion index); here rows
//! carry the uuid, and `id` maps the upstream id to it. The theme is not
//! part of the domain state.

use habits_domain::list::{HabitCardState, HabitMatcher, ListHabitsState, Order, build_list_state};
use habits_domain::testing::{FixtureHabit, HabitFixtures};
use habits_domain::{Entry, PaletteColor};

const CHECKMARK_COUNT: i32 = 3;

struct Opts {
    category: &'static str,
    archived: bool,
    numerical: bool,
    completed_offsets: &'static [i32],
}

const DEFAULT: Opts = Opts {
    category: "",
    archived: false,
    numerical: false,
    completed_offsets: &[],
};

fn add_habit(
    fixtures: &mut HabitFixtures,
    habit_list: &mut Vec<FixtureHabit>,
    name: &str,
    color: PaletteColor,
    position: i32,
    opts: Opts,
) {
    let mut habit = if opts.numerical {
        fixtures.create_numerical_habit()
    } else {
        fixtures.create_empty_habit()
    };
    habit.habit.name = name.to_owned();
    habit.habit.color = color;
    habit.habit.position = position;
    habit.habit.category = opts.category.to_owned();
    habit.habit.archived = opts.archived;
    let today = fixtures.clock.today;
    for &offset in opts.completed_offsets {
        habit
            .original_entries
            .add(Entry::new(today.minus(offset), Entry::YES_MANUAL));
    }
    habit.recompute();
    habit_list.push(habit);
}

#[allow(clippy::too_many_arguments)]
fn card(
    uuid: &str,
    name: &str,
    color: PaletteColor,
    unit: &str,
    is_numerical: bool,
    score: f64,
    checkmarks: [i32; 3],
    completed: [bool; 3],
    category: &str,
) -> HabitCardState {
    HabitCardState {
        uuid: uuid.to_owned(),
        name: name.to_owned(),
        color,
        unit: unit.to_owned(),
        is_numerical,
        archived: false,
        score,
        checkmarks: checkmarks.to_vec(),
        completed: completed.to_vec(),
        notes: vec![String::new(); 3],
        category: category.to_owned(),
    }
}

#[test]
fn test_build_state() {
    let mut fixtures = HabitFixtures::default();
    let mut habit_list = Vec::new();
    let (f, l) = (&mut fixtures, &mut habit_list);
    let done = |offsets: &'static [i32]| Opts {
        completed_offsets: offsets,
        ..DEFAULT
    };
    let in_category = |category: &'static str| Opts {
        category,
        ..DEFAULT
    };
    let archived = Opts {
        archived: true,
        ..DEFAULT
    };
    let numerical = Opts {
        numerical: true,
        ..DEFAULT
    };
    add_habit(f, l, "Beta", PaletteColor(1), 0, done(&[0]));
    add_habit(f, l, "Alpha", PaletteColor(1), 1, done(&[1]));
    add_habit(f, l, "Gamma", PaletteColor(0), 2, done(&[0]));
    add_habit(f, l, "Delta", PaletteColor(0), 3, archived);
    add_habit(f, l, "Yoga", PaletteColor(2), 4, numerical);
    add_habit(f, l, "Zeta", PaletteColor(2), 5, DEFAULT);
    add_habit(f, l, "Reading", PaletteColor(3), 6, in_category("Books"));
    add_habit(f, l, "Meditation", PaletteColor(4), 7, in_category("Mind"));
    let id = |i: usize| habit_list[i].habit.uuid.clone();

    let state = build_list_state(
        &habit_list,
        Some(&HabitMatcher {
            search_query: "a".to_owned(),
            ..Default::default()
        }),
        Order::ByColorAsc,
        Order::ByNameAsc,
        CHECKMARK_COUNT,
        fixtures.clock.today,
    );

    let expected = ListHabitsState {
        items: vec![
            card(
                &id(2),
                "Gamma",
                PaletteColor(0),
                "",
                false,
                0.05192248566082858,
                [2, -1, -1],
                [true, false, false],
                "",
            ),
            card(
                &id(1),
                "Alpha",
                PaletteColor(1),
                "",
                false,
                0.04922654114362963,
                [-1, 2, -1],
                [false, true, false],
                "",
            ),
            card(
                &id(0),
                "Beta",
                PaletteColor(1),
                "",
                false,
                0.05192248566082858,
                [2, -1, -1],
                [true, false, false],
                "",
            ),
            card(
                &id(4),
                "Yoga",
                PaletteColor(2),
                "miles",
                true,
                0.06464757443715247,
                [100, 200, -1],
                [false, false, false],
                "",
            ),
            card(
                &id(5),
                "Zeta",
                PaletteColor(2),
                "",
                false,
                0.0,
                [-1, -1, -1],
                [false, false, false],
                "",
            ),
            card(
                &id(6),
                "Reading",
                PaletteColor(3),
                "",
                false,
                0.0,
                [-1, -1, -1],
                [false, false, false],
                "Books",
            ),
            card(
                &id(7),
                "Meditation",
                PaletteColor(4),
                "",
                false,
                0.0,
                [-1, -1, -1],
                [false, false, false],
                "Mind",
            ),
        ],
        has_habits: true,
        primary_order: Order::ByColorAsc,
        secondary_order: Order::ByNameAsc,
        is_sortable: false,
        checkmark_count: CHECKMARK_COUNT,
    };

    assert_eq!(expected, state);
}
