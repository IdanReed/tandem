//! Greedy scenario minimisation. Each candidate costs a harness round trip, so
//! this works directly on [`Scenario`] (drop habits, delta-debug entries, blank
//! metadata, simplify frequency) under a call budget, instead of replaying
//! proptest's value tree.

use anyhow::Result;

use crate::schema::{Entry, HabitType, NumericalHabitType, Scenario};

/// Smallest scenario found for which `fails` still holds, and the number of
/// `fails` calls spent. `fails(original)` is assumed true.
pub fn minimize(
    original: &Scenario,
    budget: usize,
    fails: impl FnMut(&Scenario) -> Result<bool>,
) -> Result<(Scenario, usize)> {
    let mut s = Shrinker {
        best: original.clone(),
        calls: 0,
        budget,
        fails,
    };
    loop {
        let before = s.best.clone();
        s.pass()?;
        if s.best == before || s.calls >= s.budget {
            return Ok((s.best, s.calls));
        }
    }
}

struct Shrinker<F> {
    best: Scenario,
    calls: usize,
    budget: usize,
    fails: F,
}

impl<F: FnMut(&Scenario) -> Result<bool>> Shrinker<F> {
    /// Adopts `candidate` if it still fails.
    fn attempt(&mut self, candidate: Scenario) -> Result<bool> {
        if self.calls >= self.budget || candidate == self.best {
            return Ok(false);
        }
        self.calls += 1;
        if (self.fails)(&candidate)? {
            self.best = candidate;
            Ok(true)
        } else {
            Ok(false)
        }
    }

    fn pass(&mut self) -> Result<()> {
        // 1. Drop whole habits.
        let mut i = 0;
        while self.best.habits.len() > 1 && i < self.best.habits.len() {
            let mut c = self.best.clone();
            c.habits.remove(i);
            if !self.attempt(c)? {
                i += 1;
            }
        }

        // 2. Delta-debug each habit's entries: remove chunks, halving the size.
        for h in 0..self.best.habits.len() {
            let mut chunk = self.best.habits[h]
                .original_entries
                .len()
                .div_ceil(2)
                .max(1);
            loop {
                let mut start = 0;
                while start < self.best.habits[h].original_entries.len() {
                    let mut c = self.best.clone();
                    let entries = &mut c.habits[h].original_entries;
                    let end = (start + chunk).min(entries.len());
                    entries.drain(start..end);
                    if !self.attempt(c)? {
                        start += chunk;
                    }
                }
                if chunk == 1 {
                    break;
                }
                chunk = chunk.div_ceil(2);
            }
        }

        // 3. Simplify fields, one at a time.
        for h in 0..self.best.habits.len() {
            type Edit = fn(&mut crate::schema::Habit);
            let edits: [Edit; 10] = [
                |x| {
                    x.original_entries
                        .iter_mut()
                        .for_each(|e: &mut Entry| e.notes.clear())
                },
                |x| x.name = "h".into(),
                |x| x.question.clear(),
                |x| x.description.clear(),
                |x| x.category.clear(),
                |x| x.unit.clear(),
                |x| x.reminder = None,
                |x| x.archived = false,
                |x| (x.freq_num, x.freq_den) = (1, 1),
                |x| {
                    if x.habit_type == HabitType::YesNo {
                        (x.target_type, x.target_value) = (NumericalHabitType::AtLeast, 0.0);
                    }
                },
            ];
            for edit in edits {
                let mut c = self.best.clone();
                edit(&mut c.habits[h]);
                self.attempt(c)?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::value;

    #[test]
    fn shrinks_to_the_entry_that_matters() {
        // Find a generated scenario with a numerical SKIP somewhere.
        let (original, culprit) = (0..500)
            .map(|i| crate::strategy::generate(3, i))
            .find_map(|s| {
                let day = s.habits.iter().find_map(|h| {
                    (h.habit_type == HabitType::Numerical && h.original_entries.len() > 20)
                        .then(|| {
                            h.original_entries
                                .iter()
                                .find(|e| e.value == value::SKIP)
                                .map(|e| e.day)
                        })
                        .flatten()
                })?;
                Some((s, day))
            })
            .expect("some generated scenario has a numerical SKIP");
        let fails = |s: &Scenario| -> Result<bool> {
            Ok(s.habits.iter().any(|h| {
                h.habit_type == HabitType::Numerical
                    && h.original_entries
                        .iter()
                        .any(|e| e.value == value::SKIP && e.day == culprit)
            }))
        };
        let (small, calls) = minimize(&original, 10_000, fails).unwrap();
        assert!(calls > 0);
        assert_eq!(small.habits.len(), 1);
        assert_eq!(small.habits[0].original_entries.len(), 1);
        assert_eq!(small.habits[0].original_entries[0].day, culprit);
        assert_eq!(small.habits[0].name, "h");
        assert_eq!(small.today, original.today);
    }

    #[test]
    fn respects_the_budget() {
        let original = crate::strategy::generate(1, 1);
        let mut seen = 0;
        let (_, calls) = minimize(&original, 5, |_| {
            seen += 1;
            Ok(true)
        })
        .unwrap();
        assert_eq!(calls, 5);
        assert_eq!(seen, 5);
    }
}
