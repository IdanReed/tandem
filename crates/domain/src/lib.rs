//! Pure habit-tracking logic, ported from uhabits-core (`org.isoron.uhabits.core`)
//! at upstream commit `82c1ff28`. No Crux, no IO beyond byte buffers: both the
//! mobile core and the server depend on this crate so their numbers agree.
//!
//! Upstream reads "today" and the first weekday from globals; here they are
//! passed explicitly as [`habit::Clock`].

pub mod entries;
pub mod habit;
pub mod models;
pub mod time;

pub use entries::EntryList;
pub use habit::{Clock, ComputedHabit, Score, Streak, recompute};
pub use models::{
    Entry, Frequency, Habit, HabitType, PaletteColor, Reminder, TargetType, WeekdayList,
};
pub use time::{DayOfWeek, LocalDate};
