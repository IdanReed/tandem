//! Port of `Score` and `ScoreList` (models/Score.kt, models/ScoreList.kt).
//!
//! Every floating-point operation follows upstream's order so results match
//! the JVM bit for bit; Java's `Math.min`/`coerceIn` semantics come from
//! [`crate::jvm`].

use std::collections::VecDeque;

use crate::entries::EntryList;
use crate::habit::Score;
use crate::jvm;
use crate::models::{Entry, Frequency, TargetType};
use crate::time::LocalDate;

impl Score {
    /// Upstream `Score.compute`: the new score given the habit's frequency
    /// (repetitions per day, e.g. 3/8), the previous score and the current
    /// checkmark value (0.0 ..= 1.0).
    pub fn compute(frequency: f64, previous_score: f64, checkmark_value: f64) -> f64 {
        Self::compute_with(Self::multiplier(frequency), previous_score, checkmark_value)
    }

    /// `0.5.pow(sqrt(frequency) / 13.0)`, the decay factor of [`Score::compute`].
    pub fn multiplier(frequency: f64) -> f64 {
        jvm::pow_half(frequency.sqrt() / 13.0)
    }

    fn compute_with(multiplier: f64, previous_score: f64, checkmark_value: f64) -> f64 {
        let mut score = previous_score * multiplier;
        score += checkmark_value * (1.0 - multiplier);
        score
    }
}

/// Upstream `ScoreList.recompute`: one score per day in `[from, to]`,
/// returned **newest first**.
pub fn compute_scores(
    frequency: Frequency,
    is_numerical: bool,
    target_type: TargetType,
    target_value: f64,
    computed_entries: &EntryList,
    from: LocalDate,
    to: LocalDate,
) -> Vec<Score> {
    let mut rolling_sum = 0.0_f64;
    let mut numerator = frequency.numerator;
    let mut denominator = frequency.denominator;
    let freq = frequency.to_f64();
    // Upstream recomputes the multiplier on every step; it is a pure function
    // of `freq`, so computing it once is bit-identical.
    let multiplier = Score::multiplier(freq);
    let values: Vec<i32> = if from.is_newer_than(to) {
        Vec::new()
    } else {
        (from.0..=to.0)
            .rev()
            .map(|d| computed_entries.get_value(LocalDate(d)))
            .collect()
    };
    let is_at_most = target_type == TargetType::AtMost;

    // For non-daily boolean habits, numerator and denominator are doubled to
    // smooth out irregular schedules (e.g. weekly habits done on different
    // weekdays).
    if !is_numerical && freq < 1.0 {
        numerator = numerator.wrapping_mul(2);
        denominator = denominator.wrapping_mul(2);
    }

    let mut window: VecDeque<i32> = VecDeque::new();
    let mut previous_value = if is_numerical && is_at_most { 1.0 } else { 0.0 };
    let mut scores = Vec::with_capacity(values.len());
    for i in 0..values.len() {
        let offset = values.len() - i - 1;
        let value = values[offset];
        if value != Entry::SKIP {
            window.push_back(value);
            if window.len() as i64 > denominator as i64 {
                let oldest = window.pop_front().expect("window is not empty");
                if is_numerical {
                    rolling_sum -= oldest.max(0) as f64;
                } else if oldest == Entry::YES_MANUAL {
                    rolling_sum -= 1.0;
                }
            }

            let percentage_completed = if is_numerical {
                rolling_sum += value.max(0) as f64;
                let normalized_rolling_sum = rolling_sum / 1000.0;
                if !is_at_most {
                    if target_value > 0.0 {
                        jvm::min(1.0, normalized_rolling_sum / target_value)
                    } else {
                        1.0
                    }
                } else if target_value > 0.0 {
                    jvm::coerce_in(
                        1.0 - ((normalized_rolling_sum - target_value) / target_value),
                        0.0,
                        1.0,
                    )
                } else if normalized_rolling_sum > 0.0 {
                    0.0
                } else {
                    1.0
                }
            } else {
                if value == Entry::YES_MANUAL {
                    rolling_sum += 1.0;
                }
                jvm::min(1.0, rolling_sum / numerator as f64)
            };
            previous_value = Score::compute_with(multiplier, previous_value, percentage_completed);
        }
        let date = from.plus(i as i32);
        scores.push(Score {
            date,
            value: previous_value,
        });
    }
    scores.reverse();
    scores
}

/// Upstream `ScoreList.get`: the score on `date`, or zero outside the
/// computed range. `scores` is newest first, as [`compute_scores`] returns.
pub fn score_at(scores: &[Score], date: LocalDate) -> Score {
    let zero = Score { date, value: 0.0 };
    let Some(newest) = scores.first() else {
        return zero;
    };
    // Fast path: computed scores are contiguous, one per day.
    let offset = date.days_until(newest.date);
    if offset >= 0
        && let Some(s) = scores.get(offset as usize)
        && s.date == date
    {
        return *s;
    }
    scores
        .binary_search_by(|s| date.cmp(&s.date))
        .map_or(zero, |i| scores[i])
}

/// Upstream `ScoreList.getByInterval`: one score per day in `[from, to]`,
/// newest first, zero where none was computed.
pub fn scores_by_interval(scores: &[Score], from: LocalDate, to: LocalDate) -> Vec<Score> {
    if from.is_newer_than(to) {
        return Vec::new();
    }
    (from.0..=to.0)
        .rev()
        .map(|d| score_at(scores, LocalDate(d)))
        .collect()
}
