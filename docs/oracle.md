# Differential oracle (T4)

The oracle runs **upstream uhabits-core itself** (Kotlin, JVM target, pinned at
`82c1ff28`) as ground truth and diffs our Rust port against it.

| Piece | Path | What it is |
|---|---|---|
| Harness | `tools/oracle-kotlin/` | A JVM-only Gradle (Kotlin Multiplatform, `jvm()` target) build that compiles upstream `uhabits-core/src/commonMain` + `jvmMain` straight from the `uhabits-upstream` flake input, plus a JSON Lines CLI. Upstream's own Gradle project, which includes Android, is never built. |
| Runner | `crates/oracle/` (`habits-oracle`, binary `oracle-diff`) | serde types for the harness JSON, proptest scenario strategies, the `Implementation` trait, comparison rules, minimiser, corpus tooling. |
| Corpus | `fixtures/oracle/` | Committed scenarios with the harness's raw answers, replayed by T1 without a JVM. |
| Nix | `nix/oracle.nix` | `packages.oracle-kotlin` (hermetic), `packages.oracle-diff`, `apps.oracle-kotlin`, `apps.oracle-diff`, `devShells.oracle`. |

## Running

```sh
# One scenario, by hand (batch mode: one JSON object per line, one answer per line)
echo '{"today":5503,"firstWeekday":2,"habits":[{"uuid":"a","originalEntries":[{"day":5503,"value":2}]}]}' \
  | nix run .#oracle-kotlin
nix run .#oracle-kotlin -- --pretty < request.json        # one request, pretty output

# T4: random scenarios through the harness, diffed against habits-domain
nix run .#oracle-diff -- diff --cases 10000 --seed 1
nix run .#oracle-diff -- --cases 1000                     # PLAN spelling; random seed, printed

# Corpus
nix run .#oracle-diff -- gen-corpus --cases 200 --seed 1 --out fixtures/oracle
nix run .#oracle-diff -- replay fixtures/oracle           # no JVM; what the T1 test does
nix run .#oracle-diff -- record --name my_case scenario.json   # hand-written scenario → fixtures/oracle/upstream/
nix run .#oracle-diff -- show fixtures/oracle/s1/00042.json.gz
```

`diff` options: `--impl default|domain|stub|self|self-mutant`, `--score-tol`
(default `1e-12`; `0` demands bit-exact scores), `--db-every N` (.db round
trips on every N-th case, default 10, 0 disables), `--start I`, `--show N`,
`--regressions DIR`, `--no-regressions`, `--shrink-budget N`,
`--allow-unimplemented`. `self` diffs the harness against a second harness JVM
(a determinism check); `self-mutant` is `self` with a planted bug (YES_AUTO
reported as NO), to exercise reporting, minimisation and regression files.

Exit codes: **0** every check matched; **1** mismatches or implementation
errors; **2** the run itself failed (harness, IO); **3** nothing mismatched but
some checks were unimplemented (`--allow-unimplemented` turns that into 0).

The harness is found via `--harness PATH` or `$ORACLE_HARNESS`; the
`oracle-diff` app sets the latter to the Nix-built `oracle-kotlin`.

## Harness protocol

JSON Lines on stdin, one response line per request on stdout, flushed after
each line, so one JVM serves any number of cases and a caller may also drive
it request by request. Upstream's stdout logging is redirected to stderr.
Parsing is strict: unknown keys are errors.

Determinism: `today` and the first weekday come from the request and are
installed with upstream's own `setToday` / `setFirstWeekday`; the JVM runs in
UTC with `Locale.US` (upstream's `format()` and therefore CSV numbers depend
on the default locale). Habit UUIDs come from the request (upstream's
`Habit()` would draw a random one); a missing `uuid` becomes
`"%032x".format(index + 1)`.

### Request

```jsonc
{
  "id": "17",              // optional, echoed back
  "op": "compute",         // compute (default) | csvExport | dbExport | dbImport | dbDump | info
  "today": 5503,           // LocalDate.daysSince2000 (2000-01-01 = 0); midnight delay already applied
  "firstWeekday": 2,       // pref_first_weekday: 1 = Sunday, 2 = Monday, ..., 7 = Saturday
  "habits": [Habit],       // compute/csvExport/dbExport: the habits; dbImport: the app's habits before importing
  "path": "/abs/x.db"      // dbExport: output; dbImport/dbDump: input
}
```

`Habit` uses upstream's field names (frequency flattened as in `HabitData`).
Missing fields take upstream `Habit()` defaults:

| Field | Type | Default | Upstream |
|---|---|---|---|
| `uuid` | string | `%032x` of index+1 | `uuid` |
| `name`, `question`, `description`, `category`, `unit` | string | `""` | same |
| `color` | int 0..=19 | 8 | `color.paletteIndex` |
| `type` | `YES_NO` \| `NUMERICAL` | `YES_NO` | `type` |
| `freqNum`, `freqDen` | int | 1, 1 | `Frequency(numerator, denominator)` |
| `targetType` | `AT_LEAST` \| `AT_MOST` | `AT_LEAST` | `targetType` |
| `targetValue` | double | 0.0 | `targetValue` |
| `archived` | bool | false | `isArchived` |
| `position` | int | 0 | `position` |
| `reminder` | `{hour, minute, days}` or null | null | `Reminder`; `days` = `WeekdayList.toInteger()` (bit 0 = Saturday) |
| `originalEntries` | `[{day, value, notes?}]` | `[]` | `Entry(date, value, notes)`; applied in order, a later entry replaces an earlier one on the same day |

Entry values: `SKIP = 3`, `YES_MANUAL = 2`, `YES_AUTO = 1`, `NO = 0`,
`UNKNOWN = -1`; numerical habits store amounts ×1000.

How the harness drives upstream, per op:

- **compute**: `MemoryModelFactory` + `MemoryHabitList`; each habit through
  `CreateHabitCommand`, its entries through `originalEntries.add`, then
  `recompute()`. Card states come from upstream's presenters
  (`core/ui/screens/habits/show/views/*`), called once per bucket the UI offers.
- **csvExport**: the same list, then `HabitsCSVExporter(habitList, habitList.toList())`
  (the list screen's "Export CSV": every habit, archived included).
- **dbExport**: a fresh app database (version 8, migrations 09–26, as
  `HabitsDatabaseOpener.onCreate`), `SQLModelFactory` + `SQLiteHabitList`,
  habits added in `position` order. The app's export is a byte copy of that file.
- **dbImport**: an in-memory app database holding the request's habits (added
  as in dbExport), then `LoopDBImporter.canHandle` + `importHabitsFromFile` on
  a **copy** of `path` (upstream migrates the imported file in place).
- **dbDump**: raw rows of every table, any schema version.

Harness SQLite connections run with `synchronous=OFF`, `journal_mode=MEMORY`
(each `SQLiteEntryList.add` is its own autocommit; with fsync, one import took
minutes). Statements and rows are upstream's.

### Response

```jsonc
{"id": "17", "op": "compute", "ok": true, "compute": { ... }}
{"id": "17", "op": "compute", "ok": false, "error": "IllegalStateException: ...\n    at ..."}
```

The payload sits under a key named after the op.

**`compute`** → `{"habits": [HabitResult]}`, in request order. Lists are
newest first unless noted; every `day` is `daysSince2000`.

| Key | Content | Upstream |
|---|---|---|
| `uuid` | | |
| `frequency` | `{numerator, denominator}` after normalisation | `habit.frequency` |
| `isCompletedToday`, `isEnteredToday` | bool | `Habit.isCompletedToday()`, `isEnteredToday()` |
| `computedEntries` | `[{day, value, notes?, completed}]` | `computedEntries.getKnown()` |
| `scores` | `{from, to, values}`: one value per day `from..=to`, newest first | the whole `ScoreList` (read from its internal map); `to` is always today + 30 |
| `streaks` | `[{start, end, length}]` | `StreakList`'s internal list right after `recompute` (before `getBest` re-sorts it) |
| `bestStreaks` | same | `streaks.getBest(10)` (`StreakCartPresenter`) |
| `overview` | `{scoreToday, scoreMonthDiff, scoreYearDiff, totalCount}`; scores are **f32** | `OverviewCardPresenter` |
| `scoreCard` | `[{bucketSize, days, values}]` for 1, 7, 31, 92, 365 | `ScoreCardPresenter.buildState` per spinner position; `(days[i], values[i])` is `Score(date, value)` |
| `barCard` | `[{bucketSize, days, values}]`: numerical 1, 7, 31, 92, 365; yes/no 7, 31, 92, 365 | `BarCardPresenter.buildState`; `groupedSum` |
| `frequencyCard` | `[{day, counts}]`, oldest month first; `counts[0]` = Saturday … `counts[6]` = Friday | `FrequencyCardPresenter` (`computeWeekdayFrequency`) |
| `targetCard` | `{values, targets, intervals}` | `TargetCardPresenter` |
| `historyCard` | `{today, firstWeekday, defaultSquare, series, notesIndicators}`; series runs from today back to the oldest computed entry | `HistoryCardPresenter` |

The card series are column-wise (`days` / `values`) only to keep the
committed corpus small.

**`csvExport`** → `{"files": [{name, content}]}` in zip order. Zip bytes are
not returned (entries carry wall-clock mtimes).

**`dbExport`** → `{"path", "dump": DbDump}`.

**`dbImport`** → `{"sourceVersion", "canHandle", "habits": [Habit + "id"]}`:
every habit of the app database afterwards, in `HabitList` order, with its row
id and `originalEntries` (newest first).

**`dbDump`** → `{"userVersion", "tables": {name: [row]}}`, rows ordered by
rowid, columns as stored (BLOBs as `"blob:<hex>"`).

**`info`** → `{"schemaVersion", "javaVersion", "kotlinVersion"}`. The runner
refuses a harness whose `schemaVersion` differs from
`habits_oracle::schema::SCHEMA_VERSION`; bump both on any incompatible change.

## Comparison rules

- Computed entries, completion, streaks, card integers and days, target card
  doubles, CSV text, `.db` import results: **exact**.
- f64 scores (`scores.values`, `scoreCard[*].values`): `|Δ| ≤ --score-tol`
  (default `1e-12`; `0` = bit-exact).
- `overview` f32 values: equal, or one f32 ulp apart when the score tolerance
  is non-zero (an f64 difference within tolerance can flip f32 rounding).
- Reports list the first 20 differences in a root-cause-first order (entries,
  then streaks, scores, cards) with the calendar day each one is about, e.g.
  `compute.habits[0].computedEntries[12].value (day 5490 = 2015-01-12, expected YES_AUTO): expected 1, got 0`.
- CSV: file names and order must match; the first differing line of each file
  is reported.
- `.db` round trips, judged by upstream's `LoopDBImporter` (every
  `--db-every` cases): **dbImport** = upstream's export imported by us must
  equal upstream importing its own export; **dbExport** = our export imported
  by upstream must equal the same.

A failing compute or CSV check is minimised (drop habits, delta-debug entries,
blank metadata, simplify frequency; each candidate re-checked through the
harness) and written to `fixtures/oracle/regressions/<op>-<hash>.json` with
the first difference in its `note`. T1 replays it from then on.

## Generated scenarios

`habits_oracle::strategy::scenario()` (also usable directly in proptests).
Case `i` of seed `S` is generated from a ChaCha RNG seeded with `(S, i)`, so
`gen-corpus` and `diff` agree, any single case can be regenerated, and the
corpus is reproducible for the proptest version in `Cargo.lock`.

- 1–3 habits; positions a permutation of `0..n` (as `SQLiteHabitList` keeps them).
- Frequencies as the edit UI produces them: 1/1, 1/X, X/7, X/30, X/Y (X < Y),
  legacy X/31; numerical 1/1, 1/7, 1/30, plus X/7 and X/30 (the numerical
  picker only sets the denominator).
- `AT_LEAST`/`AT_MOST`, targets including 0, integers, quarters, tenths, large values.
- Yes/no entries mix YES_MANUAL, NO, SKIP, UNKNOWN; numerical ones 0, whole
  units, arbitrary ×1000 amounts, sub-unit amounts, SKIP, UNKNOWN; notes with
  commas, quotes, newlines and non-ASCII.
- History spans up to 1100 days at densities from 3 % to every day; 1 habit in
  20 also has a few entries after today.
- `today` in 2005–2035, biased to the first/last days of weeks (for the chosen
  first weekday), months and years, and 29 February.
- Names, categories (including case and whitespace variants) and units that
  exercise CSV quoting, folder-name sanitising and list ordering.

## Corpus

- `fixtures/oracle/s1/NNNNN.json.gz`: `gen-corpus --cases 200 --seed 1`.
  Gzip'd compact JSON (mtime 0), about 1.7 MB in all. `compute` is recorded
  for every case and `csvExport` for every 4th (`runner::CSV_EVERY`); `diff`
  checks CSV on every case. `gen-corpus` replaces the directory's case files,
  and two runs produce identical bytes. The JSON inside depends only on the
  harness and the strategies; the gzip bytes also depend on flate2's backend,
  which Cargo feature unification can switch (`habits-io`'s `zip` selects
  zlib-rs), so a dependency change may rewrite every file with the same content.
- `fixtures/oracle/upstream/csv_export_test.json.gz`: upstream's
  `HabitsCSVExporterTest` fixture recorded with `record`. Its `csvExport` is
  byte-identical to upstream's `assets/test/csv_export/`.
- `fixtures/oracle/regressions/*.json`: minimised failures, pretty JSON.

Each case is `{schemaVersion, name, seed?, index?, note?, scenario, expected}`,
where `expected` maps op names to the harness's **raw** response lines.

T1 (`crates/oracle/tests/corpus.rs`, in `nix flake check`):
`every_case_parses_and_round_trips_the_harness_json` (typed parse of every
recorded response, re-serialised, must equal the raw JSON; scores end at
today + 30) and `corpus_replays_through_habits_domain` (every recorded check,
compared with the rules above; unimplemented counts as failure).

To regenerate after a harness or strategy change: rebuild, run `gen-corpus`
with the same arguments, re-record any `upstream/` cases, and commit the
result with the reason.

## The `Implementation` trait

```rust
pub trait Implementation {
    fn name(&self) -> &str;
    fn compute(&self, scenario: &Scenario) -> anyhow::Result<ComputeResult>;
    fn csv_export(&self, scenario: &Scenario) -> anyhow::Result<CsvExportResult>;     // default: Unimplemented
    fn db_export(&self, scenario: &Scenario, path: &Path) -> anyhow::Result<()>;       // default: Unimplemented
    fn db_import(&self, existing: &Scenario, path: &Path) -> anyhow::Result<DbImportResult>; // default: Unimplemented
}
```

`habits_oracle::domain::Domain` implements it with `habits-domain` and
`habits-io`, and `default_impl()` returns it:

- compute: `habits_domain::recompute(habit, entries, Clock)` and the `cards`
  presenters (`overview`, `score` per bucket, `bar` per bucket, `frequency`,
  `target`, `history`, `streaks`);
- csvExport: `habits_io::csv_export_files` over the habits in
  `list::display_order(ByPosition, ByNameAsc)`;
- dbExport / dbImport: `habits_io::export_loop_db` /
  `can_handle_loop_db` + `import_loop_db(..).apply(..)`, with the app
  database modelled as the harness builds it (positions renumbered in
  position order, row id = index + 1, result in `HabitList` order).

The module only maps types; a mismatch is a behaviour difference in the
crates under test, or a mapping bug here. A new implementation returns
`Unimplemented` (from `habits_oracle::implementation`) for ops it lacks; the
runner counts those separately.

## Nix

- `packages.oracle-kotlin` is **hermetic**: nixpkgs `gradle_8` (8.14) with the
  `fetchDeps` mitm-cache lockfile `tools/oracle-kotlin/deps.json`, Kotlin
  2.3.20 (upstream's version), runtime JDK 21 headless. After changing Gradle
  dependencies, refresh the lockfile from the repo root:

  ```sh
  $(nix build --no-link --print-out-paths .#oracle-kotlin.mitmCache.updateScript)
  ```

- Dependencies are upstream's `libs.versions.toml` versions for what the
  sources import: kotlinx-coroutines 1.10.1, kotlin-inject-runtime 0.9.0
  (compile-only), sqlite-jdbc 3.45.1.0 (upstream's test dependency;
  `JavaDatabaseOpener` needs it at runtime). Upstream also declares guava,
  opencsv, commons-codec, jsr305 and androidx.annotation for jvmMain, but no
  source imports them, so they are left out. The CLI adds
  kotlinx-serialization-json 1.9.0 (JSON trees only, no compiler plugin) and
  slf4j-nop.
- `nix develop .#oracle` has jdk, gradle, kotlin and sqlite, sets
  `UHABITS_SRC` to the pinned upstream tree and keeps Gradle's cache in
  `~/.cache/habits-clone/gradle`. There:
  `gradle -p tools/oracle-kotlin installHarness`, then
  `java -cp 'tools/oracle-kotlin/build/harness/lib/*' habits.oracle.MainKt`.

## Upstream quirks found while wiring this up

Computation:

1. **Scores run from the oldest computed entry to today + 30** (verified on
   every corpus case). `scores[d]` is 0.0 outside that range, so
   `OverviewCard`'s month/year diffs read 0.0 before the first entry.
2. **`Frequency` only normalises `num == den`** to 1/1. "num ≥ den → 1/1" is
   the edit dialog's rule (`FrequencyPickerDialog.onSaveClicked`), so an
   imported database can carry e.g. 3/2.
3. **The numerical frequency picker sets only the denominator** (1, 7 or 30);
   a numerator from an earlier yes/no frequency survives (3/7 numerical).
4. **Numerical SKIP is the value 3** (0.003 units) and UNKNOWN is -1.
   `computeWeekdayFrequency` (frequency card) sums raw values of the
   **original** entries, so SKIP adds 3 and UNKNOWN subtracts 1 there.
5. **Numerical completion is per period** (day, week from the first weekday,
   or month, by denominator), reduced by skipped days; when today's period
   has no entries and the target is met (AT_MOST, or target 0),
   `recomputeCompletion` inserts `Entry(today, UNKNOWN, completed = true)`.
   That entry shows as a DIMMED history square and makes `isCompletedToday` true.
6. Numerical computed entries are densified with UNKNOWN placeholders from
   the oldest original entry to today; yes/no computed entries drop UNKNOWN
   days without notes, and YES_AUTO overrides an explicit NO inside an interval.
7. **`StreakList.getBest` sorts the internal list in place** (the sorted
   sublist is a view), so the order of "all streaks" depends on whether
   `getBest` ran. The harness reads the list straight after `recompute`.
8. **Score card averages** come from `groupBy` (encounter order: newest first
   within a bucket) and Kotlin `average()` (sequential sum ÷ count), so the
   summation order matters for bit-exactness. Bucket 1 equals the daily scores.
9. **Overview values are `Float`**: scores are converted before subtracting.
10. `ScoreCard`/`BarCard`/`TargetCard` take the deprecated
    `firstWeekdayInt`, `FrequencyCard`/`HistoryCard` the `DayOfWeek`;
    `recomputeCompletion` reads the global `getFirstWeekday()`. All come from
    `pref_first_weekday`.
11. Target card periods: weeks per month = `monthLength / 7` (integer, so 4),
    quarter = 91 days / 13 weeks / 3 months, year = 52 weeks / 12 months /
    `yearLength` days; the daily target is `targetValue / denominator`.
12. Yes/no habits with frequency < 1 double numerator and denominator in the
    score window; numerical AT_MOST scores start at 1.0.
13. The score multiplier is `0.5.pow(sqrt(freq) / 13)` via `Math.pow`
    (HotSpot intrinsic here, bionic on Android); hence the 1e-12 tolerance.

Preferences: only the **first weekday** and the **midnight delay** (3 h,
folded into "today" by `computeToday`) affect computed data. Skip and
question-mark preferences change only the toggle cycle
(`Entry.nextToggleValue`); spinner preferences only pick a bucket (the oracle
returns all of them); sort orders apply to the list screen's filtered view,
not to the base list that CSV export iterates.

Files:

14. CSV numbers (`%.4f` scores, `%.1f` targets) use the **default locale**.
15. CSV export order is `HabitList` order: category (trimmed, lowercased,
    uncategorised first), then position, then name; the "Position" column and
    the `NNN` folder prefix are the 1-based index in that order, not
    `habit.position`. Folder names drop `[^ a-zA-Z0-9._-]`, are cut to 100
    characters, then trimmed.
16. The multi-habit `Scores.csv`/`Checkmarks.csv` span the oldest computed
    entry of any habit to today; with no entries at all they have only the header.
17. **`LoopDBImporter` migrates the file it imports in place.**
18. **Migration 24 makes UUIDs random**: `lower(hex(randomblob(16) || id))` is
    32 random hex digits followed by the hex of the decimal id's ASCII (id 15
    → `…3135`). Importing a pre-v24 file is therefore not deterministic, and
    its UUIDs are not 32 characters long. (`assets/test/loop.db` is v12.)
19. **Import merge**: an existing UUID gets `EditHabitCommand`, which copies
    every field **including `position`** verbatim, so positions can collide;
    new habits are appended with `position = list size`. Entries are written
    when value or notes differ from the current ones (missing reads as
    UNKNOWN with no notes) and never deleted, so a source UNKNOWN without
    notes is dropped for new habits.
20. Exported databases store `reminder_days = 0` when there is no reminder
    (migration 11's column default is 127). Databases the harness writes
    (JDBC) lack the `android_metadata` table Android adds to the app's file.
21. Upstream's `JavaResourceFile` resolves `assets/main/…` against the working
    directory, `JavaFileOpener` puts user files under `/tmp`, and
    `StandardLogging` prints to stdout; the harness replaces all three.
