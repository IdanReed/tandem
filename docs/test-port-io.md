# Upstream IO tests ported to `habits-io`

Upstream is `uhabits-core/src/commonTest` @ `82c1ff28`. Ours live in `crates/io`.

Status values:

- **ported**: same assertions.
- **adapted**: same intent, with the API difference noted.
- **pending**: written, waiting on another track.
- **out of scope**: see PLAN.md §0 or the note.

## Loop `.db` import (`io/ImportTest.kt`, `utils/FileExtensionsTest.kt`)

| Upstream | Ours | Status |
|---|---|---|
| `ImportTest.testLoopDB` | `tests/loop_db_import.rs::import_test_loop_db` | ported (the list order is upstream's category-then-position sort, done in the test helper) |
| `ImportTest.testHabitBullCSV`, `testHabitBullCSV2`, `testHabitBullCSV3`, `testHabitBullCSV4` | — | out of scope (HabitBull importer) |
| `ImportTest.testRewireDB` | — | out of scope (Rewire importer) |
| `ImportTest.testTickmateDB` | — | out of scope (Tickmate importer) |
| `FileExtensionsTest.testIsSQLite3File` | `tests/loop_db_import.rs::file_extensions_test_is_sqlite3_file` | ported |

## Migrations (`platform/io/MigrationTest.kt`, `database/migrations/Version2{2,3,6}Test.kt`, `database/SQLParserTest.kt`)

| Upstream | Ours | Status |
|---|---|---|
| `MigrationTest.testMigrateFromScratch` | `tests/migrations.rs::migration_test_migrate_from_scratch` | ported |
| `MigrationTest.testMigrateIdempotent` | `tests/migrations.rs::migration_test_migrate_idempotent` | ported (also checks the schema is unchanged) |
| `Version22Test.testKeepValidReps` | `tests/migrations.rs::version22_keep_valid_reps` | ported |
| `Version22Test.testRemoveRepsWithInvalidId` | `tests/migrations.rs::version22_remove_reps_with_invalid_id` | ported |
| `Version22Test.testDisallowNewRepsWithInvalidRef` | `tests/migrations.rs::version22_disallow_new_reps_with_invalid_ref` | ported |
| `Version22Test.testRemoveRepetitionsWithNullTimestamp` | `tests/migrations.rs::version22_remove_repetitions_with_null_timestamp` | ported |
| `Version22Test.testDisallowNullTimestamp` | `tests/migrations.rs::version22_disallow_null_timestamp` | ported |
| `Version22Test.testRemoveRepetitionsWithNullHabit` | `tests/migrations.rs::version22_remove_repetitions_with_null_habit` | ported |
| `Version22Test.testDisallowNullHabit` | `tests/migrations.rs::version22_disallow_null_habit` | ported |
| `Version22Test.testRemoveDuplicateRepetitions` | `tests/migrations.rs::version22_remove_duplicate_repetitions` | ported |
| `Version22Test.testDisallowNewDuplicateTimestamps` | `tests/migrations.rs::version22_disallow_new_duplicate_timestamps` | ported |
| `Version23Test.testMigrateTo23CreatesQuestionColumn` | `tests/migrations.rs::version23_creates_question_column` | ported |
| `Version23Test.testMigrateTo23MovesDescriptionToQuestionColumn` | `tests/migrations.rs::version23_moves_description_to_question_column` | ported |
| `Version23Test.testMigrateTo23SetsDescriptionToNull` | `tests/migrations.rs::version23_sets_description_to_blank` | ported (upstream's name says null; its assertion, kept here, is `""`) |
| `Version26Test.testMigrateTo26CreatesCategoryColumn` | `tests/migrations.rs::version26_creates_category_column` | ported |
| `Version26Test.testMigrateTo26DefaultsExistingRowsToBlank` | `tests/migrations.rs::version26_defaults_existing_rows_to_blank` | ported |
| `SQLParserTest.testBasicParsing` | `src/sql_parser.rs::tests::basic_parsing` | ported |
| `SQLParserTest.testCommentStripping` | `src/sql_parser.rs::tests::comment_stripping` | ported |
| `SQLParserTest.testQuotedStrings` | `src/sql_parser.rs::tests::quoted_strings` | ported |
| `SQLParserTest.testEmptyInput` | `src/sql_parser.rs::tests::empty_input` | ported |

## Repositories (`database/HabitRepositoryTest.kt`, `database/EntryRepositoryTest.kt`)

Only the insert and read paths are IO: the exporter inserts and the importer reads. Update, delete and raw SQL are device-storage operations, and M2's store crate owns them.

| Upstream | Ours | Status |
|---|---|---|
| `HabitRepositoryTest.testInsertAndFindAll` | `tests/repositories.rs::habit_repository_insert_and_find_all` | ported (`findAll` is `load_habits`) |
| `HabitRepositoryTest.testNullableFields` | `tests/repositories.rs::habit_repository_nullable_fields` | adapted (the insert/read half; the update half is storage) |
| `HabitRepositoryTest.testFindAllOrderedByPosition` | `tests/repositories.rs::habit_repository_find_all_ordered_by_position` | ported |
| `HabitRepositoryTest.testAllFieldsSurviveRoundTrip` | `tests/repositories.rs::habit_repository_all_fields_survive_round_trip` | ported |
| `HabitRepositoryTest.testUpdate`, `testDelete`, `testExecSQL` | — | out of scope (device storage, M2) |
| `EntryRepositoryTest.testInsertAndFindAll` | `tests/repositories.rs::entry_repository_insert_and_find_all` | adapted (rows are `Entry` with a `LocalDate`, so the timestamps are UTC midnights instead of arbitrary milliseconds; same newest-first order and notes check) |
| `EntryRepositoryTest.testIsolationBetweenHabits` | `tests/repositories.rs::entry_repository_isolation_between_habits` | ported |
| `EntryRepositoryTest.testAllFieldsSurviveRoundTrip` | `tests/repositories.rs::entry_repository_all_fields_survive_round_trip` | adapted (as above) |
| `EntryRepositoryTest.testDeleteByHabitIdAndTimestamp`, `testDeleteByHabitId` | — | out of scope (device storage, M2) |
| `SQLiteHabitListTest.*`, `SQLiteEntryListTest.*` | — | out of scope (the SQLite-backed live list is device storage, M2) |

## CSV export (`io/HabitsCSVExporterTest.kt`, `models/HabitListTest.kt`)

| Upstream | Ours | Status |
|---|---|---|
| `HabitsCSVExporterTest.testExportCSV` | `tests/csv_golden.rs::export_csv_matches_upstream_files`, `::export_csv_archive_matches_upstream_files` | **pending** `habits_domain::recompute` (A-algo). Stricter than upstream: byte for byte, with the final newline, instead of `trimEnd().lines()`. |
| (writer half of the above) | `tests/csv_export.rs::writer_reproduces_upstream_csv_export`, `::archive_holds_the_same_files` | ours: the same 15 golden files byte for byte, fed the computed data read back from the fixture, so it runs before `recompute` exists |
| `HabitListTest.testWriteCSV` | `tests/csv_export.rs::habit_list_test_write_csv` | ported (the list order, which upstream's sort decides, is passed in) |

## Ours, beyond upstream

- Merge semantics: `tests/loop_db_import.rs` covers overwrite and merge, append positions, duplicate UUIDs, NULL uuid, invalid types, NULL defaults, non-midnight timestamps, UNKNOWN rows, can-handle cases, and leaving the file untouched.
- Export: `tests/loop_db_export.rs` covers round trips, upstream fixtures round-tripped, row layout, the schema against the upstream-created 022.db, atomic replace, and failure cleanup.
- Migrations: `tests/migrations.rs` covers every fixture to v26, `loop.db` v12 data, the pinned schema, versions below 8 and above 26, and intermediate targets.
- Java number formatting: `src/java_format.rs` unit tests, with expected values taken from the JDK.
- CSV edge cases: `tests/csv_export.rs`.
