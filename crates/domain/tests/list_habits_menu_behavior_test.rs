//! Port of the sort and filter cases of
//! `uhabits-core/src/commonTest/.../ui/screens/habits/list/ListHabitsMenuBehaviorTest.kt`.
//!
//! Upstream verifies calls on a mocked adapter; here the adapter's
//! `primaryOrder`/`secondaryOrder` is a [`SortOrder`] and the filter it
//! receives is the [`HabitMatcher`] the behaviour builds.

use habits_domain::list::{HabitMatcher, Order, SortOrder};

fn adapter(primary: Order) -> SortOrder {
    SortOrder {
        primary,
        ..Default::default()
    }
}

#[test]
fn test_on_sort_by_color() {
    let mut a = adapter(Order::ByPosition);
    a.sort_by_color();
    assert_eq!(Order::ByColorAsc, a.primary);
}

#[test]
fn test_on_sort_manually() {
    let mut a = SortOrder::default();
    a.sort_manually();
    assert_eq!(Order::ByPosition, a.primary);
}

#[test]
fn test_on_sort_score() {
    let mut a = adapter(Order::ByPosition);
    a.sort_by_score();
    assert_eq!(Order::ByScoreDesc, a.primary);
}

#[test]
fn test_on_sort_name() {
    let mut a = adapter(Order::ByPosition);
    a.sort_by_name();
    assert_eq!(Order::ByNameAsc, a.primary);
}

#[test]
fn test_on_sort_status() {
    let mut a = SortOrder {
        primary: Order::ByNameAsc,
        secondary: Order::ByColorDesc,
    };
    a.sort_by_status();
    assert_eq!(Order::ByStatusAsc, a.primary);
    assert_eq!(Order::ByNameAsc, a.secondary);
}

#[test]
fn test_on_sort_status_toggle() {
    let mut a = SortOrder {
        primary: Order::ByStatusAsc,
        secondary: Order::ByColorDesc,
    };
    a.sort_by_status();
    assert_eq!(Order::ByStatusDesc, a.primary);
    // `secondaryOrder` is not set.
    assert_eq!(Order::ByColorDesc, a.secondary);
}

#[test]
fn test_on_search_query_changed() {
    let matcher = HabitMatcher::for_list_screen(false, false, "yoga", false);
    assert_eq!("yoga", matcher.search_query);
}
