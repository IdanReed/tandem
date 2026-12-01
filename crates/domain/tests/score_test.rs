//! Port of `uhabits-core/src/commonTest/.../core/models/ScoreTest.kt`.

mod common;

use common::assert_close_to;
use habits_domain::Score;

const E: f64 = 1e-6;

fn compute(freq: f64, previous: f64, check: f64) -> f64 {
    Score::compute(freq, previous, check)
}

#[test]
fn test_compute_with_daily_habit() {
    let mut check = 1;
    let freq = 1.0;
    assert_close_to(0.051922, compute(freq, 0.0, check as f64), E);
    assert_close_to(0.525961, compute(freq, 0.5, check as f64), E);
    assert_close_to(0.762981, compute(freq, 0.75, check as f64), E);
    check = 0;
    assert_close_to(0.0, compute(freq, 0.0, check as f64), E);
    assert_close_to(0.474039, compute(freq, 0.5, check as f64), E);
    assert_close_to(0.711058, compute(freq, 0.75, check as f64), E);
}

#[test]
fn test_compute_with_non_daily_habit() {
    let mut check = 1;
    let freq = 1.0 / 3.0;
    assert_close_to(0.030314, compute(freq, 0.0, check as f64), E);
    assert_close_to(0.515157, compute(freq, 0.5, check as f64), E);
    assert_close_to(0.757578, compute(freq, 0.75, check as f64), E);
    check = 0;
    assert_close_to(0.0, compute(freq, 0.0, check as f64), E);
    assert_close_to(0.484842, compute(freq, 0.5, check as f64), E);
    assert_close_to(0.727263, compute(freq, 0.75, check as f64), E);
}
