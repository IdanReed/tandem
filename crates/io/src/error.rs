use std::path::PathBuf;

/// Everything that can go wrong in `habits-io`.
///
/// Upstream reports most of these as uncaught exceptions inside
/// `ImportDataTask`, which then shows "import failed". Here they are values.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("SQLite error: {0}")]
    Sqlite(#[from] rusqlite::Error),

    #[error("zip error: {0}")]
    Zip(#[from] zip::result::ZipError),

    /// Upstream `UnsupportedDatabaseVersionException`: the file's
    /// `user_version` is older than the oldest migration (< 8) or newer than
    /// [`crate::DATABASE_VERSION`].
    #[error("unsupported database version {0}")]
    UnsupportedDatabaseVersion(i32),

    /// `LoopDBImporter.canHandle` returned false: not an SQLite file, or no
    /// `Habits`/`Repetitions` tables.
    #[error("{0} is not a Loop Habit Tracker database")]
    NotLoopDatabase(PathBuf),

    /// Upstream `HabitType.fromInt` throws `IllegalStateException`.
    #[error("habit {habit_id}: invalid habit type {value}")]
    InvalidHabitType { habit_id: i64, value: i32 },

    /// Upstream `NumericalHabitType.fromInt` throws `IllegalStateException`.
    #[error("habit {habit_id}: invalid target type {value}")]
    InvalidTargetType { habit_id: i64, value: i32 },

    /// A habit colour outside the 20-colour palette, met by the CSV export
    /// (upstream's `PaletteColor.toCsvColor` throws).
    #[error("habit {habit:?}: colour {value} is outside the palette")]
    InvalidColor { habit: String, value: i32 },

    /// A `Repetitions.timestamp` outside 1900-01-01..=2199-12-31. Upstream
    /// accepts any value; we reject the file (deviation io-5) because a wild
    /// date makes every per-day computation span billions of days.
    #[error("habit {habit_id}: repetition timestamp {timestamp} is out of range")]
    InvalidTimestamp { habit_id: i64, timestamp: i64 },

    /// A `Habits` row with a NULL `uuid` after migrating to v26. Upstream
    /// crashes with a NullPointerException in `HabitList.getByUUID`.
    #[error("habit {habit_id} has no uuid")]
    MissingUuid { habit_id: i64 },
}

pub type Result<T, E = Error> = std::result::Result<T, E>;
