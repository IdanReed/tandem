//! Port of `uhabits-core/src/commonTest/.../core/models/HabitListTest.kt`.
//!
//! Upstream's `MemoryHabitList` is a mutable, sorted container; the port
//! keeps habits in a `Vec` in list order and applies the `list` module's
//! filter, sort and reorder functions to it. Upstream identifies habits by
//! their list-assigned id (the insertion index); here that is the index into
//! `habits_array`, looked up by uuid.

use habits_domain::list::{
    self, HabitMatcher, ListHabit, Order, ReorderError, move_after, move_before, reorder,
};
use habits_domain::testing::{FixtureHabit, HabitFixtures};
use habits_domain::{LocalDate, PaletteColor, Reminder, WeekdayList};

struct T {
    fixtures: HabitFixtures,
    today: LocalDate,
    /// `habitList`, in list order.
    habit_list: Vec<FixtureHabit>,
    /// uuids of `habitsArray`, in creation order.
    habits_array: Vec<String>,
}

fn set_up() -> T {
    let mut fixtures = HabitFixtures::default();
    let today = fixtures.clock.today;
    let mut habit_list = Vec::new();
    let mut habits_array = Vec::new();
    for i in 0..=9 {
        let mut habit = fixtures.create_empty_habit();
        if i % 3 == 0 {
            habit.habit.reminder = Some(Reminder {
                hour: 8,
                minute: 30,
                days: WeekdayList::EVERY_DAY,
            });
        }
        habits_array.push(habit.habit.uuid.clone());
        habit_list.push(habit);
    }
    for i in [0, 1, 4, 7] {
        habit_list[i].habit.archived = true;
    }
    T {
        fixtures,
        today,
        habit_list,
        habits_array,
    }
}

impl T {
    /// Upstream `getFiltered(matcher)`: matching habits, resorted with the
    /// parent's (default) order.
    fn get_filtered(&self, matcher: &HabitMatcher) -> Vec<&FixtureHabit> {
        let mut view = list::filter(&self.habit_list, matcher, self.today);
        list::sort(&mut view, Order::ByPosition, Order::ByNameAsc, self.today);
        view
    }

    fn active_habits(&self) -> Vec<&FixtureHabit> {
        self.get_filtered(&HabitMatcher::default())
    }

    fn reminder_habits(&self) -> Vec<&FixtureHabit> {
        self.get_filtered(&HabitMatcher {
            is_archived_allowed: true,
            is_reminder_required: true,
            ..Default::default()
        })
    }

    fn uuid(&self, i: usize) -> String {
        self.habits_array[i].clone()
    }

    fn id_of(&self, h: &impl ListHabit) -> i32 {
        self.habits_array
            .iter()
            .position(|u| *u == h.habit().uuid)
            .expect("habit from habitsArray") as i32
    }

    fn full_order(&self) -> Vec<i32> {
        self.habit_list.iter().map(|h| self.id_of(h)).collect()
    }

    fn visible_order(&self) -> Vec<i32> {
        self.active_habits()
            .iter()
            .map(|h| self.id_of(*h))
            .collect()
    }

    fn assert_positions_renumbered(&self) {
        for (j, h) in self.habit_list.iter().enumerate() {
            assert_eq!(j as i32, h.habit.position);
        }
    }
}

#[test]
fn test_size() {
    let t = set_up();
    assert_eq!(10, t.habit_list.len());
    assert_eq!(6, t.active_habits().len());
    assert_eq!(4, t.reminder_habits().len());
}

#[test]
fn test_get_by_position() {
    let t = set_up();
    assert_eq!(t.uuid(0), t.habit_list[0].habit.uuid);
    assert_eq!(t.uuid(3), t.habit_list[3].habit.uuid);
    assert_eq!(t.uuid(9), t.habit_list[9].habit.uuid);
    assert_eq!(t.uuid(2), t.active_habits()[0].habit.uuid);
    assert_eq!(t.uuid(3), t.reminder_habits()[1].habit.uuid);
}

#[test]
fn test_ordering() {
    let mut t = set_up();
    let h1 = t
        .fixtures
        .create_empty_habit_with("A Habit", PaletteColor(2), 1, "");
    let h2 = t
        .fixtures
        .create_empty_habit_with("B Habit", PaletteColor(2), 3, "");
    let h3 = t
        .fixtures
        .create_empty_habit_with("C Habit", PaletteColor(0), 0, "");
    let h4 = t
        .fixtures
        .create_empty_habit_with("D Habit", PaletteColor(1), 2, "");
    let (u1, u2, u3, u4) = (
        h1.habit.uuid.clone(),
        h2.habit.uuid.clone(),
        h3.habit.uuid.clone(),
        h4.habit.uuid.clone(),
    );
    let today = t.today;

    // A MemoryHabitList: every add/order change resorts with the current orders.
    let mut primary = Order::ByPosition;
    let mut secondary = Order::ByNameAsc;
    let mut list: Vec<FixtureHabit> = Vec::new();
    for h in [h3, h1.clone(), h4, h2] {
        list.push(h);
        list::sort(&mut list, primary, secondary, today);
    }
    let order = |list: &Vec<FixtureHabit>| -> Vec<String> {
        list.iter().map(|h| h.habit.uuid.clone()).collect()
    };
    let resort = |list: &mut Vec<FixtureHabit>, p: Order, s: Order| list::sort(list, p, s, today);

    primary = Order::ByPosition;
    resort(&mut list, primary, secondary);
    assert_eq!(
        vec![u3.clone(), u1.clone(), u4.clone(), u2.clone()],
        order(&list)
    );
    primary = Order::ByNameDesc;
    resort(&mut list, primary, secondary);
    assert_eq!(
        vec![u4.clone(), u3.clone(), u2.clone(), u1.clone()],
        order(&list)
    );
    primary = Order::ByNameAsc;
    resort(&mut list, primary, secondary);
    assert_eq!(
        vec![u1.clone(), u2.clone(), u3.clone(), u4.clone()],
        order(&list)
    );
    primary = Order::ByNameAsc;
    resort(&mut list, primary, secondary);
    list.retain(|h| h.habit.uuid != u1);
    list.push(h1);
    resort(&mut list, primary, secondary);
    assert_eq!(u1, list[0].habit.uuid);
    primary = Order::ByColorAsc;
    resort(&mut list, primary, secondary);
    secondary = Order::ByNameAsc;
    resort(&mut list, primary, secondary);
    assert_eq!(
        vec![u3.clone(), u4.clone(), u1.clone(), u2.clone()],
        order(&list)
    );
    primary = Order::ByColorDesc;
    resort(&mut list, primary, secondary);
    secondary = Order::ByNameAsc;
    resort(&mut list, primary, secondary);
    assert_eq!(
        vec![u1.clone(), u2.clone(), u4.clone(), u3.clone()],
        order(&list)
    );
    primary = Order::ByPosition;
    resort(&mut list, primary, secondary);
    assert_eq!(vec![u3, u1, u4, u2], order(&list));
}

#[test]
fn test_reorder() {
    let mut t = set_up();
    let operations = [(5, 2), (3, 7), (4, 4), (8, 3)];
    let expected_sequence = [
        [0, 1, 5, 2, 3, 4, 6, 7, 8, 9],
        [0, 1, 5, 2, 4, 6, 7, 3, 8, 9],
        [0, 1, 5, 2, 4, 6, 7, 3, 8, 9],
        [0, 1, 5, 2, 4, 6, 7, 8, 3, 9],
    ];
    for (i, (from, to)) in operations.into_iter().enumerate() {
        let from_habit = t.uuid(from);
        let to_habit = t.uuid(to);
        reorder(&mut t.habit_list, &from_habit, &to_habit, Order::ByPosition).unwrap();
        t.assert_positions_renumbered();
        assert_eq!(expected_sequence[i].to_vec(), t.full_order());
    }
    let active = t.active_habits();
    let index_of = |uuid: &str| active.iter().position(|h| h.habit.uuid == uuid);
    assert_eq!(Some(0), index_of(&t.uuid(5)));
    assert_eq!(Some(1), index_of(&t.uuid(2)));
}

#[test]
fn test_reorder_with_invalid_arguments() {
    let mut t = set_up();
    let h1 = t.uuid(0);
    let h2 = t.fixtures.create_empty_habit().habit.uuid;
    assert_eq!(
        Err(ReorderError::NotInList),
        reorder(&mut t.habit_list, &h1, &h2, Order::ByPosition)
    );
}

#[test]
fn test_move_before_before_first() {
    let mut t = set_up();
    let (a, b) = (t.uuid(5), t.uuid(0));
    move_before(&mut t.habit_list, &a, &b, Order::ByPosition).unwrap();
    assert_eq!(vec![5, 0, 1, 2, 3, 4, 6, 7, 8, 9], t.full_order());
    t.assert_positions_renumbered();
}

#[test]
fn test_move_after_after_last() {
    let mut t = set_up();
    let (a, b) = (t.uuid(0), t.uuid(9));
    move_after(&mut t.habit_list, &a, &b, Order::ByPosition).unwrap();
    assert_eq!(vec![1, 2, 3, 4, 5, 6, 7, 8, 9, 0], t.full_order());
    t.assert_positions_renumbered();
}

#[test]
fn test_move_before_past_non_adjacent() {
    let mut t = set_up();
    let (a, b) = (t.uuid(9), t.uuid(1));
    move_before(&mut t.habit_list, &a, &b, Order::ByPosition).unwrap();
    assert_eq!(vec![0, 9, 1, 2, 3, 4, 5, 6, 7, 8], t.full_order());
}

#[test]
fn test_move_after_past_non_adjacent() {
    let mut t = set_up();
    let (a, b) = (t.uuid(0), t.uuid(7));
    move_after(&mut t.habit_list, &a, &b, Order::ByPosition).unwrap();
    assert_eq!(vec![1, 2, 3, 4, 5, 6, 7, 0, 8, 9], t.full_order());
}

#[test]
fn test_move_before_hidden_items_present() {
    let mut t = set_up();
    let (a, b) = (t.uuid(5), t.uuid(9));
    move_before(&mut t.habit_list, &a, &b, Order::ByPosition).unwrap();
    assert_eq!(vec![0, 1, 2, 3, 4, 6, 7, 8, 5, 9], t.full_order());
    assert_eq!(vec![2, 3, 6, 8, 5, 9], t.visible_order());
    let hidden: Vec<i32> = t
        .full_order()
        .into_iter()
        .filter(|i| [0, 1, 4, 7].contains(i))
        .collect();
    assert_eq!(vec![0, 1, 4, 7], hidden);
    t.assert_positions_renumbered();
}

#[test]
fn test_move_after_hidden_items_present() {
    let mut t = set_up();
    let (a, b) = (t.uuid(2), t.uuid(6));
    move_after(&mut t.habit_list, &a, &b, Order::ByPosition).unwrap();
    assert_eq!(vec![0, 1, 3, 4, 5, 6, 2, 7, 8, 9], t.full_order());
    assert_eq!(vec![3, 5, 6, 2, 8, 9], t.visible_order());
    let hidden: Vec<i32> = t
        .full_order()
        .into_iter()
        .filter(|i| [0, 1, 4, 7].contains(i))
        .collect();
    assert_eq!(vec![0, 1, 4, 7], hidden);
    t.assert_positions_renumbered();
}

#[test]
fn test_move_before_on_sorted_list() {
    let mut t = set_up();
    let primary = Order::ByScoreDesc;
    let (a, b) = (t.uuid(1), t.uuid(2));
    assert_eq!(
        Err(ReorderError::NotManualOrder),
        move_before(&mut t.habit_list, &a, &b, primary)
    );
    assert_eq!(
        Err(ReorderError::NotManualOrder),
        move_after(&mut t.habit_list, &a, &b, primary)
    );
}

#[test]
fn test_move_before_invalid_arguments() {
    let mut t = set_up();
    let unknown = t.fixtures.create_empty_habit().habit.uuid;
    let first = t.uuid(0);
    let p = Order::ByPosition;
    assert_eq!(
        Err(ReorderError::NotInList),
        move_before(&mut t.habit_list, &unknown, &first, p)
    );
    assert_eq!(
        Err(ReorderError::NotInList),
        move_before(&mut t.habit_list, &first, &unknown, p)
    );
    assert_eq!(
        Err(ReorderError::SameHabit),
        move_before(&mut t.habit_list, &first, &first, p)
    );
    assert_eq!(
        Err(ReorderError::NotInList),
        move_after(&mut t.habit_list, &first, &unknown, p)
    );
}

#[test]
fn test_get_filtered_null_matcher_matches_all() {
    let t = set_up();
    assert_eq!(10, t.get_filtered(&HabitMatcher::all()).len());
}

#[test]
fn test_reorder_on_sorted_list() {
    let mut t = set_up();
    let primary = Order::ByScoreDesc;
    let (h1, h2) = (t.uuid(1), t.uuid(2));
    assert_eq!(
        Err(ReorderError::NotManualOrder),
        reorder(&mut t.habit_list, &h1, &h2, primary)
    );
}
