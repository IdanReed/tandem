//! Card data for upstream's fixtures. Upstream has no presenter tests; the
//! expected values here were produced by upstream's own `*CardPresenter.buildState`
//! code (compiled from `82c1ff28` and run on the JVM) for the same fixtures,
//! with today = 2015-01-25 and Sunday as the first weekday.

use habits_domain::LocalDate;
use habits_domain::cards::{self, CardPreferences, HistorySquare, to_short_string};
use habits_domain::testing::{FixtureHabit, HabitFixtures};
use habits_domain::{Entry, Streak};

fn d(offset: i32) -> LocalDate {
    LocalDate::from_ymd(2015, 1, 25).minus(offset)
}

/// Upstream `HistoryChart.Square` ordinals, as a string: `0` ON, `1` OFF,
/// `2` GREY, `3` DIMMED, `4` HATCHED.
fn squares(series: &[HistorySquare]) -> String {
    series
        .iter()
        .map(|s| match s {
            HistorySquare::On => '0',
            HistorySquare::Off => '1',
            HistorySquare::Grey => '2',
            HistorySquare::Dimmed => '3',
            HistorySquare::Hatched => '4',
        })
        .collect()
}

fn flags(v: &[bool]) -> String {
    v.iter().map(|&b| if b { '1' } else { '0' }).collect()
}

fn values(entries: &[Entry]) -> Vec<(LocalDate, i32)> {
    entries.iter().map(|e| (e.date, e.value)).collect()
}

fn overview(h: &FixtureHabit) -> cards::OverviewCard {
    cards::overview(&h.habit, &h.original_entries, &h.computed, h.clock.today)
}

#[test]
fn long_habit_cards() {
    let h = HabitFixtures::default().create_long_habit();
    let clock = h.clock;

    let o = overview(&h);
    assert_eq!(0.7673041224479675, o.score_today as f64);
    assert_eq!(0.17617154121398926, o.score_month_diff as f64);
    assert_eq!(0.7673041224479675, o.score_year_diff as f64);
    assert_eq!(44, o.total_count);

    let s = cards::score(&h.habit, &h.computed, clock, 1);
    assert_eq!(7, s.bucket_size);
    assert_eq!(19, s.scores.len());
    let first: Vec<(LocalDate, f64)> = s.scores[..4].iter().map(|s| (s.date, s.value)).collect();
    assert_eq!(
        vec![
            (d(0), 0.7673041321848126),
            (d(7), 0.7317847538192771),
            (d(14), 0.6575491195506116),
            (d(21), 0.5688083626343723),
        ],
        first
    );

    let t = cards::target(&h.habit, &h.computed, clock);
    assert_eq!(vec![1.0, 14.0, 14.0, 14.0], t.values);
    assert_eq!(vec![0.0, 0.0, 0.0, 0.0], t.targets);
    assert_eq!(vec![7, 30, 91, 365], t.intervals);

    let hist = cards::history(&h.habit, &h.computed, clock);
    assert_eq!(d(0), hist.today);
    assert_eq!(HistorySquare::Off, hist.default_square);
    assert_eq!(
        "0030303000030300303003333300033111111111111111333300000333030330303333000000333300\
         303333300033303111110033330011111111110",
        squares(&hist.series)
    );
    assert_eq!("0".repeat(121), flags(&hist.notes_indicators));

    let b = cards::bar(&h.habit, &h.computed, clock, 0, 0);
    assert_eq!(7, b.bucket_size);
    assert_eq!(19, b.entries.len());
    assert_eq!(
        vec![
            (d(0), 1000),
            (d(7), 4000),
            (d(14), 5000),
            (d(21), 4000),
            (d(28), 3000),
            (d(35), 0),
        ],
        values(&b.entries[..6])
    );

    let st = cards::streaks(&h.habit, &h.computed);
    assert_eq!(
        vec![
            Streak::new(d(30), d(0)),
            Streak::new(d(96), d(46)),
            Streak::new(d(109), d(102)),
            Streak::new(d(120), d(120)),
        ],
        st.best_streaks
    );
}

#[test]
fn numerical_habit_cards() {
    let h = HabitFixtures::default().create_numerical_habit();
    let clock = h.clock;

    let o = overview(&h);
    assert_eq!(0.06464757770299911, o.score_today as f64);
    assert_eq!(0.06464757770299911, o.score_month_diff as f64);
    assert_eq!(0.06464757770299911, o.score_year_diff as f64);
    assert_eq!(0, o.total_count);

    let s = cards::score(&h.habit, &h.computed, clock, 1);
    let all: Vec<(LocalDate, f64)> = s.scores.iter().map(|s| (s.date, s.value)).collect();
    assert_eq!(
        vec![
            (d(0), 0.06464757443715247),
            (d(7), 0.06354495412495574),
            (d(14), 0.03670224883612638),
        ],
        all
    );

    let t = cards::target(&h.habit, &h.computed, clock);
    assert_eq!(vec![0.1, 0.1, 3.6, 3.6, 3.6], t.values);
    assert_eq!(vec![2.0, 14.0, 62.0, 182.0, 730.0], t.targets);
    assert_eq!(vec![1, 7, 30, 91, 365], t.intervals);

    let hist = cards::history(&h.habit, &h.computed, clock);
    assert_eq!("22121212222", squares(&hist.series));
    assert_eq!("00000000000", flags(&hist.notes_indicators));

    let by_day = cards::bar(&h.habit, &h.computed, clock, 0, 0);
    assert_eq!(1, by_day.bucket_size);
    assert_eq!(11, by_day.entries.len());
    assert_eq!(
        vec![
            (d(0), 100),
            (d(1), 200),
            (d(2), 0),
            (d(3), 300),
            (d(4), 0),
            (d(5), 400),
        ],
        values(&by_day.entries[..6])
    );
    let by_week = cards::bar(&h.habit, &h.computed, clock, 1, 0);
    assert_eq!(
        vec![(d(0), 100), (d(7), 1400), (d(14), 2100)],
        values(&by_week.entries)
    );

    assert!(
        cards::streaks(&h.habit, &h.computed)
            .best_streaks
            .is_empty()
    );
}

#[test]
fn short_habit_cards() {
    let h = HabitFixtures::default().create_short_habit();
    let clock = h.clock;

    let o = overview(&h);
    assert_eq!(0.25569698214530945, o.score_today as f64);
    assert_eq!(6, o.total_count);

    let s = cards::score(&h.habit, &h.computed, clock, 1);
    let all: Vec<(LocalDate, f64)> = s.scores.iter().map(|s| (s.date, s.value)).collect();
    assert_eq!(
        vec![
            (d(0), 0.2556969880624812),
            (d(7), 0.13652612425689553),
            (d(14), 0.021073525359099732),
        ],
        all
    );

    let hist = cards::history(&h.habit, &h.computed, clock);
    assert_eq!("0130003300", squares(&hist.series));
    // Notes on "Sick", "Forgot to do it, really" and "\"Vacation\"".
    assert_eq!("0110001000", flags(&hist.notes_indicators));

    let b = cards::bar(&h.habit, &h.computed, clock, 0, 0);
    assert_eq!(
        vec![(d(0), 1000), (d(7), 3000), (d(14), 2000)],
        values(&b.entries)
    );

    assert_eq!(
        vec![Streak::new(d(0), d(0)), Streak::new(d(9), d(2))],
        cards::streaks(&h.habit, &h.computed).best_streaks
    );
}

#[test]
fn long_numerical_habit_cards() {
    let mut f = HabitFixtures::default();
    let today = f.clock.today;
    let h = f.create_long_numerical_habit(today);
    let clock = h.clock;

    let o = overview(&h);
    assert_eq!(0.0005871023167856038, o.score_today as f64);
    assert_eq!(0.000174985034391284, o.score_month_diff as f64);
    assert_eq!(0.00015848709153942764, o.score_year_diff as f64);

    let s = cards::score(&h.habit, &h.computed, clock, 1);
    assert_eq!(74, s.scores.len());
    let first: Vec<(LocalDate, f64)> = s.scores[..4].iter().map(|s| (s.date, s.value)).collect();
    assert_eq!(
        vec![
            (d(0), 0.000587102336520278),
            (d(7), 0.0005329650328314547),
            (d(14), 0.0005609156044133975),
            (d(21), 0.0005867754592577925),
        ],
        first
    );

    let t = cards::target(&h.habit, &h.computed, clock);
    assert_eq!(vec![0.23, 0.23, 1.488, 1.488, 1.488], t.values);
    assert_eq!(vec![100.0, 700.0, 3100.0, 9100.0, 36500.0], t.targets);

    let by_day = cards::bar(&h.habit, &h.computed, clock, 0, 0);
    assert_eq!(508, by_day.entries.len());
    let by_week = cards::bar(&h.habit, &h.computed, clock, 1, 0);
    assert_eq!(74, by_week.entries.len());
    assert_eq!(
        vec![
            (d(0), 230),
            (d(7), 306),
            (d(14), 148),
            (d(21), 700),
            (d(28), 587),
            (d(35), 236),
        ],
        values(&by_week.entries[..6])
    );
}

#[test]
fn show_habit_combines_the_cards() {
    let h = HabitFixtures::default().create_short_habit();
    let prefs = CardPreferences::default();
    let all = cards::show_habit(&h.habit, &h.original_entries, &h.computed, h.clock, prefs);
    assert_eq!("Wake up early", all.title);
    assert!(!all.is_numerical);
    assert_eq!(h.habit.color, all.color);
    assert_eq!(cards::subtitle(&h.habit), all.subtitle);
    assert_eq!(cards::notes(&h.habit), all.notes);
    assert_eq!(overview(&h), all.overview);
    assert_eq!(cards::score(&h.habit, &h.computed, h.clock, 1), all.scores);
    assert_eq!(cards::bar(&h.habit, &h.computed, h.clock, 0, 0), all.bar);
    assert_eq!(
        cards::frequency(&h.habit, &h.original_entries, h.clock.first_weekday),
        all.frequency
    );
    // Upstream's preference getters clamp the spinner positions.
    let clamped = cards::score(&h.habit, &h.computed, h.clock, 99);
    assert_eq!(4, clamped.spinner_position);
    assert_eq!(365, clamped.bucket_size);
}

#[test]
fn short_string_matches_upstream() {
    // Expected strings from upstream's `Double.toShortString()` on the JVM.
    for (v, s) in [
        (0.0, "0"),
        (0.25, "0.25"),
        (0.5, "0.5"),
        (1.5, "1.5"),
        (2.0, "2"),
        (12.0, "12"),
        (12.5, "12.5"),
        (150.0, "150"),
        (150.5, "151"),
        (999.5, "1000"),
        (1500.0, "1.5k"),
        (9999.0, "10.0k"),
        (12345.0, "12.3k"),
        (99999.0, "100.0k"),
        (123456.0, "123k"),
        (999999.0, "1000k"),
        (1234567.0, "1.2M"),
        (12345678.0, "12.3M"),
        (99999999.0, "100.0M"),
        (123456789.0, "123M"),
        (1234567890.0, "1.2G"),
        (0.125, "0.13"),
        (2.675, "2.68"),
        (0.005, "0.01"),
        (0.015, "0.02"),
        (9.995, "10.00"),
        (-1.0, "-1"),
        (-0.5, "-0.5"),
        (1e-9, "0.00"),
    ] {
        assert_eq!(s, to_short_string(v), "{v}");
    }
}
