# habits-io: Loop file formats

`crates/io` (package `habits-io`) reads and writes the files upstream Loop Habit Tracker (`isoron/uhabits` @ `82c1ff28`) exchanges with the outside world:

- the Loop `.db` backup (SQLite, schema version 26): import with merge by UUID, and export;
- the CSV export (a zip of CSV files).

It depends on `habits-domain` for the model types and on rusqlite (bundled SQLite) and zip. It holds no app state: storage, preferences and UI belong to other crates, so every function takes the data it needs and returns a value.

## API

### Loop `.db` import (upstream `LoopDBImporter`, `GenericImporter`)

```rust
pub fn can_handle_loop_db(path: &Path) -> bool;
pub fn import_loop_db(path: &Path, existing: &[(Habit, EntryList)]) -> Result<ImportPlan>;

pub struct ImportPlan { pub habits: Vec<HabitImport> }
pub struct HabitImport { pub change: HabitChange, pub entries: Vec<Entry> }
pub enum HabitChange { Create(Habit), Update(Habit) }
impl ImportPlan { pub fn apply(&self, habits: &mut Vec<(Habit, EntryList)>); }
```

- `existing` is the current habit list, each habit with its **original** (user-entered) entries.
- The plan lists, in file order, one step per `Habits` row:
  - `Create(habit)`: a new habit. Its `position` is already the list size at that point.
  - `Update(habit)`: replace every field of the habit with that UUID.
  - `entries`: the entries to write into that habit, in order. Each replaces whatever is stored on its date. Only entries that differ from the current value or notes are listed.
- **Apply the steps in order.** A later step can update a habit an earlier step created, when the file has duplicate UUIDs.
- `ImportPlan::apply` does exactly that on an in-memory list. It's the reference for storage code and is what the tests use.
- After applying, upstream recomputes the habits and re-sorts the list. Both are derived; callers do the same through `habits_domain::recompute`.
- Errors are all-or-nothing: on `Err`, no plan exists, so nothing is applied.
  - `Error::NotLoopDatabase`: upstream "file not recognized".
  - Anything else: upstream "import failed".

Lower-level pieces, all public:

- `is_sqlite3_file(path)`: upstream `isSQLite3File`, a 16-byte header check.
- `read_loop_db(path) -> Vec<LoopDbHabit { habit, entries }>`: the file's habits ordered by `position`, each with its repetitions newest first.
- `plan_import(&file, existing) -> ImportPlan`: the pure merge step.

The source file is never written to. It's opened read-only, copied into an in-memory database through SQLite's backup API, and the copy is migrated. Upstream migrates a temp copy in place; the Android UI copies the picked file into its cache dir first.

### Loop `.db` export

```rust
pub fn export_loop_db(path: &Path, habits: &[(Habit, EntryList)]) -> Result<()>;
pub fn build_loop_db(habits: &[(Habit, EntryList)]) -> Result<rusqlite::Connection>; // in memory
```

- Habits get ids `1..=n` in slice order and keep their `position` verbatim.
- Every stored entry (`EntryList::get_known()`) becomes a `Repetitions` row, oldest first, with its raw value and notes.
- The file is written to `<path>.tmp` and renamed over `path`.
- The file name is the caller's. Upstream uses `Loop Habits Backup YYYY-MM-DD HHmmss.db`.

### CSV export (upstream `HabitsCSVExporter`, `HabitList.writeCSV`)

```rust
pub fn csv_export_files(all_habits: &[(Habit, ComputedHabit)], selected: &[usize], today: LocalDate) -> Result<Vec<CsvFile>>;
pub fn write_csv_archive(all_habits: &[(Habit, ComputedHabit)], selected: &[usize], today: LocalDate) -> Result<Vec<u8>>;
pub fn write_habits_csv<'a>(habits: impl IntoIterator<Item = &'a Habit>) -> Result<String>;
pub fn csv_archive_file_name(today: LocalDate) -> String; // "Loop Habits CSV YYYY-MM-DD.zip"
```

- `all_habits` must be **in list order**: upstream iterates its sorted `HabitList` (category first, then the chosen order). That order gives the `NNN` folder prefixes and the `Position` column.
- Each habit carries its `ComputedHabit` from `habits_domain::recompute`. The writer computes nothing.
- `selected` holds indices into `all_habits`, in the order their columns appear in the combined files.
- `today` stands in for upstream's `getToday()`.
- `csv_export_files` fails only with `Error::InvalidColor`: a habit colour outside the 20-colour palette. Upstream's `toCsvColor` throws there and the export fails; a hand-made `.db` can import such a colour.

### Migrations

`habits_io::migrations`:

- `DATABASE_VERSION` (26) and `MIN_DATABASE_VERSION` (8).
- `migration_sql(v)`: the embedded upstream scripts `crates/io/migrations/09.sql`–`26.sql`, copied verbatim.
- `migrate_to(conn, target)`.
- `create_empty_database(conn)`.
- `open_empty_in_memory()`.
- `configure_connection(conn)`.
- `get_version` / `set_version`.

`habits_io::sql_parser::parse` is upstream's `SQLParser`.

## Upstream merge semantics

The source is `LoopDBImporter.importHabitsFromFile`, through `CreateHabitCommand`, `EditHabitCommand`, `SQLiteHabitList.copyTo` and `SQLiteEntryList.add`.

1. The file is migrated to v26, then its habits are read with `SELECT … FROM Habits ORDER BY position`. NULL columns take these defaults:

   | Column | NULL reads as |
   |---|---|
   | name, description, question, unit | `""` |
   | freq_num, freq_den | 1 |
   | color | 0 (a new habit defaults to 8) |
   | position, reminder_days, highlight, archived, type, target_type | 0 |
   | target_value | 0.0 |

   - The frequency normalises `num == den` to 1/1.
   - A reminder exists only if both hour and minute are non-NULL. `highlight` is ignored.
   - An invalid `type` or `target_type` makes upstream throw `IllegalStateException`. Here it's `Error::InvalidHabitType` or `Error::InvalidTargetType`.
2. For each habit, matched against the current list by UUID:
   - **No match: create.** Every field comes from the file except `position`, which `HabitList.add` sets to the current list size. New habits are appended in the file's position order.
   - **Match: edit.** Every field of the existing habit is overwritten, **`position` included, verbatim**. The reminder is cleared when the file has none.
     - Positions can therefore collide. Upstream renumbers them (`rebuildOrder`, by `ORDER BY position`) the next time `SQLiteHabitList` loads.
     - Positions are storage's business. In this project, M2 storage uses fractional positions.
   - **NULL uuid.** Upstream crashes with a NullPointerException in `MemoryHabitList.getByUUID`. Migration 24 gives every pre-v24 habit a UUID, so this only happens with hand-made files. Here it's `Error::MissingUuid`.
   - **Duplicate UUIDs within one file.** The first row creates (or edits) the habit. Each later row edits the same habit again and merges its entries into it.
3. Each habit's repetitions are read with `SELECT timestamp, value, notes FROM Repetitions WHERE habit = ? ORDER BY timestamp DESC`.
   - Rows with a NULL timestamp or value are skipped. NULL notes read as `""`.
   - The date is `LocalDate.fromUnixTime(timestamp)`, the timestamp floored to its UTC day.
   - The entry is written when its value **or** notes differ from what the habit currently has on that date. A missing entry counts as `UNKNOWN` with `""` notes.
   - Results:
     - **Existing entries on other dates are kept.** The merge never deletes.
     - Identical entries are not rewritten.
     - An `UNKNOWN` row without notes is never imported.
     - Two rows on the same day (non-midnight timestamps): the older timestamp is read last and wins.
4. Upstream then recomputes each habit and re-sorts the list.

Upstream's `ImportDataTask` commits even when the import throws halfway, so a failed upstream import leaves the habits handled before the failure. This port is atomic (see `docs/deviations.md`).

## Database version and migration runner

- `migrate_to` follows `Database.migrateTo`:
  - It reads `PRAGMA user_version`.
  - At or above the target, it does nothing.
  - Otherwise it runs each script from `current + 1` to the target. A script is split by `SQLParser`, each statement is prepared and stepped once, and `user_version` is set after every script.
- Versions below 8 have no scripts. They fail with `Error::UnsupportedDatabaseVersion`:
  - Upstream's core runner fails on the missing `NN.sql` resource.
  - The Android opener throws `UnsupportedDatabaseVersionException`.
- Files newer than 26 are rejected by `can_handle` (upstream's `canHandle` check), and import errors with `UnsupportedDatabaseVersion`.
- `configure_connection` makes bundled SQLite behave like Android's and sqlite-jdbc's builds:
  - **Foreign keys off.** libsqlite3-sys compiles them on by default. Migration 22 turns them on itself, which `Version22Test` relies on.
  - **Double-quoted string literals allowed.** Migrations 18 (`default ""`) and 23 (`set description = ""`) need them.
- The fixture files migrate step by step to 26: `loop.db` (v12, from the old ActiveAndroid era), `databases/021.db` and `databases/022.db`.

## The v26 schema

- A fresh database is built the way upstream builds one: `HabitsDatabaseOpener.onCreate` and `TestDatabaseHelper.createEmptyDatabase` set version 8, then run migrations 09–26.
- `SQLParser` collapses whitespace, and SQLite stores that collapsed text in `sqlite_master`. The schema text is pinned in `tests/migrations.rs`.
- `fresh_schema_matches_upstream_created_database` checks it against `databases/022.db`, which the upstream app created, once migrated:

```
CREATE TABLE Habits ( id integer primary key autoincrement, archived integer, color integer, description text, freq_den integer, freq_num integer, highlight integer, name text, position integer, reminder_hour integer, reminder_min integer , reminder_days integer not null default 127, type integer not null default 0, target_type integer not null default 0, target_value real not null default 0, unit text not null default "", question text, uuid text, category text not null default '')
CREATE TABLE Repetitions ( id integer primary key autoincrement, habit integer not null references habits(id), timestamp integer not null, value integer not null, notes text)
CREATE UNIQUE INDEX idx_repetitions_habit_timestamp on Repetitions( habit, timestamp)
CREATE TABLE Events ( id integer primary key autoincrement, timestamp integer, message text, server_id integer )
CREATE TABLE sqlite_sequence(name,seq)
```

- `user_version` is 26 and the journal mode is `delete` (upstream disables WAL).
- Rows are written with upstream's `HabitRepository` / `EntryRepository` insert statements (`SQLiteHabitList.copyFrom`):
  - no reminder gives `reminder_hour`/`reminder_min` NULL and `reminder_days` 0;
  - `highlight` is 0;
  - `archived` is 0/1;
  - `type` and `target_type` are the enum ints;
  - `timestamp` is UTC midnight in milliseconds;
  - numerical values are ×1000.
- Not written: Android's `android_metadata` table. The Android framework creates it whenever it opens a database (see `docs/deviations.md`).

## CSV format

Files, in zip order:

1. `Habits.csv`.
2. For each selected habit, `NNN Name/Scores.csv` then `NNN Name/Checkmarks.csv`.
3. `Scores.csv`.
4. `Checkmarks.csv`.

All entries are deflated UTF-8, with no directory entries.

- **Quoting** (`csvLine`): fields are joined with `,`. A field containing `,`, `"`, `\n` or `\r` is wrapped in `"`, with `"` doubled. Every line ends with `\n`.
- **`Habits.csv`**:
  - Header: `Position,Name,Type,Question,Description,FrequencyNumerator,FrequencyDenominator,Color,Unit,Target Type,Target Value,Archived?,Category`.
  - Position is `%03d` of the 1-based list index.
  - Type is `YES_NO`/`NUMERICAL`.
  - Color is the palette hex (`#aaaaaa` is lowercase, as upstream).
  - Unit, Target Type (`AT_LEAST`/`AT_MOST`) and Target Value (`%.1f`) are filled only for numerical habits.
  - Archived? is `true`/`false`.
- **Folder names**: `%03d` of the 1-based list index, a space, then the name with every character outside `[ a-zA-Z0-9._-]` removed, cut to 100 characters, trimmed, and a `/`.
- **`NNN Name/Checkmarks.csv`**: `Date,Value,Notes`, then every stored computed entry, newest first.
  - Value is `YES_MANUAL`, `YES_AUTO`, `NO`, `SKIP`, `UNKNOWN` or the raw integer.
  - Numerical amounts are ×1000. Because the formatting ignores the habit type, a numerical 0 prints `NO`, as upstream.
- **`NNN Name/Scores.csv`**: `Date,Score`, then one row per day from today back to the oldest computed entry (just today if there are none), score `%.4f`. Days without a score are 0.
- **Wide `Scores.csv` / `Checkmarks.csv`**:
  - Header: `Date`, the selected names, then an empty field.
  - One row per day from today back to the oldest computed entry of any selected habit. If none has entries, there are no rows.
  - Every cell, the date included, is followed by `,`.
- **Numbers** follow Java's `String.format`. It rounds **half up on the shortest round-trip decimal digits**, not on the exact binary value: `0.125` → `0.13`, `2.25` → `2.3`, `0.99995` → `1.0000`.
  - `java_format::format_fixed` reproduces this. It was checked against OpenJDK 17 and 21 on 200 000 random values with no differences.
  - The decimal point is always `.` (see `docs/deviations.md`).

`fixtures/upstream/csv_export/` holds upstream's golden output.

- Its files have no final newline, which the exporter always writes. Upstream's test compares `trimEnd().lines()`.
- Our tests compare byte for byte against the fixture plus one `\n`.

## Tests

`cargo nextest run -p habits-io`. Ported upstream tests are tracked in `docs/test-port-io.md`.

- `tests/migrations.rs`: `MigrationTest` and `Version22/23/26Test`; every fixture migrated; the schema compared with upstream's.
- `tests/loop_db_import.rs`: `ImportTest.testLoopDB` and `FileExtensionsTest`; the merge semantics above.
- `tests/loop_db_export.rs`: round trips (ours → ours, upstream fixtures → ours → ours), row layout, schema.
- `tests/repositories.rs`: the insert/read parts of `HabitRepositoryTest` and `EntryRepositoryTest`.
- `tests/csv_export.rs`:
  - The writer against `csv_export/`, using the computed data read back from the fixture's per-habit files, so `recompute` isn't needed.
  - `HabitListTest.testWriteCSV`.
  - Edge cases.
- `tests/csv_golden.rs`: `HabitsCSVExporterTest.testExportCSV` end to end through `habits_domain::recompute`. It's committed once the M1 algorithm track's `recompute` lands; run it with `cargo nextest run -p habits-io --test csv_golden`.
