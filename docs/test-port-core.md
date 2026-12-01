# Upstream tests ported to the Crux app (`habits-core`, B1)

Upstream is `uhabits-core/src/{commonTest,jvmTest}` @ `82c1ff28`. Ours live in `crates/core/src/tests/` (one file per upstream class) and `crates/core/src/prefs.rs`. Every row marked ported or adapted passes under `nix develop -c cargo nextest run -p habits-core`.

The pure builders (detail cards, widgets, reminders, `WidgetBehavior` actions) are B4's and tracked in `docs/test-port-views.md`; the list filtering and ordering are the domain's (`docs/test-port-domain.md`). This table covers the behaviour the app owns: commands, screen behaviours, preferences and hints.

Status values:

- **ported**: same inputs and assertions. Upstream's mocks become the fake shell in `tests/harness.rs`: a mocked `Screen` call is a view-model or effect assertion, `commandRunner.run(cmd)` is a stamped local edit, `habitList.getByPosition` is the display order.
- **adapted**: same intent and data, with an API difference noted (deviations are in `docs/deviations.md`, `core-*`).
- **N/A**: not this crate's job, or not in scope; the reason is given.

## List screen (`ui/screens/habits/list/`)

| Upstream | Ours (`tests/`) | Status |
|---|---|---|
| `ListHabitsBehaviorTest.testOnEdit` | `list_habits_behavior_test::test_on_edit` | ported (the number popup shows "0.1"; picking 100 stores 100 000) |
| `ListHabitsBehaviorTest.testOnExportCSV` | `list_habits_behavior_test::test_on_export_csv` | adapted (the archive is `Io::ExportCsv`, one zip in `<files>/CSV/`, then `Platform::ShareFile`) |
| `ListHabitsBehaviorTest.testOnExportCSV_fail` | `list_habits_behavior_test::test_on_export_csv_fail` | adapted (an `Io` failure shows "Failed to export data.") |
| `ListHabitsBehaviorTest.testOnHabitClick` | `list_habits_behavior_test::test_on_habit_click` | ported (the Detail route) |
| `ListHabitsBehaviorTest.testReorderHabit` | `list_habits_behavior_test::test_reorder_habit` | adapted (drag-and-drop row indices; order keys) |
| `ListHabitsBehaviorTest.testReorderHabit_crossCategory` | `list_habits_behavior_test::test_reorder_habit_cross_category` | adapted (as above; categories set through the selection menu) |
| `ListHabitsBehaviorTest.testReorderHabit_refIdNull_categoryOnly` | `list_habits_behavior_test::test_reorder_habit_ref_id_null_category_only` | adapted (the `Reorder` mutation with no reference) |
| `ListHabitsBehaviorTest.testOnRenameCategory` | `list_habits_behavior_test::test_on_rename_category` | ported (long-press on the header, the prefilled text input) |
| `ListHabitsBehaviorTest.testOnRepairDB` | — | N/A: `DeviceStore` owns the schema; there is no repair action (deviation core-6). |
| `ListHabitsBehaviorTest.testOnSendBugReport` | — | N/A: bug reports aren't in scope (PLAN §5; deviation core-6). |
| `ListHabitsBehaviorTest.testOnStartup_firstLaunch` | `list_habits_behavior_test::test_on_startup_first_launch` | ported (first run off, last hint (-1, today), the Intro route; persisted) |
| `ListHabitsBehaviorTest.testOnStartup_notFirstLaunch` | `list_habits_behavior_test::test_on_startup_not_first_launch` | ported (launch count incremented and persisted) |
| `ListHabitsBehaviorTest.testOnToggle` | `list_habits_behavior_test::test_on_toggle` | ported (a long press toggles YES_MANUAL → NO) |
| `ListHabitsMenuBehaviorTest.testInitialFilter` | `list_habits_menu_behavior_test::test_initial_filter` | adapted (the filter is observed through the rows) |
| `ListHabitsMenuBehaviorTest.testOnSortByColor` | `list_habits_menu_behavior_test::test_on_sort_by_color` | adapted (also: persisted, menu arrow) |
| `ListHabitsMenuBehaviorTest.testOnSortManually` | `list_habits_menu_behavior_test::test_on_sort_manually` | adapted |
| `ListHabitsMenuBehaviorTest.testOnSortScore` | `list_habits_menu_behavior_test::test_on_sort_score` | adapted |
| `ListHabitsMenuBehaviorTest.testOnSortName` | `list_habits_menu_behavior_test::test_on_sort_name` | adapted |
| `ListHabitsMenuBehaviorTest.testOnSortStatus` | `list_habits_menu_behavior_test::test_on_sort_status` | adapted (the secondary order is set and persisted) |
| `ListHabitsMenuBehaviorTest.testOnSortStatusToggle` | `list_habits_menu_behavior_test::test_on_sort_status_toggle` | adapted (the secondary order is not written) |
| `ListHabitsMenuBehaviorTest.testOnToggleShowArchived` | `list_habits_menu_behavior_test::test_on_toggle_show_archived` | adapted (pref persisted, rows refiltered, menu check) |
| `ListHabitsMenuBehaviorTest.testOnToggleShowCompleted` | `list_habits_menu_behavior_test::test_on_toggle_show_completed` | adapted (as above) |
| `ListHabitsMenuBehaviorTest.testOnViewAbout` | `list_habits_menu_behavior_test::test_on_view_about` | ported (the About route) |
| `ListHabitsMenuBehaviorTest.testOnViewFAQ` | `list_habits_menu_behavior_test::test_on_view_faq` | ported (`Platform::OpenUrl` of upstream's help URL) |
| `ListHabitsMenuBehaviorTest.testOnViewSettings` | `list_habits_menu_behavior_test::test_on_view_settings` | ported (the Settings route) |
| `ListHabitsMenuBehaviorTest.testOnToggleNightMode` | `list_habits_menu_behavior_test::test_on_toggle_night_mode` | adapted (`ThemeSwitcher.toggleNightMode`'s state table; the view's theme) |
| `ListHabitsMenuBehaviorTest.testOnSearchQueryChanged` | `list_habits_menu_behavior_test::test_on_search_query_changed` | ported |
| `ListHabitsSelectionMenuBehaviorTest.canArchive` | `list_habits_selection_menu_behavior_test::can_archive` | ported (`SelectionVm.can_archive`) |
| `ListHabitsSelectionMenuBehaviorTest.canEdit` | `list_habits_selection_menu_behavior_test::can_edit` | ported |
| `ListHabitsSelectionMenuBehaviorTest.canUnarchive` | `list_habits_selection_menu_behavior_test::can_unarchive` | ported |
| `ListHabitsSelectionMenuBehaviorTest.onArchiveHabits` | `list_habits_selection_menu_behavior_test::on_archive_habits` | ported |
| `ListHabitsSelectionMenuBehaviorTest.onChangeColor` | `list_habits_selection_menu_behavior_test::on_change_color` | adapted: picks colour 3, not 30 (deviation core-2) |
| `ListHabitsSelectionMenuBehaviorTest.onChangeCategory_allShareCategory_prefillsIt` | `list_habits_selection_menu_behavior_test::on_change_category_all_share_category_prefills_it` | ported |
| `ListHabitsSelectionMenuBehaviorTest.onChangeCategory_mixedCategories_prefillsFirstNonEmpty` | `…::on_change_category_mixed_categories_prefills_first_non_empty` | ported |
| `ListHabitsSelectionMenuBehaviorTest.onChangeCategory_firstSelectedEmpty_prefillsLaterNonEmpty` | `…::on_change_category_first_selected_empty_prefills_later_non_empty` | ported |
| `ListHabitsSelectionMenuBehaviorTest.onChangeCategory_allCategoriesEmpty_prefillsEmpty` | `…::on_change_category_all_categories_empty_prefills_empty` | ported |
| `ListHabitsSelectionMenuBehaviorTest.onChangeCategory_clearConfirmsEmpty` | `…::on_change_category_clear_confirms_empty` | ported |
| `ListHabitsSelectionMenuBehaviorTest.onDeleteHabits` | `list_habits_selection_menu_behavior_test::on_delete_habits` | ported (confirmation, then a `Deleted` tombstone) |
| `ListHabitsSelectionMenuBehaviorTest.onEditHabits` | `list_habits_selection_menu_behavior_test::on_edit_habits` | ported (the first selected habit is edited) |
| `ListHabitsSelectionMenuBehaviorTest.onUnarchiveHabits` | `list_habits_selection_menu_behavior_test::on_unarchive_habits` | ported |
| `HintListTest.pop` | `hint_list_test::hint_list_pop` | ported |
| `HintListTest.shouldShow` | `hint_list_test::hint_list_should_show` | ported |
| `HintPresenterTest.initialWhenHintShouldNotShow` | `hint_list_test::hint_presenter_initial_when_hint_should_not_show` | ported (no pref writes) |
| `HintPresenterTest.initialPopsNextHint` | `hint_list_test::hint_presenter_initial_pops_next_hint` | ported (exactly one `updateLastHint`) |
| `HintPresenterTest.initialWhenNoHintLeft` | `hint_list_test::hint_presenter_initial_when_no_hint_left` | ported |
| `HintPresenterTest.dismissed` | `hint_list_test::hint_presenter_dismissed` | ported |
| `ListHabitsPresenterTest.testBuildState` | — | N/A: the domain's (`docs/test-port-domain.md`); the list view model is pinned by the fixtures below. |

## Habit screen (`ui/screens/habits/show/`)

| Upstream | Ours (`tests/`) | Status |
|---|---|---|
| `ShowHabitMenuPresenterTest.testOnEditHabit` | `show_habit_menu_presenter_test::test_on_edit_habit` | ported (the Edit route, prefilled) |
| `ShowHabitMenuPresenterTest.testOnExport` | `show_habit_menu_presenter_test::test_on_export` | adapted (one archive: the whole list, only this habit selected) |

## Commands (`commands/`)

| Upstream | Ours (`tests/commands_test.rs`) | Status |
|---|---|---|
| `ArchiveHabitsCommandTest.testExecute` | `archive_habits_command_test_execute` | ported |
| `ChangeHabitCategoryCommandTest.testExecute` | `change_habit_category_command_test_execute` | ported (the display order resorts by category) |
| `ChangeHabitColorCommandTest.testExecute` | `change_habit_color_command_test_execute` | ported |
| `CreateHabitCommandTest.testExecute` | `create_habit_command_test_execute` | ported (plus: a fresh 32-hex uuid, every attribute copied) |
| `CreateRepetitionCommandTest.testExecute` | `create_repetition_command_test_execute` | ported |
| `DeleteHabitsCommandTest.testExecute` | `delete_habits_command_test_execute` | ported |
| `EditHabitCommandTest.testExecute` | `edit_habit_command_test_execute` | ported (the score is unchanged) |
| `RenameCategoryCommandTest.testExecute` | `rename_category_command_test_execute` | ported |
| `ReorderHabitCommandTest.testExecute` | `reorder_habit_command_test_execute` | ported (positions derived from order keys) |
| `UnarchiveHabitsCommandTest.testExecuteUndoRedo` | `unarchive_habits_command_test_execute_undo_redo` | ported (upstream has no undo either) |

## Preferences (`preferences/PreferencesTest.kt`, in `src/prefs.rs`)

| Upstream | Ours (`prefs::tests`) | Status |
|---|---|---|
| `PreferencesTest.testClear` | `test_clear` | ported |
| `PreferencesTest.testHabitColor` | `test_habit_color` | ported |
| `PreferencesTest.testDefaultOrder` | `test_default_order` | ported (a bogus name is rewritten to `BY_POSITION`) |
| `PreferencesTest.testScoreCardSpinnerPosition` | `test_score_card_spinner_position` | ported (clamped to 4) |
| `PreferencesTest.testLastHint` | `test_last_hint` | ported |
| `PreferencesTest.testTheme` | `test_theme` | ported |
| `PreferencesTest.testNotifications` | `test_notifications` | ported |
| `PreferencesTest.testAppVersionAndLaunch` | `test_app_version_and_launch` | ported |
| `PreferencesTest.testCheckmarks` | `test_checkmarks` | ported |
| `PreferencesTest.testDeveloper` | `test_developer` | ported |
| `PreferencesTest.testFiltering` | `test_filtering` | ported |
| `PreferencesTest.testMidnightDelay` | `test_midnight_delay` | ported |

## Widgets, reminders, timers

| Upstream | Ours | Status |
|---|---|---|
| `WidgetBehaviorTest` (5) | B4: `views/tests/actions_test.rs`; app level: `tests/widget_behavior_test.rs::{test_on_add_repetition, test_on_remove_repetition, test_on_toggle_repetition, test_on_increment, test_on_decrement}` | ported (B4's actions through the app: the command's arguments and the notification cancel) |
| `ReminderSchedulerTest` (6) | B4: `views/tests/reminders_test.rs`; app level: `tests/reminders_test.rs` | adapted by B4; the app sends the schedule with `Notify::Schedule` and replans on every change |
| `MidnightTimerTest` (jvmTest) | `tests/app_test.rs::midnight_moves_today` | adapted (a `Time::After` timer to the next day boundary plus upstream's 1 s margin, rearmed on each day) |
| `CoroutineTaskRunnerTest` | — | N/A: no task runner; Crux commands replace it. |

## Beyond upstream

Flows upstream has no unit tests for, or that don't exist upstream:

- `tests/edit_habit_test.rs`: `EditHabitActivity` validation ("Cannot be blank"), every `FrequencyPickerDialog` form and its normalisation, the measurable frequency and target type pickers, reminder time and days (`WeekdayPickerDialog`'s empty → every day), editing writes only the changed fields.
- `tests/settings_test.rs`: every PLAN §5 preference toggles, persists and survives a restart; theme, widget opacity and first-weekday choices; Android-only items.
- `tests/io_test.rs`: Loop `.db` import as local changes (duplicate uuids folded, deleted habits brought back, errors), `.db` export and share, the auto-backup plan (5 kept, daily).
- `tests/sync_test.rs`: against a fake ADR 0004 server: debounced push, offline → online with backoff, 401 → refresh → retry once, a second 401 or a rejected refresh token, an expired token refreshed first, a lost response re-sent and deduplicated, 400 not retried, batching, invalid remote changes dropped, two devices converging, remote deletion closing the habit screen, sign-in and sign-out.
- `tests/reminders_test.rs`, `tests/widget_behavior_test.rs`: B4's builders wired through `Notify`/`Widgets`, snoozes, widget configuration.
- `tests/app_test.rs`: loading, midnight, time zones and the midnight delay, back navigation, an unusable database, cold-start actions.
- `tests/fixtures_test.rs`: insta snapshots of the view models, exported to `fixtures/viewmodels/` (stale exports fail the test).
- `crates/ffi`: `store::tests` (every Store operation against `DeviceStore`), `io::tests` (every Io operation against `habits-io`), `tests/bridge.rs` (the FFI surface end to end: persistence across cores, export then import, an unusable database, wire-format fixtures shared with the Kotlin `WireFormatTest`), `tests/testkit_sync.rs` (two Crux cores and a testkit `SimDevice` converge through the real `habits-server` and `dev-oidc`).
