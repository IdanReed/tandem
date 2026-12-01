//! Bounds on changes from untrusted peers. The server rejects a sync request
//! containing an invalid change (400); devices drop invalid remote changes.
//! Without these bounds one change could make every replica's per-day
//! computations span billions of days, pin HLCs in the far future, or carry
//! order keys that `key_between` cannot work with.

use habits_domain::{LocalDate, models::PALETTE_SIZE};

use crate::order_key::is_valid_key;
use crate::{Change, HabitField, Hlc};

/// How far a change's wall clock may run ahead of the validator's.
pub const MAX_CLOCK_DRIFT_MS: i64 = 24 * 60 * 60 * 1000;
/// Longest accepted text field (name, question, description, notes, …), in bytes.
pub const MAX_TEXT_LEN: usize = 16 * 1024;
/// Longest accepted habit uuid. Upstream writes 32 hex chars; migration 24
/// gives pre-v24 imports other random ids.
pub const MAX_UUID_LEN: usize = 64;
/// Largest frequency numerator/denominator accepted.
pub const MAX_FREQUENCY_PART: i32 = 10_000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InvalidChange(pub String);

impl std::fmt::Display for InvalidChange {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "invalid change: {}", self.0)
    }
}

impl std::error::Error for InvalidChange {}

fn fail<T>(msg: impl Into<String>) -> Result<T, InvalidChange> {
    Err(InvalidChange(msg.into()))
}

fn text(name: &str, value: &str) -> Result<(), InvalidChange> {
    if value.len() > MAX_TEXT_LEN {
        return fail(format!("{name} longer than {MAX_TEXT_LEN} bytes"));
    }
    Ok(())
}

fn day(day: LocalDate) -> Result<(), InvalidChange> {
    if !day.is_supported() {
        return fail(format!("day {} outside 1900-01-01..=2199-12-31", day.0));
    }
    Ok(())
}

impl Change {
    /// Server-side check: every bound above, with `now_ms` as the server's
    /// wall clock.
    pub fn validate(&self, now_ms: i64) -> Result<(), InvalidChange> {
        if self.hlc().wall_ms > now_ms.saturating_add(MAX_CLOCK_DRIFT_MS) {
            return fail("hlc is more than a day ahead of the server clock");
        }
        self.validate_shape()
    }

    /// Every check except clock drift. Devices use this on remote changes:
    /// their own clock may be skewed, and the server already checked drift
    /// against its clock when it accepted the change.
    pub fn validate_shape(&self) -> Result<(), InvalidChange> {
        let hlc: Hlc = self.hlc();
        if hlc.node == 0 || hlc.wall_ms <= 0 {
            return fail("hlc must have a node id and a positive wall clock");
        }
        if hlc.counter == u32::MAX {
            return fail("hlc counter exhausted");
        }
        let uuid = self.habit();
        if uuid.is_empty()
            || uuid.len() > MAX_UUID_LEN
            || !uuid.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        {
            return fail("habit uuid must be 1-64 ASCII letters, digits or '-'");
        }
        match self {
            Change::EntryValue { day: d, .. } => day(*d),
            Change::EntryNotes { day: d, notes, .. } => {
                day(*d)?;
                text("notes", notes)
            }
            Change::Habit { field, .. } => match field {
                HabitField::Name(v) => text("name", v),
                HabitField::Question(v) => text("question", v),
                HabitField::Description(v) => text("description", v),
                HabitField::Category(v) => text("category", v),
                HabitField::Unit(v) => text("unit", v),
                HabitField::Color(c) if !(0..PALETTE_SIZE as i32).contains(&c.0) => {
                    fail(format!("colour {} outside the palette", c.0))
                }
                HabitField::Frequency(f)
                    if !(1..=MAX_FREQUENCY_PART).contains(&f.numerator)
                        || !(1..=MAX_FREQUENCY_PART).contains(&f.denominator) =>
                {
                    fail(format!(
                        "frequency {}/{} out of range",
                        f.numerator, f.denominator
                    ))
                }
                HabitField::TargetValue(v) if !v.is_finite() || *v < 0.0 => {
                    fail("target value must be finite and non-negative")
                }
                HabitField::Reminder(Some(r))
                    if !(0..24).contains(&r.hour) || !(0..60).contains(&r.minute) =>
                {
                    fail("reminder time out of range")
                }
                HabitField::OrderKey(k) if !is_valid_key(k) => fail("invalid order key"),
                _ => Ok(()),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use habits_domain::{Frequency, PaletteColor, Reminder, WeekdayList};

    const NOW: i64 = 1_800_000_000_000;

    fn hlc() -> Hlc {
        Hlc {
            wall_ms: NOW,
            counter: 0,
            node: 7,
        }
    }

    fn field(f: HabitField) -> Change {
        Change::Habit {
            habit: "0123abcd".into(),
            field: f,
            hlc: hlc(),
        }
    }

    #[test]
    fn accepts_ordinary_changes() {
        for c in [
            field(HabitField::Name("Meditate".into())),
            field(HabitField::Color(PaletteColor(19))),
            field(HabitField::Frequency(Frequency::new(3, 7))),
            field(HabitField::OrderKey("V".into())),
            field(HabitField::Reminder(Some(Reminder {
                hour: 23,
                minute: 59,
                days: WeekdayList::EVERY_DAY,
            }))),
            Change::EntryValue {
                habit: "x-1".into(),
                day: LocalDate(9000),
                value: 2,
                hlc: hlc(),
            },
        ] {
            assert_eq!(c.validate(NOW), Ok(()), "{c:?}");
        }
    }

    #[test]
    fn rejects_out_of_bounds() {
        let far = Change::EntryValue {
            habit: "a".into(),
            day: LocalDate(i32::MIN),
            value: 2,
            hlc: hlc(),
        };
        let future = Change::EntryValue {
            habit: "a".into(),
            day: LocalDate(9000),
            value: 2,
            hlc: Hlc {
                wall_ms: NOW + MAX_CLOCK_DRIFT_MS + 1,
                ..hlc()
            },
        };
        let counter = Change::EntryValue {
            habit: "a".into(),
            day: LocalDate(9000),
            value: 2,
            hlc: Hlc {
                counter: u32::MAX,
                ..hlc()
            },
        };
        let bad_uuid = Change::EntryValue {
            habit: "../x".into(),
            day: LocalDate(9000),
            value: 2,
            hlc: hlc(),
        };
        assert_eq!(
            future.validate_shape(),
            Ok(()),
            "devices skip the drift check"
        );
        for c in [
            far,
            future,
            counter,
            bad_uuid,
            field(HabitField::Color(PaletteColor(20))),
            field(HabitField::Frequency(Frequency {
                numerator: 1,
                denominator: 0,
            })),
            field(HabitField::TargetValue(f64::NAN)),
            field(HabitField::OrderKey("V0".into())),
            field(HabitField::Name("x".repeat(MAX_TEXT_LEN + 1))),
            field(HabitField::Reminder(Some(Reminder {
                hour: 24,
                minute: 0,
                days: WeekdayList::EVERY_DAY,
            }))),
        ] {
            assert!(c.validate(NOW).is_err(), "{c:?}");
        }
    }
}
