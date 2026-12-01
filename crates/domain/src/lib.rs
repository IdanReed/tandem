//! Pure habit-tracking logic, ported from uhabits-core (`org.isoron.uhabits.core`)
//! at upstream commit `82c1ff28`. No Crux, no IO beyond byte buffers: both the
//! mobile core and the server depend on this crate so their numbers agree.
//!
//! Upstream reads "today" and the first weekday from globals; here they are
//! passed explicitly as [`habit::Clock`].

pub mod cards;
pub mod entries;
pub mod habit;
pub mod jvm;
pub mod list;
pub mod models;
pub mod score;
pub mod streak;
#[cfg(any(test, feature = "testing"))]
pub mod testing;
pub mod time;

pub use entries::{EntryList, Interval, count_skipped_days, grouped_sum};
pub use habit::{Clock, ComputedHabit, Score, Streak, recompute};
pub use models::{
    Entry, Frequency, Habit, HabitType, PaletteColor, Reminder, TargetType, WeekdayList,
};
pub use time::{DayOfWeek, LocalDate, TruncateField};
