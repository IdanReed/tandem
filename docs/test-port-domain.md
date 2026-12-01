# Upstream tests ported to `habits-domain`

Upstream is `uhabits-core/src/{commonTest,jvmTest}` @ `82c1ff28`. Ours live in `crates/domain/tests/` (one file per upstream class), and every row marked ported or adapted passes under `nix develop -c cargo nextest run -p habits-domain`.

Status values:

- **ported**: same inputs and assertions, translated mechanically (`habit.recompute()` → `FixtureHabit::recompute`, `habit.scores[d]` → `computed.score(d)`, globals → `Clock`).
- **adapted**: same intent and data, with an API difference noted (see `docs/deviations.md` where it touches behaviour).
- **N/A**: not this crate's job; the reason or owning track is given.

Upstream's `BaseUnitTest` setup (today = 2015-01-25, `HabitFixtures`) is `habits_domain::testing::{upstream_clock, HabitFixtures}`, behind the `testing` feature.

## Models

| Upstream | Ours | Status |
|---|---|---|
| `EntryListTest.testEmptyList` | `entry_list_test.rs::test_empty_list` | ported |
| `EntryListTest.testComputeBoolean` | `entry_list_test.rs::test_compute_boolean` | ported |
| `EntryListTest.testComputeNumericalDaily` | `entry_list_test.rs::test_compute_numerical_daily` | ported |
| `EntryListTest.testComputeNumericalWeekly` | `entry_list_test.rs::test_compute_numerical_weekly` | ported |
| `EntryListTest.testGroupByNumerical` | `entry_list_test.rs::test_group_by_numerical` | ported (upstream's default `firstWeekday` argument, Saturday, passed explicitly) |
| `EntryListTest.testGroupByBoolean` | `entry_list_test.rs::test_group_by_boolean` | ported (as above) |
| `EntryListTest.testAddFromInterval` | `entry_list_test.rs::test_add_from_interval` | ported |
| `EntryListTest.testSnapIntervalsTogether1` | `entry_list_test.rs::test_snap_intervals_together1` | ported |
| `EntryListTest.testSnapIntervalsTogether2` | `entry_list_test.rs::test_snap_intervals_together2` | ported |
| `EntryListTest.testBuildIntervals1` | `entry_list_test.rs::test_build_intervals1` | ported |
| `EntryListTest.testBuildIntervals2` | `entry_list_test.rs::test_build_intervals2` | ported |
| `EntryListTest.testBuildIntervals3` | `entry_list_test.rs::test_build_intervals3` | ported |
| `EntryListTest.testBuildIntervals4` | `entry_list_test.rs::test_build_intervals4` | ported |
| `EntryListTest.testWeekdayFrequency` | `entry_list_test.rs::test_weekday_frequency` | ported (`kotlin.random.Random(123)` reimplemented as `common::KotlinRandom`, XorWow) |
| `EntryTest.testNextValue` | `entry_test.rs::test_next_value` | ported |
| `ScoreTest.test_compute_withDailyHabit` | `score_test.rs::test_compute_with_daily_habit` | ported |
| `ScoreTest.test_compute_withNonDailyHabit` | `score_test.rs::test_compute_with_non_daily_habit` | ported |
| `YesNoScoreListTest.test_getValue` | `score_list_test.rs::yes_no_score_list_test::test_get_value` | ported |
| `YesNoScoreListTest.test_getValueWithSkip` | `…::yes_no_score_list_test::test_get_value_with_skip` | ported |
| `YesNoScoreListTest.test_getValueWithSkip2` | `…::yes_no_score_list_test::test_get_value_with_skip2` | ported |
| `YesNoScoreListTest.test_skipDoesNotAffectNonDailyScore` | `…::yes_no_score_list_test::test_skip_does_not_affect_non_daily_score` | ported |
| `YesNoScoreListTest.test_imperfectNonDaily` | `…::yes_no_score_list_test::test_imperfect_non_daily` | ported |
| `YesNoScoreListTest.test_irregularNonDaily` | `…::yes_no_score_list_test::test_irregular_non_daily` | ported |
| `YesNoScoreListTest.shouldAchieveHighScoreInReasonableTime` | `…::yes_no_score_list_test::should_achieve_high_score_in_reasonable_time` | ported |
| `YesNoScoreListTest.test_recompute` | `…::yes_no_score_list_test::test_recompute` | ported |
| `YesNoScoreListTest.test_addThenRemove` | `…::yes_no_score_list_test::test_add_then_remove` | ported |
| `NumericalAtLeastScoreListTest.test_withZeroTarget` | `…::numerical_at_least_score_list_test::test_with_zero_target` | ported |
| `NumericalAtLeastScoreListTest.test_getValue` | `…::numerical_at_least_score_list_test::test_get_value` | ported |
| `NumericalAtLeastScoreListTest.test_recompute` | `…::numerical_at_least_score_list_test::test_recompute` | ported |
| `NumericalAtLeastScoreListTest.shouldAchieveHighScoreInReasonableTime` | `…::numerical_at_least_score_list_test::should_achieve_high_score_in_reasonable_time` | ported |
| `NumericalAtLeastScoreListTest.shouldAchieveComparableScoreToProgress` | `…::numerical_at_least_score_list_test::should_achieve_comparable_score_to_progress` | ported |
| `NumericalAtLeastScoreListTest.overeachievingIsntRelevant` | `…::numerical_at_least_score_list_test::overeachieving_isnt_relevant` | ported |
| `NumericalAtLeastScoreListWithSkipTest.test_getValue` | `…::numerical_at_least_score_list_with_skip_test::test_get_value` | ported |
| `NumericalAtLeastScoreListWithSkipTest.skipsShouldNotAffectScore` | `…::numerical_at_least_score_list_with_skip_test::skips_should_not_affect_score` | ported |
| `NumericalAtMostScoreListTest.test_withZeroTarget` | `…::numerical_at_most_score_list_test::test_with_zero_target` | ported |
| `NumericalAtMostScoreListTest.test_getValue` | `…::numerical_at_most_score_list_test::test_get_value` | ported |
| `NumericalAtMostScoreListTest.test_recompute` | `…::numerical_at_most_score_list_test::test_recompute` | ported |
| `NumericalAtMostScoreListTest.shouldAchieveComparableScoreToProgress` | `…::numerical_at_most_score_list_test::should_achieve_comparable_score_to_progress` | ported |
| `NumericalAtMostScoreListTest.undereachievingIsntRelevant` | `…::numerical_at_most_score_list_test::undereachieving_isnt_relevant` | ported |
| `NumericalAtMostScoreListTest.overeachievingIsntRelevant` | `…::numerical_at_most_score_list_test::overeachieving_isnt_relevant` | ported |
| `StreakListTest.testGetBest` | `streak_list_test.rs::test_get_best` | ported |
| `StreakListTest.testGetBest_withUnknowns` | `streak_list_test.rs::test_get_best_with_unknowns` | ported |
| `StreakListTest.testGetBest_skipDoesNotBreakNumericalAtLeastStreak` | `streak_list_test.rs::test_get_best_skip_does_not_break_numerical_at_least_streak` | ported |
| `WeekdayListTest.test` | `weekday_list_test.rs::test` | ported |
| `WeekdayListTest.testEmpty` | `weekday_list_test.rs::test_empty` | ported |
| `WeekdayListTest.testWeekdayList_IntConstructor_toString` | `weekday_list_test.rs::test_weekday_list_int_constructor_to_string` | ported |
| `WeekdayListTest.testWeekdayList_BooleanArrayConstructor_toString` | `weekday_list_test.rs::test_weekday_list_boolean_array_constructor_to_string` | ported |
| `HabitTest.testUuidGeneration` | — | N/A: `Habit::new` takes the uuid; generating one needs randomness, which the pure domain doesn't have (the M2 core supplies it). |
| `HabitTest.test_copyAttributes` | `habit_test.rs::test_copy_attributes` | ported |
| `HabitTest.test_hasReminder` | `habit_test.rs::test_has_reminder` | ported |
| `HabitTest.test_isCompleted` | `habit_test.rs::test_is_completed` | ported |
| `HabitTest.test_isEntered` | `habit_test.rs::test_is_entered` | ported |
| `HabitTest.test_isCompleted_numerical` | `habit_test.rs::test_is_completed_numerical` | ported |
| `HabitTest.testURI` | — | N/A: Android `content://` URI built from the SQLite row id. |
| `HabitMatcherTest.testSearch` | `habit_matcher_test.rs::test_search` | ported |
| `FrequencyTest` | — | N/A: no such test upstream @ `82c1ff28`. `Frequency` is covered by `models::tests::frequency_normalises` and the score tests. |

## Habit list (`models/HabitListTest.kt`)

Upstream's `MemoryHabitList` is a mutable, observable container with filtered sub-lists. Ours is a `Vec` in list order plus the `list` module's functions, with orders passed explicitly and errors returned as `ReorderError` (deviation domain-2). Upstream ids (insertion indices) map to uuids.

| Upstream | Ours | Status |
|---|---|---|
| `HabitListTest.testSize` | `habit_list_test.rs::test_size` | adapted (filtered lists via `list::filter`) |
| `HabitListTest.testGetByPosition` | `habit_list_test.rs::test_get_by_position` | adapted (as above) |
| `HabitListTest.testGetById` | — | N/A: row ids belong to storage; identity here is the uuid and lookup is a plain `iter().find`. |
| `HabitListTest.testGetById_withInvalidId` | — | N/A: as above. |
| `HabitListTest.testOrdering` | `habit_list_test.rs::test_ordering` | adapted (each order change is a `list::sort` call, as the setters resort) |
| `HabitListTest.testReorder` | `habit_list_test.rs::test_reorder` | adapted (`list::reorder`) |
| `HabitListTest.testReorder_withInvalidArguments` | `habit_list_test.rs::test_reorder_with_invalid_arguments` | adapted (`Err(NotInList)` for `IllegalArgumentException`) |
| `HabitListTest.testMoveBefore_beforeFirst` | `habit_list_test.rs::test_move_before_before_first` | adapted (`list::move_before`) |
| `HabitListTest.testMoveAfter_afterLast` | `habit_list_test.rs::test_move_after_after_last` | adapted (`list::move_after`) |
| `HabitListTest.testMoveBefore_pastNonAdjacent` | `habit_list_test.rs::test_move_before_past_non_adjacent` | adapted |
| `HabitListTest.testMoveAfter_pastNonAdjacent` | `habit_list_test.rs::test_move_after_past_non_adjacent` | adapted |
| `HabitListTest.testMoveBefore_hiddenItemsPresent` | `habit_list_test.rs::test_move_before_hidden_items_present` | adapted |
| `HabitListTest.testMoveAfter_hiddenItemsPresent` | `habit_list_test.rs::test_move_after_hidden_items_present` | adapted |
| `HabitListTest.testMoveBefore_onSortedList` | `habit_list_test.rs::test_move_before_on_sorted_list` | adapted (`Err(NotManualOrder)` for `IllegalStateException`) |
| `HabitListTest.testMoveBefore_invalidArguments` | `habit_list_test.rs::test_move_before_invalid_arguments` | adapted (`Err(NotInList)` / `Err(SameHabit)`) |
| `HabitListTest.testOrder_inherit` | — | N/A: there are no list objects to inherit orders; every call takes the orders. |
| `HabitListTest.testWriteCSV` | — | N/A: CSV export is `habits-io` (`docs/test-port-io.md`). |
| `HabitListTest.testAdd` | — | N/A: row-id assignment by `MemoryHabitList.add`. |
| `HabitListTest.testGetFiltered_snapshotSemantics` | — | N/A: `list::filter` returns a new `Vec` of borrows, so a snapshot by construction (and the parent can't change while it is held). |
| `HabitListTest.testGetFiltered_doesNotSubscribeToParentObservable` | — | N/A: no observables. |
| `HabitListTest.testGetFiltered_nullMatcherMatchesAll` | `habit_list_test.rs::test_get_filtered_null_matcher_matches_all` | adapted (`HabitMatcher::all()` is upstream's null filter) |
| `HabitListTest.testAdd_withFilteredList` | — | N/A: a filtered view is `Vec<&T>`; mutating it doesn't compile. |
| `HabitListTest.testRemove_onFilteredList` | — | N/A: as above. |
| `HabitListTest.testReorder_onFilteredList` | — | N/A: as above (`reorder` needs `&mut Vec<T: ListHabitMut>`). |
| `HabitListTest.testReorder_onSortedList` | `habit_list_test.rs::test_reorder_on_sorted_list` | adapted (`Err(NotManualOrder)`) |

## List screen (`ui/screens/habits/list/*Test.kt`)

| Upstream | Ours | Status |
|---|---|---|
| `ListHabitsPresenterTest.testBuildState` | `list_habits_presenter_test.rs::test_build_state` | adapted (rows carry the uuid instead of the row id; no theme). The exact score literals (`0.05192248566082858`, …) match bit for bit. |
| `ListHabitsMenuBehaviorTest.testOnSortByColor` | `list_habits_menu_behavior_test.rs::test_on_sort_by_color` | adapted (the mocked adapter's orders are a `SortOrder`) |
| `ListHabitsMenuBehaviorTest.testOnSortManually` | `list_habits_menu_behavior_test.rs::test_on_sort_manually` | adapted (as above) |
| `ListHabitsMenuBehaviorTest.testOnSortScore` | `list_habits_menu_behavior_test.rs::test_on_sort_score` | adapted (as above) |
| `ListHabitsMenuBehaviorTest.testOnSortName` | `list_habits_menu_behavior_test.rs::test_on_sort_name` | adapted (as above) |
| `ListHabitsMenuBehaviorTest.testOnSortStatus` | `list_habits_menu_behavior_test.rs::test_on_sort_status` | adapted (as above) |
| `ListHabitsMenuBehaviorTest.testOnSortStatusToggle` | `list_habits_menu_behavior_test.rs::test_on_sort_status_toggle` | adapted (as above; "secondary not set" = unchanged) |
| `ListHabitsMenuBehaviorTest.testOnSearchQueryChanged` | `list_habits_menu_behavior_test.rs::test_on_search_query_changed` | adapted (the matcher it builds: `HabitMatcher::for_list_screen`) |
| `ListHabitsMenuBehaviorTest.testInitialFilter`, `testOnToggleShowArchived`, `testOnToggleShowCompleted` | — | N/A: preference persistence and screen refresh, M2 core (B1). The filter they build is `HabitMatcher::for_list_screen`, covered by `list_test.rs::matcher_hides_completed_and_entered_habits`. |
| `ListHabitsMenuBehaviorTest.testOnViewAbout`, `testOnViewFAQ`, `testOnViewSettings`, `testOnToggleNightMode` | — | N/A: navigation and theme effects, M2 core (B1). |
| `ListHabitsBehaviorTest` (13 tests) | — | N/A: commands, export task, confetti, bug report and first-run flow, M2 core (B1). |
| `ListHabitsSelectionMenuBehaviorTest` (13 tests) | — | N/A: multi-select actions via commands, M2 core (B1). |
| `HintListTest`, `HintPresenterTest` | — | N/A: intro hints with preferences, M2 core (B1). |

## Dates (`platform/gui/DatesTest.kt`)

| Upstream | Ours | Status |
|---|---|---|
| `DatesTest.testDatesBefore2000` | `dates_test.rs::test_dates_before2000` | ported |
| `DatesTest.testDayOfWeekBefore2000` | `dates_test.rs::test_day_of_week_before2000` | ported |
| `DatesTest.testFromUnixTimeBefore2000` | `dates_test.rs::test_from_unix_time_before2000` | ported |
| `DatesTest.testGetWeekdaySequence` | `dates_test.rs::test_get_weekday_sequence` | ported |
| `DatesTest.testCountWeekdayOccurrencesInMonth` | `dates_test.rs::test_count_weekday_occurrences_in_month` | ported |
| `DatesTest.testStartOfWeek` | `dates_test.rs::test_start_of_week` | ported |
| `DatesTest.testStartOfMonth` | `dates_test.rs::test_start_of_month` | ported |
| `DatesTest.testStartOfQuarter` | `dates_test.rs::test_start_of_quarter` | ported |
| `DatesTest.testStartOfYear` | `dates_test.rs::test_start_of_year` | ported |
| `DatesTest.testToCSVString` | `dates_test.rs::test_to_csv_string` | ported |
| `DatesTest.testComparisons` | `dates_test.rs::test_comparisons` | ported |
| `DatesTest.testGetTodayBeforeSetTodayThrows` | — | N/A: there is no global "today"; every function takes a `Clock`. |
| `DatesTest.testSetTodayUpdatable` | — | N/A: as above. |
| `DatesTest.testComputeTodayReturnsSensibleDate` | — | N/A: reading the system clock and time zone is the M2 core's Time effect. |

## Detail screen cards (`ui/screens/habits/show/`, `ui/views/`)

Upstream has no presenter tests. `cards_test.rs` instead pins, for each `HabitFixtures` habit, values produced by upstream's own `*CardPresenter.buildState` code compiled from `82c1ff28` and run on the JVM (overview, score card, target, history squares and notes, bar card, streaks), plus upstream `toShortString` outputs.

| Upstream | Ours | Status |
|---|---|---|
| `ShowHabitMenuPresenterTest` | — | N/A: edit/export menu actions, M2 core (B1). |
| `BarChartTest` (4 tests) | — | N/A: canvas rendering compared to PNGs; the shells draw (screenshot parity is T5). |
| `HistoryChartTest` (8 tests) | — | N/A: as above; `testClick`/`testLongClick` map pixel coordinates to dates, which is view geometry. |
| `platform/gui/CanvasTest` | — | N/A: canvas rendering. |

## Other upstream tests (not this crate)

| Upstream | Status |
|---|---|
| `io/HabitsCSVExporterTest`, `io/ImportTest`, `database/*` (incl. `Version22/23/26Test`, `SQLParserTest`, `EntryRepositoryTest`, `HabitRepositoryTest`), `platform/io/{DatabaseTest,DatabaseQueryHelpersTest,MigrationTest,FilesTest,ZipTest,StringsTest}`, `models/sqlite/*`, `utils/FileExtensionsTest` | N/A: file formats and SQLite, `habits-io` (`docs/test-port-io.md`). |
| `commands/*Test` (10 classes), `preferences/PreferencesTest`, `ui/widgets/WidgetBehaviorTest`, `platform/utils/StringUtilsTest` | N/A: commands, preferences and widgets, M2 core (B1). |
| `platform/time/LocalDateFormatterTest`, jvmTest `JavaLocalDateFormatterTest`, `DateUtilsTest` | N/A: localized names and the platform clock, M2 core / shells. |
| jvmTest `ReminderSchedulerTest`, `MidnightTimerTest` | N/A: reminders and timers, M2 core (B1). |
| `tasks/CoroutineTaskRunnerTest` | N/A: Kotlin coroutine plumbing. |

## Tests of our own (no upstream counterpart)

- `src/jvm.rs`: Java `Math.max/min`, `Double.compare`, UTF-16 string order, Kotlin `trim` and case-insensitive `contains`, `String.format("%.Nf")`, and `pow_half` against HotSpot bits, including every entry of the exception table.
- `src/time.rs`, `src/models.rs`: date round trips and value-type invariants from the contract commit.
- `cards_test.rs`: JVM-checked card values (above) and `ShowHabitCards` assembly.
- `list_test.rs`: completed/entered/reminder/archived filters, upstream's score and status comparators, `display_order`, `score_on`, the sort toggles and `build_list_state`'s tie-breaking.
