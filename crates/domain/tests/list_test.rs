//! Tests for the `list` module beyond the ported upstream cases: filters on
//! today's state, the score/status comparators, display order and the
//! score lookup used by the CSV export.

use habits_domain::list::{self, HabitMatcher, Order, SortOrder, display_order, sorted};
use habits_domain::testing::{FixtureHabit, HabitFixtures};
use habits_domain::{Entry, HabitType, PaletteColor, TargetType};

fn named(
    f: &mut HabitFixtures,
    name: &str,
    color: i32,
    position: i32,
    category: &str,
) -> FixtureHabit {
    f.create_empty_habit_with(name, PaletteColor(color), position, category)
}

#[test]
fn matcher_hides_completed_and_entered_habits() {
    let mut f = HabitFixtures::default();
    let today = f.clock.today;
    let mut done = named(&mut f, "Done", 0, 0, "");
    done.original_entries
        .add(Entry::new(today, Entry::YES_MANUAL));
    done.recompute();
    let mut failed = named(&mut f, "Failed", 0, 1, "");
    failed.original_entries.add(Entry::new(today, Entry::NO));
    failed.recompute();
    let mut empty = named(&mut f, "Empty", 0, 2, "");
    empty.recompute();
    let habits = [done, failed, empty];
    let names = |m: &HabitMatcher| -> Vec<String> {
        list::filter(&habits, m, today)
            .iter()
            .map(|h| h.habit.name.clone())
            .collect()
    };

    // "Hide completed" without question marks: hides habits completed today.
    let m = HabitMatcher::for_list_screen(false, false, "", false);
    assert!(m.is_entered_allowed && !m.is_completed_allowed);
    assert_eq!(vec!["Failed", "Empty"], names(&m));

    // With question marks: hides habits with any entry today.
    let m = HabitMatcher::for_list_screen(false, false, "", true);
    assert!(m.is_completed_allowed && !m.is_entered_allowed);
    assert_eq!(vec!["Empty"], names(&m));

    let m = HabitMatcher::for_list_screen(true, true, "", true);
    assert_eq!(HabitMatcher::all(), m);
    assert_eq!(vec!["Done", "Failed", "Empty"], names(&m));
}

#[test]
fn matcher_requires_reminder_and_hides_archived() {
    let mut f = HabitFixtures::default();
    let today = f.clock.today;
    let mut archived = named(&mut f, "Archived", 0, 0, "");
    archived.habit.archived = true;
    let mut reminded = named(&mut f, "Reminded", 0, 1, "");
    reminded.habit.reminder = Some(habits_domain::Reminder {
        hour: 8,
        minute: 0,
        days: habits_domain::WeekdayList::EVERY_DAY,
    });
    let habits = [archived, reminded];
    assert_eq!(
        1,
        list::filter(&habits, &HabitMatcher::default(), today).len()
    );
    assert_eq!(2, list::filter(&habits, &HabitMatcher::all(), today).len());
    let with_alarm = list::filter(&habits, &HabitMatcher::with_alarm(), today);
    assert_eq!(1, with_alarm.len());
    assert_eq!("Reminded", with_alarm[0].habit.name);
}

#[test]
fn score_and_status_orders_follow_upstream_comparators() {
    let mut f = HabitFixtures::default();
    let today = f.clock.today;
    let mut high = named(&mut f, "High", 0, 0, "");
    for i in 0..30 {
        high.original_entries
            .add(Entry::new(today.minus(i), Entry::YES_MANUAL));
    }
    high.recompute();
    let mut low = named(&mut f, "Low", 0, 1, "");
    low.original_entries
        .add(Entry::new(today.minus(3), Entry::YES_MANUAL));
    low.recompute();
    let mut numerical = f.create_empty_numerical_habit(TargetType::AtLeast);
    numerical.habit.name = "Numerical".to_owned();
    numerical.habit.position = 2;
    numerical.original_entries.add(Entry::new(today, 500));
    numerical.recompute();
    assert_eq!(HabitType::Numerical, numerical.habit.habit_type);
    let habits = [high, low, numerical];
    let order = |p: Order| -> Vec<&str> {
        sorted(&habits, p, Order::ByNameAsc, today)
            .iter()
            .map(|h| h.habit.name.as_str())
            .collect()
    };

    // Upstream's "scoreComparatorDesc" compares h1 to h2, so BY_SCORE_DESC
    // lists the lowest score first (the Android menu shows an up arrow).
    assert_eq!(vec!["Numerical", "Low", "High"], order(Order::ByScoreDesc));
    assert_eq!(vec!["High", "Low", "Numerical"], order(Order::ByScoreAsc));

    // BY_STATUS_DESC: completed today first, then numerical habits, then by
    // today's value (highest first).
    assert_eq!(vec!["High", "Numerical", "Low"], order(Order::ByStatusDesc));
    assert_eq!(vec!["Low", "Numerical", "High"], order(Order::ByStatusAsc));
}

#[test]
fn display_order_puts_uncategorised_first_then_categories() {
    let mut f = HabitFixtures::default();
    let today = f.clock.today;
    let habits = [
        named(&mut f, "b", 0, 0, " Work "),
        named(&mut f, "a", 0, 1, ""),
        named(&mut f, "c", 0, 2, "home"),
        named(&mut f, "d", 0, 3, "Home"),
        named(&mut f, "e", 0, 4, "   "),
    ];
    let SortOrder { primary, secondary } = SortOrder::default();
    // "" and blank first (by position), then "home"/"Home" (case-insensitive,
    // input order on ties), then "Work" (trimmed).
    assert_eq!(
        vec![1, 4, 2, 3, 0],
        display_order(&habits, primary, secondary, today)
    );
    // Within each category, by name descending.
    assert_eq!(
        vec![4, 1, 3, 2, 0],
        display_order(&habits, Order::ByNameDesc, secondary, today)
    );
}

#[test]
fn score_on_returns_zero_outside_the_computed_range() {
    let h = HabitFixtures::default().create_long_habit();
    let today = h.clock.today;
    let c = &h.computed;
    assert_eq!(c.score(today).value, c.score_on(today));
    assert!(c.score_on(today) > 0.0);
    // Scores run from the oldest computed entry to today + 30.
    assert!(c.score_on(today.plus(30)) > 0.0);
    assert_eq!(0.0, c.score_on(today.plus(31)));
    let oldest = c.computed_entries.oldest().unwrap().date;
    assert_eq!(0.0, c.score_on(oldest.minus(1)));
    assert_eq!(c.scores.last().unwrap().date, oldest);
}

#[test]
fn sort_toggles_reverse_and_demote() {
    let mut s = SortOrder::default();
    assert!(s.is_sortable());
    // The previous primary order (manual) becomes the secondary one.
    s.sort_by_name();
    assert_eq!(
        (Order::ByNameAsc, Order::ByPosition),
        (s.primary, s.secondary)
    );
    s.sort_by_name();
    assert_eq!(
        (Order::ByNameDesc, Order::ByPosition),
        (s.primary, s.secondary)
    );
    s.sort_by_color();
    assert_eq!(
        (Order::ByColorAsc, Order::ByNameDesc),
        (s.primary, s.secondary)
    );
    s.sort_by_score();
    assert_eq!(
        (Order::ByScoreDesc, Order::ByColorAsc),
        (s.primary, s.secondary)
    );
    s.sort_by_score();
    assert_eq!(
        (Order::ByScoreAsc, Order::ByColorAsc),
        (s.primary, s.secondary)
    );
    assert!(!s.is_sortable());
    s.sort_manually();
    assert_eq!(
        (Order::ByPosition, Order::ByColorAsc),
        (s.primary, s.secondary)
    );
}

#[test]
fn list_state_breaks_ties_like_upstreams_sort_cascade() {
    let mut f = HabitFixtures::default();
    let today = f.clock.today;
    // Same colour and (zero) score; manual order and name order disagree.
    let habits = [
        named(&mut f, "Zed", 1, 0, ""),
        named(&mut f, "Abe", 1, 1, ""),
        named(&mut f, "Mid", 0, 2, ""),
    ];
    let names = |items: &[FixtureHabit], p: Order, s: Order| -> Vec<String> {
        list::build_list_state(items, None, p, s, 1, today)
            .items
            .into_iter()
            .map(|i| i.name)
            .collect()
    };
    // Upstream resorts by (colour, name) before (colour, score), so the tie
    // on score keeps name order, not manual order.
    assert_eq!(
        vec!["Mid", "Abe", "Zed"],
        names(&habits, Order::ByColorAsc, Order::ByScoreDesc)
    );
    // The input order does not matter.
    let reversed = [habits[2].clone(), habits[1].clone(), habits[0].clone()];
    assert_eq!(
        vec!["Zed", "Abe", "Mid"],
        names(&reversed, Order::ByPosition, Order::ByNameAsc)
    );
}
