//! Port of `uhabits-core/src/commonTest/.../core/models/ScoreListTest.kt`
//! (`BaseScoreListTest` and its four subclasses, one module each).

mod common;

use common::assert_close_to;
use habits_domain::LocalDate;
use habits_domain::testing::{FixtureHabit, HabitFixtures};

const E: f64 = 1e-6;

/// `BaseScoreListTest`: fixtures, the habit under test, and today.
struct Base {
    fixtures: HabitFixtures,
    habit: FixtureHabit,
    today: LocalDate,
}

impl Base {
    fn new(make: impl FnOnce(&mut HabitFixtures) -> FixtureHabit) -> Self {
        let mut fixtures = HabitFixtures::default();
        let today = fixtures.clock.today;
        let habit = make(&mut fixtures);
        Base {
            fixtures,
            habit,
            today,
        }
    }

    fn score_today(&self) -> f64 {
        self.habit.computed.score(self.today).value
    }

    fn check_score_values(&self, expected_values: &[f64]) {
        let mut current = self.today;
        for &expected_value in expected_values {
            assert_close_to(expected_value, self.habit.computed.score(current).value, E);
            current = current.minus(1);
        }
    }

    // NumericalScoreListTest helpers.

    fn add_entry(&mut self, day: i32, value: i32) {
        let date = self.today.minus(day);
        self.habit
            .original_entries
            .add(habits_domain::Entry::new(date, value));
    }

    fn add_entries(&mut self, from: i32, to: i32, value: i32) {
        for i in from..to {
            self.add_entry(i, value);
        }
        self.habit.recompute();
    }
}

mod yes_no_score_list_test {
    use super::*;
    use habits_domain::{Entry, Frequency};

    fn set_up() -> Base {
        Base::new(|f| f.create_empty_habit())
    }

    impl Base {
        fn check(&mut self, offset: i32) {
            let date = self.today.minus(offset);
            self.habit
                .original_entries
                .add(Entry::new(date, Entry::YES_MANUAL));
        }

        fn check_range(&mut self, from: i32, to: i32) {
            for i in from..to {
                self.check(i);
            }
            self.habit.recompute();
        }

        fn check_values(&mut self, values: &[i32]) {
            for (i, &v) in values.iter().enumerate() {
                if v == Entry::YES_MANUAL {
                    self.check(i as i32);
                }
            }
            self.habit.recompute();
        }

        fn add_skip(&mut self, day: i32) {
            let date = self.today.minus(day);
            self.habit
                .original_entries
                .add(Entry::new(date, Entry::SKIP));
        }
    }

    #[test]
    fn test_get_value() {
        let mut t = set_up();
        t.check_range(0, 20);
        let expected_values = [
            0.655747, 0.636894, 0.617008, 0.596033, 0.573910, 0.550574, 0.525961, 0.500000,
            0.472617, 0.443734, 0.413270, 0.381137, 0.347244, 0.311495, 0.273788, 0.234017,
            0.192067, 0.147820, 0.101149, 0.051922, 0.000000, 0.000000, 0.000000,
        ];
        t.check_score_values(&expected_values);
    }

    #[test]
    fn test_get_value_with_skip() {
        let mut t = set_up();
        t.check_range(0, 20);
        t.add_skip(5);
        t.add_skip(10);
        t.add_skip(11);
        t.habit.recompute();
        let expected_values = [
            0.596033, 0.573910, 0.550574, 0.525961, 0.500000, 0.472617, 0.472617, 0.443734,
            0.413270, 0.381137, 0.347244, 0.347244, 0.347244, 0.311495, 0.273788, 0.234017,
            0.192067, 0.147820, 0.101149, 0.051922, 0.000000, 0.000000, 0.000000,
        ];
        t.check_score_values(&expected_values);
    }

    #[test]
    fn test_get_value_with_skip2() {
        let mut t = set_up();
        t.check(5);
        t.add_skip(4);
        t.habit.recompute();
        let expected_values = [
            0.041949, 0.044247, 0.046670, 0.049226, 0.051922, 0.051922, 0.0,
        ];
        t.check_score_values(&expected_values);
    }

    #[test]
    fn test_skip_does_not_affect_non_daily_score() {
        let mut t = set_up();
        t.habit.habit.frequency = Frequency::new(6, 7);
        t.check_range(0, 500);
        let initial_score = t.score_today();

        t.add_skip(2);
        t.add_skip(3);
        t.add_skip(4);
        t.add_skip(5);
        t.habit.recompute();

        assert_close_to(initial_score, t.score_today(), E);
    }

    #[test]
    fn test_imperfect_non_daily() {
        // If the habit should be performed 3 times per week and the user misses 1 repetition
        // each week, score should converge to 66%.
        let mut t = set_up();
        t.habit.habit.frequency = Frequency::new(3, 7);
        let mut values = Vec::new();
        for _ in 0..=99 {
            values.push(Entry::YES_MANUAL);
            values.push(Entry::YES_MANUAL);
            values.push(Entry::NO);
            values.push(Entry::NO);
            values.push(Entry::NO);
            values.push(Entry::NO);
            values.push(Entry::NO);
        }
        t.check_values(&values);
        assert_close_to(2.0 / 3.0, t.score_today(), E);

        // Missing 2 repetitions out of 4 per week, the score should converge to 50%
        t.habit.habit.frequency = Frequency::new(4, 7);
        t.habit.recompute();
        assert_close_to(0.5, t.score_today(), E);
    }

    #[test]
    fn test_irregular_non_daily() {
        // If the user performs habit perfectly each week, but on different weekdays,
        // score should still converge to 100%
        let mut t = set_up();
        t.habit.habit.frequency = Frequency::new(1, 7);
        let mut values = Vec::new();
        for _ in 0..=99 {
            // Week 0
            values.push(Entry::YES_MANUAL);
            values.push(Entry::NO);
            values.push(Entry::NO);
            values.push(Entry::NO);
            values.push(Entry::NO);
            values.push(Entry::NO);
            values.push(Entry::NO);

            // Week 1
            values.push(Entry::NO);
            values.push(Entry::NO);
            values.push(Entry::NO);
            values.push(Entry::NO);
            values.push(Entry::NO);
            values.push(Entry::NO);
            values.push(Entry::YES_MANUAL);
        }
        t.check_values(&values);
        assert_close_to(1.0, t.score_today(), 1e-3);
    }

    #[test]
    fn should_achieve_high_score_in_reasonable_time() {
        let mut t = set_up();
        // Daily habits should achieve at least 99% in 3 months
        t.habit = t.fixtures.create_empty_habit();
        t.habit.habit.frequency = Frequency::DAILY;
        for i in 0..=89 {
            t.check(i);
        }
        t.habit.recompute();
        assert!(t.score_today() > 0.99);

        // Weekly habits should achieve at least 99% in 9 months
        t.habit = t.fixtures.create_empty_habit();
        t.habit.habit.frequency = Frequency::WEEKLY;
        for i in 0..=38 {
            t.check(7 * i);
        }
        t.habit.recompute();
        assert!(t.score_today() > 0.99);

        // Monthly habits should achieve at least 99% in 18 months
        t.habit.habit.frequency = Frequency::new(1, 30);
        for i in 0..=17 {
            t.check(30 * i);
        }
        t.habit.recompute();
        assert!(t.score_today() > 0.99);
    }

    #[test]
    fn test_recompute() {
        let mut t = set_up();
        assert_close_to(0.0, t.score_today(), E);
        t.check_range(0, 2);
        assert_close_to(0.101149, t.score_today(), E);
        t.habit.habit.frequency = Frequency::new(1, 2);
        t.habit.recompute();
        assert_close_to(0.054816, t.score_today(), E);
    }

    #[test]
    fn test_add_then_remove() {
        let t = set_up();
        let today = t.today;
        let mut habit = HabitFixtures::default().create_empty_habit();
        habit.recompute();
        assert_close_to(0.0, habit.computed.score(today).value, E);
        habit
            .original_entries
            .add(Entry::new(today, Entry::YES_MANUAL));
        habit.recompute();
        assert_close_to(0.051922, habit.computed.score(today).value, E);
        habit
            .original_entries
            .add(Entry::new(today, Entry::UNKNOWN));
        habit.recompute();
        assert_close_to(0.0, habit.computed.score(today).value, E);
    }
}

mod numerical_at_least_score_list_test {
    use super::*;
    use habits_domain::{Frequency, TargetType};

    fn set_up() -> Base {
        Base::new(|f| f.create_empty_numerical_habit(TargetType::AtLeast))
    }

    #[test]
    fn test_with_zero_target() {
        let mut t = set_up();
        t.habit = t.fixtures.create_numerical_habit();
        t.habit.habit.target_value = 0.0;
        t.habit.recompute();
        assert!(t.score_today().is_finite());
    }

    #[test]
    fn test_get_value() {
        let mut t = set_up();
        t.add_entries(0, 20, 2000);
        let expected_values = [
            0.655747, 0.636894, 0.617008, 0.596033, 0.573910, 0.550574, 0.525961, 0.500000,
            0.472617, 0.443734, 0.413270, 0.381137, 0.347244, 0.311495, 0.273788, 0.234017,
            0.192067, 0.147820, 0.101149, 0.051922, 0.000000, 0.000000, 0.000000,
        ];
        t.check_score_values(&expected_values);
    }

    #[test]
    fn test_recompute() {
        let mut t = set_up();
        assert_close_to(0.0, t.score_today(), E);
        t.add_entries(0, 2, 2000);
        assert_close_to(0.101149, t.score_today(), E);
        t.habit.habit.frequency = Frequency::new(1, 2);
        t.habit.recompute();
        assert_close_to(0.072631, t.score_today(), E);
    }

    #[test]
    fn should_achieve_high_score_in_reasonable_time() {
        let mut t = set_up();
        // Daily habits should achieve at least 99% in 3 months
        t.habit = t.fixtures.create_empty_numerical_habit(TargetType::AtLeast);
        t.habit.habit.frequency = Frequency::DAILY;
        for i in 0..=89 {
            t.add_entry(i, 2000);
        }
        t.habit.recompute();
        assert!(t.score_today() > 0.99);

        // Weekly habits should achieve at least 99% in 9 months
        t.habit = t.fixtures.create_empty_numerical_habit(TargetType::AtLeast);
        t.habit.habit.frequency = Frequency::WEEKLY;
        for i in 0..=38 {
            t.add_entry(7 * i, 2000);
        }
        t.habit.recompute();
        assert!(t.score_today() > 0.99);

        // Monthly habits should achieve at least 99% in 18 months
        t.habit.habit.frequency = Frequency::new(1, 30);
        for i in 0..=17 {
            t.add_entry(30 * i, 2000);
        }
        t.habit.recompute();
        assert!(t.score_today() > 0.99);
    }

    #[test]
    fn should_achieve_comparable_score_to_progress() {
        let mut t = set_up();
        t.add_entries(0, 500, 1000);
        assert_close_to(0.5, t.score_today(), E);

        t.add_entries(0, 500, 500);
        assert_close_to(0.25, t.score_today(), E);
    }

    #[test]
    fn overeachieving_isnt_relevant() {
        let mut t = set_up();
        t.add_entry(0, 10_000_000);
        t.habit.recompute();
        assert_close_to(0.051922, t.score_today(), E);
    }
}

mod numerical_at_least_score_list_with_skip_test {
    use super::*;
    use habits_domain::{Entry, TargetType};

    const SKIP: i32 = Entry::SKIP;

    fn set_up() -> Base {
        Base::new(|f| f.create_empty_numerical_habit(TargetType::AtLeast))
    }

    #[test]
    fn test_get_value() {
        let mut t = set_up();
        t.add_entries(0, 10, 2000);
        t.add_entries(10, 11, SKIP);
        t.add_entries(11, 15, 2000);
        t.add_entries(15, 16, SKIP);
        t.add_entries(16, 20, 2000);
        let expected_values = [
            0.617008, 0.596033, 0.573910, 0.550574, 0.525961, 0.500000, 0.472617, 0.443734,
            0.413270, 0.381137,
            0.347244, // skipped day should have the same score as the previous day
            0.347244, 0.311495, 0.273788, 0.234017,
            0.192067, // skipped day should have the same score as the previous day
            0.192067, 0.147820, 0.101149, 0.051922, 0.000000, 0.000000, 0.000000,
        ];
        t.check_score_values(&expected_values);
    }

    #[test]
    fn skips_should_not_affect_score() {
        let mut t = set_up();
        t.add_entries(0, 500, 1000);
        let initial_score = t.score_today();

        t.add_entries(500, 1000, SKIP);
        assert_close_to(initial_score, t.score_today(), E);

        t.add_entries(0, 300, 1000);
        t.add_entries(300, 500, SKIP);
        t.add_entries(500, 700, 1000);

        // skipped days should be treated as if they never existed
        assert_close_to(initial_score, t.score_today(), E);
    }
}

mod numerical_at_most_score_list_test {
    use super::*;
    use habits_domain::{Frequency, TargetType};

    fn set_up() -> Base {
        Base::new(|f| f.create_empty_numerical_habit(TargetType::AtMost))
    }

    #[test]
    fn test_with_zero_target() {
        let mut t = set_up();
        t.habit = t.fixtures.create_numerical_habit();
        t.habit.habit.target_type = TargetType::AtMost;
        t.habit.habit.target_value = 0.0;
        t.habit.recompute();
        assert!(t.score_today().is_finite());
    }

    #[test]
    fn test_get_value() {
        let mut t = set_up();
        t.add_entry(20, 1000);
        t.add_entries(0, 20, 5000);
        let expected_values = [
            0.344253, 0.363106, 0.382992, 0.403967, 0.426090, 0.449426, 0.474039, 0.500000,
            0.527383, 0.556266, 0.586730, 0.618863, 0.652756, 0.688505, 0.726212, 0.765983,
            0.807933, 0.852180, 0.898851, 0.948078, 1.0, 0.0, 0.0,
        ];
        t.check_score_values(&expected_values);
    }

    #[test]
    fn test_recompute() {
        let mut t = set_up();
        t.habit.recompute();
        assert_close_to(1.0, t.score_today(), E);
        t.add_entries(0, 2, 5000);
        assert_close_to(0.898850, t.score_today(), E);
        t.habit.habit.frequency = Frequency::new(1, 2);
        t.habit.recompute();
        assert_close_to(0.927369, t.score_today(), E);
    }

    #[test]
    fn should_achieve_comparable_score_to_progress() {
        let mut t = set_up();
        t.add_entries(0, 500, 3000);
        assert_close_to(0.5, t.score_today(), E);

        t.add_entries(0, 500, 3500);
        assert_close_to(0.25, t.score_today(), E);
    }

    #[test]
    fn undereachieving_isnt_relevant() {
        let mut t = set_up();
        t.add_entry(1, 10_000_000);
        t.habit.recompute();
        assert_close_to(0.950773, t.score_today(), E);
    }

    #[test]
    fn overeachieving_isnt_relevant() {
        let mut t = set_up();
        t.add_entry(0, 5000);

        t.add_entry(1, 0);
        t.habit.recompute();
        assert_close_to(0.948077, t.score_today(), E);

        t.add_entry(1, 1000);
        t.habit.recompute();
        assert_close_to(0.948077, t.score_today(), E);
    }
}
