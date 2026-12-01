# Upstream tests ported to `habits_core::views`

Upstream is `uhabits-core/src/{commonTest,jvmTest}` and `uhabits-android/src/{test,androidTest}` @ `82c1ff28`. Ours live in `crates/core/src/views/tests/` (one file per area), and every row marked ported or adapted passes under `nix develop -c cargo nextest run -p habits-core` (the typegen check also needs `--features facet_typegen`).

Status values, as in `docs/test-port-domain.md`:

- **ported**: same inputs and assertions, translated mechanically.
- **adapted**: same intent and data, with an API difference noted.
- **derived**: upstream only checks this by rendering (PNG comparisons or on-device tests); the expectations come from the upstream code, cited by file and line in the test.
- **N/A**: not this module's job; the reason or owning track is given.

Fixtures are `habits_domain::testing` (`HabitFixtures`, today = 2015-01-25, first weekday Sunday). The card data itself (`*CardPresenter.buildState`) is `habits-domain`'s and is pinned against the JVM in `crates/domain/tests/cards_test.rs`.

## Widgets and notification actions (`ui/widgets/WidgetBehaviorTest.kt`)

Upstream verifies the `CreateRepetitionCommand` it runs and the `notificationTray.cancel` call; ours returns both as an `EntryAction` (`update` + `cancel_notification`).

| Upstream | Ours (`actions_test.rs`) | Status |
|---|---|---|
| `WidgetBehaviorTest.testOnAddRepetition` | `test_on_add_repetition` | adapted (the `verify(notCalled) { preferences.isSkipEnabled }` check has no equivalent: the function doesn't take preferences) |
| `WidgetBehaviorTest.testOnRemoveRepetition` | `test_on_remove_repetition` | adapted (as above) |
| `WidgetBehaviorTest.testOnToggleRepetition` | `test_on_toggle_repetition` | ported |
| `WidgetBehaviorTest.testOnIncrement` | `test_on_increment` | ported |
| `WidgetBehaviorTest.testOnDecrement` | `test_on_decrement` | ported |
| Android `widgets/CheckmarkWidgetTest.testClick` | `checkmark_widget_click_cycles_yes_skip_no` | adapted (the on-device click becomes two `toggle_repetition` calls; `createVeryLongHabit` is replaced by a YES_MANUAL entry today, which is what the test asserts first) |
| Android `CheckmarkWidgetTest.testRender`, `testIsInstalled`, `CheckmarkWidgetViewTest.*` | — | N/A: bitmap rendering and provider registration, M3 shells (T5). |

## Reminders (`jvmTest/.../reminders/ReminderSchedulerTest.kt`)

Upstream runs in GMT-4 and asserts UTC alarm instants and the "checkmark time" (the day the notification acts on). Ours works in local wall-clock time, so each expected instant is converted to GMT-4 local time and the checkmark time is the fire's `notification.date`.

| Upstream | Ours (`reminders_test.rs`) | Status |
|---|---|---|
| `ReminderSchedulerTest.testScheduleAll` | `test_schedule_all` | adapted (first fire per habit of `next_fire_times`) |
| `ReminderSchedulerTest.testSchedule_atSpecificTime` | `test_schedule_at_specific_time` | adapted (`scheduleAtTime` is the custom snooze time, which ours stores as `snoozed_until`; deviation views-4) |
| `ReminderSchedulerTest.testSchedule_withSnooze` | `test_schedule_with_snooze` | adapted |
| `ReminderSchedulerTest.testSchedule_laterToday` | `test_schedule_later_today` | adapted |
| `ReminderSchedulerTest.testSchedule_tomorrow` | `test_schedule_tomorrow` | adapted |
| `ReminderSchedulerTest.testSchedule_withoutReminder` | `test_schedule_without_reminder` | adapted (no fires, no iOS requests) |
| `DateUtilsTest.testGetUpcomingTimeInMillis` | `test_get_upcoming_time_in_millis` | adapted (`upcoming_time` on local time) |
| `DateUtilsTest` (the other 12: `testGetLocalTime`, `testGetStartOfDay*`, `testGetStartOfTomorrowWithOffset_*`, `testMillisecondsUntilTomorrow_*`, `testApplyTimezone_sydney`, `testRemoveTimezone_sydney`) | — | N/A: time-zone and epoch conversions; the builders take local wall-clock times and the shell converts (M2 core Time effect / M3 shells). |
| `MidnightTimerTest` | — | N/A: a coroutine timer, M2 core (B1). |
| Android `receivers/ReminderControllerTest` (3) | — | N/A: wiring (show, then `scheduleAll`; boot; dismiss), M2 core (B1) / shells. |
| Android `intents/IntentSchedulerTest` (3) | — | N/A: `AlarmManager` calls, M3 Android shell. |

`NotificationTray` and `AndroidNotificationTray` have no upstream tests. Derived from their code:

| Behaviour | Ours | Status |
|---|---|---|
| `ShowNotificationTask.onPostExecute` (NotificationTray.kt:120-152): skip when completed today unless AT_MOST, no reminder, archived, weekday off; in that order | `decision_skips_completed_habits_unless_at_most`, `decision_checks_reminder_archive_and_weekday_in_order` | derived |
| Completion is judged on the app's day (`computeToday(midnightDelayHours)`) | `completion_uses_the_app_day_with_midnight_delay` | derived |
| Numerical completion as of the fire's day (upstream recomputes when the alarm fires) | `weekly_target_met_skips_the_rest_of_the_week` | derived |
| Weekday filter (`shouldShowReminderToday`) | `fires_only_on_selected_weekdays` | derived |
| A snooze replaces the regular alarm until it fires (one alarm per habit) | `snooze_replaces_regular_reminders_until_it_fires` | derived |
| `scheduleAtTime` skips archived habits | `archived_habits_are_not_scheduled` | derived |
| `getUpcomingTimeInMillis`: `localTime > time` is strict | `upcoming_time_includes_now` | derived |
| `snoozeReminder`: now + minutes | `snooze_adds_minutes_across_midnight` | derived |
| `buildNotification` (AndroidNotificationTray.kt:93-163): title, question or default text, Yes/No vs Enter, snooze, sticky | `yes_no_notification_has_yes_no_and_later`, `numerical_notification_has_enter_and_later`, `blank_question_uses_the_default_text` | derived |
| `SnoozeDelayPickerActivity` + `R.array.snooze_picker_values` | `snooze_picker_offers_upstream_delays` | derived |
| iOS plan (PLAN.md §10; no upstream counterpart) | `ios_every_day_is_one_daily_trigger`, `ios_some_days_are_weekly_triggers`, `ios_completed_today_replaces_todays_weekday_with_a_one_shot`, `ios_snooze_is_a_one_shot`, `ios_plan_keeps_the_64_soonest` | ours |

## Detail screen (`ui/screens/habits/show/`)

| Upstream | Ours (`show_test.rs`) | Status |
|---|---|---|
| `ShowHabitMenuPresenterTest.testOnEditHabit` | `test_on_edit_habit` | adapted (the menu offers Edit; opening the edit screen is the app's navigation) |
| `ShowHabitMenuPresenterTest.testOnExport` | — | N/A: the CSV export task is `habits-io` (`docs/test-port-io.md`), triggered by the M2 core (B1). |
| `ShowHabitMenuPresenter.canArchive` / `canUnarchive` (no test upstream) | `menu_offers_archive_or_unarchive` | derived |
| `ShowHabitView.setState` card visibility, `NotesCardView` | `card_visibility` | derived |
| `SubtitleCardView.setState` (`formatFrequency`, `formatTime`, target text and icon, category row) | `subtitle_rows` | derived |
| `OverviewCardView.setState` | `overview_labels` | derived |
| Score/bar spinners (`strengthIntervalNames*`, `Preferences` clamping) | `bucket_selectors` | derived |
| `HistoryCardView` | `history_card` | derived |
| `HistoryCardPresenter.onDateShortPress` / `onDateLongPress`, `toggle`, `HistoryEditorDialog.refreshData` | `history_editor_press_actions`, `history_editor_values_and_notes` | derived |
| Android `show/views/*CardViewTest` (7 classes) | — | N/A: bitmap rendering, M3 shells (T5). The fixtures below are what the shells render. |

## Charts (`ui/views/HistoryChartTest.kt`, `BarChartTest.kt`, Android chart views)

| Upstream | Ours (`charts_test.rs`) | Status |
|---|---|---|
| `HistoryChartTest.testClick` | `test_click_dates` | adapted (the clicked pixels' dates are the cells' `day`s; header and axis clicks hit no cell) |
| `HistoryChartTest.testLongClick` | `test_click_dates` | adapted (same dates; what a long press does is `history_editor_press_actions`) |
| `HistoryChartTest.testDrawWeekDay` | `test_draw_week_day` | adapted (rows and layout, not pixels) |
| `HistoryChartTest.testDraw`, `testDrawDifferentSize`, `testDrawDarkTheme`, `testDrawWidgetTheme`, `testDrawOffset` | — | N/A: canvas rendering compared to PNGs; the shells draw (T5). |
| `BarChartTest.testDraw`, `testDrawDarkTheme`, `testDrawWidgetTheme`, `testDrawWithOffset` | — | N/A: as above. Their data is checked by `bar_chart_test_data`. |
| `HistoryChart.drawSquare` / `drawHeader` (HistoryChart.kt:197-292) | `history_squares_and_notes_dots`, `history_headers` | derived |
| `ScoreChart.drawFooter` / `drawGrid` (ScoreChart.kt:196-261) | `score_footer_daily`, `score_footer_skip_year_quirk`, `score_footer_yearly` | derived |
| `BarChart.draw` (BarChart.kt:66-180) with `BarChartTest`'s data | `bar_chart_test_data`, `bar_chart_max_is_at_least_one`, `bar_chart_large_interval_quirk` | derived |
| `StreakChart` (StreakChart.kt:148-246) | `streak_bars` | derived |
| `FrequencyChart` (FrequencyChart.kt:96-245) | `frequency_markers_yes_no`, `frequency_markers_numerical`, `frequency_year_under_february` | derived |
| `TargetChart` (TargetChart.kt:120-164), `TargetCardView.intervalToLabel` | `target_rows` | derived |
| `RingView` (RingView.kt:151) | `ring_rounds_to_hundredths` | derived |
| Android `common/views/{FrequencyChart,ScoreChart,StreakChart}Test` | — | N/A: bitmap rendering, M3 shells (T5). |

## Widgets (Android `widgets/`)

| Upstream | Ours (`widgets_test.rs`) | Status |
|---|---|---|
| `CheckmarkWidget.refreshData` + `CheckmarkWidgetView.refresh` (states, glyphs, stroked YES_AUTO, opaque checked background) | `checkmark_widget_yes_no_states`, `checkmark_widget_yes_auto_is_stroked`, `checkmark_widget_numerical`, `checkmark_widget_ring_is_todays_score` | derived |
| `*WidgetProvider.getWidgetFromId`, `StackWidgetType` (numerical stacks open the popup), stack empty views | `stacks` | derived |
| `BaseWidget.preferedBackgroundAlpha`, graph widgets' shadow, titles, taps | `graph_widgets` | derived |
| `BaseWidgetProvider.drawErrorWidget` | `missing_habit_is_an_error_widget` | derived |
| `HabitPickerDialog` / `BooleanHabitPickerDialog` / `NumericalHabitPickerDialog` | `picker_filters_by_widget_type` | derived |
| Android `widgets/{Checkmark,History,Score,Streak,Frequency,Target}WidgetTest` render/install tests, `acceptance/WidgetTest` | — | N/A: bitmaps and the launcher, M3 widget track (C2). |

## Formatting (`platform/time/`)

| Upstream | Ours (`format_test.rs`) | Status |
|---|---|---|
| `LocalDateFormatterTest.testShortWeekdayName` | `test_short_weekday_name` | ported |
| `LocalDateFormatterTest.testLongWeekdayName` | `test_long_weekday_name` | ported |
| `LocalDateFormatterTest.testShortWeekdayNameFromDate` | `test_short_weekday_name_from_date` | ported |
| `LocalDateFormatterTest.testShortMonthName` | `test_short_month_name` | ported |
| `LocalDateFormatterTest.testLongMonthName` | `test_long_month_name` | ported |
| `JavaLocalDateFormatterTest.testLongFormat` | `test_long_format` | ported |
| `JavaLocalDateFormatterTest.testShortWeekdayNames` | `test_short_weekday_names` | ported |
| `JavaLocalDateFormatterTest.testShortWeekdayNames_startingMonday` | `test_short_weekday_names_starting_monday` | ported |
| `JavaLocalDateFormatterTest.testLongWeekdayNames` | `test_long_weekday_names` | ported |
| `JavaLocalDateFormatterTest.testLongWeekdayNames_startingSaturday` | `test_long_weekday_names_starting_saturday` | ported |
| `formatFrequency` (EditHabitActivity.kt:62-70) | `frequency_labels` | derived |
| `formatTime` (DateExtensions.kt) | `times_of_day` | derived (deviation views-7) |
| `OverviewCardView` percentages | `percentages` | derived |
| `TargetCardView.intervalToLabel` | `interval_labels` | derived |

## Tests of our own

- `actions_test.rs`: `increment_from_unknown_gives_999` (PLAN.md §5 quirk), `toggle_reads_the_original_entry_and_keeps_notes`, `set_value_writes_as_given`, `amounts_round_half_up_to_thousandths` (`roundToInt` of popup amounts).
- `snapshots_test.rs`:
  - `viewmodel_snapshots`: insta snapshots (`src/views/tests/snapshots/`) of every fixture below.
  - `exported_fixtures_are_current`: fails when `fixtures/viewmodels/{show,widget,notification}__*.json` differ from the current ViewModels, or when a file is no longer produced. Regenerate with `UPDATE_VIEWMODEL_FIXTURES=1 cargo nextest run -p habits-core exported`.
  - `case_names_are_unique_and_prefixed`.
- `typegen_test.rs` (`--features facet_typegen`): the ViewModels generate Kotlin and Swift with Crux's facet typegen.

## Fixtures (`fixtures/viewmodels/`)

| File | Builder and data |
|---|---|
| `show__yes_no_daily` | `build_show_habit`: "Meditate", daily, ~11 months with lapses, skipped days with notes, 07:30 reminder, done today |
| `show__three_per_week` | upstream `createLongHabit` (3/week), category, Mon/Wed/Fri reminder |
| `show__numerical_at_least_weekly` | "Push-ups", ≥ 150 reps a week, ~5 months, weekday reminder |
| `show__at_most` | "Coffee", ≤ 2 cups a day, daily bars, 24-hour time |
| `show__archived` | upstream `createNumericalHabit` ("Run"), archived |
| `show__with_notes` | upstream `createShortHabit` (entry notes) with notes and a category |
| `show__empty` | upstream `createEmptyHabit` (no entries) |
| `show__long_history` | "Read", 5/week over three years, monthly score and bar buckets |
| `show__history_editor_yes_no` | `build_history_editor` for "Meditate" (long press toggles) |
| `show__history_editor_numerical` | `build_history_editor` for "Push-ups" (number popups) |
| `widget__checkmark__yes_no_checked` / `__yes_no_unchecked` / `__numerical` / `__at_most` | single checkmark widgets (opacity 160 for the yes/no ones) |
| `widget__history__yes_no_daily`, `widget__score__three_per_week`, `widget__streaks__yes_no_daily`, `widget__frequency__three_per_week`, `widget__target__numerical_at_least_weekly` | single graph widgets |
| `widget__checkmark_stack__mixed` | stack of yes/no + numerical (every card opens the popup) |
| `widget__history_stack__two` | stack of two history widgets |
| `widget__target_stack__empty` | empty stack (upstream's "Streaks Stack Widget" label) |
| `widget__error__not_found` | error widget |
| `widget__picker__streaks` / `__target` | habit pickers |
| `notification__yes_no` / `__numerical` | reminder notifications (the numerical one sticky) |
| `notification__snooze_picker` | snooze picker |
| `notification__schedule` | `next_fire_times` for six habits at 2015-01-25 07:00: a habit done today, Mon/Wed/Fri with YES_AUTO days, a snooze, no reminder, archived, daily |
