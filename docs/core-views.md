# Core view builders (`habits_core::views`)

Pure functions that turn domain data into the ViewModels of the habit detail screen, the home-screen widgets and reminders. No Crux `Command`s, effects or `Model`: the app calls them from `view()`/`update()` and embeds the results in its `ViewModel`. Source: `crates/core/src/views/`; every type and field also has a doc comment there.

The ViewModels render with **no logic** in the shell:

- **Strings** are final English text. Static labels (card titles, captions, menu items) come with the ViewModel too.
- **Colours** are palette indices (`color: i32`, 0..20, upstream's 20-colour palette; widgets use upstream's `WidgetTheme` palette) or small enums whose colour mapping is documented below.
- **Sizes** are fractions `0..=1` of the largest possible (bar heights, ring arcs, marker radii, streak widths).
- **Charts list their columns left to right, oldest first.** The last column is today's (or the current bucket). Upstream right-aligns the newest data and scrolls back in time: shells do the same.
- **Days** that the shell sends back in events are `day: i32`, days since 2000-01-01. Human-readable dates are `YYYY-MM-DD` strings.
- `Option` fields that are `None` are hidden elements (a hidden card, no notes dot, no category row).

## Inputs

| Input | What |
|---|---|
| `Habit` | `habits_domain::Habit`, the definition. |
| `ComputedHabit` | `habits_domain::recompute(habit, original_entries, clock)`. |
| `EntryList` | The habit's original entries. |
| `Clock` | `habits_domain::Clock { today, first_weekday }`: the app's current day (midnight delay applied) and the first-weekday preference. |
| `ViewPrefs` | Device preferences the views read. `Default` is upstream's defaults. |

`ViewPrefs` fields: `score_spinner_position` (0 day … 4 year, default 1), `bar_bool_spinner_position` (0 week … 3 year), `bar_numerical_spinner_position` (0 day … 4 year), `skip_enabled`, `question_marks_enabled`, `short_toggle_enabled`, `widget_opacity` (0..=255, default 255), `use_24_hour_time`, `sticky_notifications`, `midnight_delay_enabled`. Spinner positions are clamped like upstream's getters.

## Detail screen (`views::show`)

```rust
pub fn build_show_habit(habit: &Habit, computed: &ComputedHabit, original_entries: &EntryList,
                        prefs: &ViewPrefs, clock: Clock) -> ShowHabitViewModel
pub fn build_history_editor(habit: &Habit, computed: &ComputedHabit,
                            prefs: &ViewPrefs, clock: Clock) -> HistoryEditorViewModel
pub fn menu(habit: &Habit) -> Vec<ShowMenuItem>
```

`ShowHabitViewModel`: `uuid`, `title` (toolbar), `color`, `is_numerical`, `archived`, `menu`, then the cards in upstream's layout order. Render each card that is `Some`:

| Card | Shown | Contents |
|---|---|---|
| `subtitle` | always | `question` (habit colour; `None` hides it), `target` (numerical: `glyph` up/down arrow + "2 miles"), `frequency_label` (calendar icon), `reminder_label` (bell icon: "8:30 AM" or "Off"), `category` (tag icon; `None` hides the row). |
| `notes` | habit has notes | `text`. |
| `overview` | yes/no habits | ring (`ring_fraction`, habit colour), `score_label` "84%", `month_diff_label` / `year_diff_label` "+15%"/"−3%" in the habit colour when `*_positive`, else `contrast60`; `total_label`. Each figure has a `*_caption`. |
| `target` | numerical habits | `chart: TargetChartViewModel`. |
| `score` | always | `bucket: BucketSelector` (spinner), `chart: ScoreChartViewModel`. |
| `bar` | always | title "History", `bucket`, `chart: BarChartViewModel`. |
| `history` | always | title "Calendar", `edit_label` (opens the editor), `chart: HistoryChartViewModel`. |
| `streaks` | always | `chart: StreakChartViewModel`. |
| `frequency` | always | `chart: FrequencyChartViewModel`. |

`menu`: `ShowMenuItem { action, label, show_as_icon }` in upstream order: Export, Archive *or* Unarchive, Delete, Edit (icon). Delete asks for confirmation first (the app's dialog).

`BucketSelector { options, selected }`: spinner labels and the selected index; selecting sends the index back (it is the `ViewPrefs` spinner position).

`HistoryEditorViewModel { uuid, color, is_numerical, chart }`: the calendar grid with each cell's `edit` set (`HistoryCellEdit`): the day's computed `value` and `notes`, `toggle_value` (what a toggle writes), and `short_press` / `long_press`: `Toggle` (write `toggle_value` with the day's notes), `CheckmarkPopup` or `NumberPopup`. Days after today are absent.

## Charts (`views::charts`)

Shared by the cards and the widgets.

**`HistoryChartViewModel`** (calendar grid): `weekday_labels` (row labels right of the grid, from the first weekday; `narrow_weekday_labels` when the chart is under 80 dp wide, upstream's widget threshold), `columns: Vec<HistoryColumn { header, cells }>`. One column per week, at least `MIN_HISTORY_COLUMNS` (53) and enough to reach the oldest entry. `header` is a short month name, a year or "". `cells` are rows top to bottom; the last column stops at today. `HistoryCell { day, day_label, square, notes_dot, is_today, edit }`:

| `square` | Colour |
|---|---|
| `On` | habit colour |
| `Off` | low-contrast text colour |
| `Grey` | medium-contrast text colour (numerical: some amount, target not met) |
| `Dimmed` | habit colour blended 50% with the card background (YES_AUTO, or target met without an amount) |
| `Hatched` | like `Dimmed`, plus five diagonal background-coloured strokes in the top-left and bottom-right corners (skipped) |

`day_label` is drawn centred, in whichever of the card background or medium-contrast text contrasts more with the square (on a transparent widget background: the high-contrast text colour). `notes_dot`: `LowContrast` (on `On`/`Grey`) or `HabitColor` dot in the top-right corner.

**`ScoreChartViewModel`**: `grid_labels` ("100%" … "20%", top to bottom, 5 rows over the plot), `points: Vec<ScorePoint { date, value, label, year_label }>`, `month_names`. `value` is the height (0..=1). Points are joined by a line and each has a round marker. Footer: `label` (month or day) on the first line, `year_label` on the second. `month_names` (the twelve short names, January first) aren't drawn: the column width comes from the widest of them, as upstream's `maxMonthWidth`, so shells don't need month names of their own.

**`BarChartViewModel`**: `max_value`, `grid_lines` (5 evenly spaced lines, the top at full height), `bars: Vec<BarColumn { date, value, height, value_label, label, year_label }>`. A bar is `height` of the plot, habit colour, with `value_label` above it; `height == 0` draws nothing. Axis: `label` then `year_label`.

**`StreakChartViewModel`**: `rows: Vec<StreakRow>`, newest first. Each row is a centred bar of `fraction` of the width left after the date labels (at least its text plus 1 em), `length_label` centred on it, `start_label` left of it and `end_label` right of it (drop both when they'd leave the bars under a quarter of the width). `shade`: `Full` habit colour, `Strong` habit colour α192, `Light` habit colour α96, `Grey` `contrast20`. Length text: `contrast0` when `light_text`, else `contrast60`. `length_rank` (0 = longest): a view with room for only *k* rows shows the rows with `length_rank < k`, in order.

**`FrequencyChartViewModel`** (weekday punchcard): `weekday_labels` (rows, right of the grid), `columns: Vec<FrequencyColumn { month_label, year_label, cells }>`: one column per month, at least `MIN_FREQUENCY_COLUMNS` (24), the last the current month. `month_names` size the columns, as for the score chart. `year_label` is set under each February. `FrequencyCell { scale, shade }`: a circle of `scale` × the largest radius (0 draws nothing); `shade` 0 = `contrast20`, 3 = habit colour, 1 and 2 = mixes with 66% and 33% of `contrast20`.

**`TargetChartViewModel`**: `rows: Vec<TargetRow { label, value, target, fraction, completed_label, remaining_label }>`: a `contrast20` bar with the first `fraction` filled in the habit colour (a non-empty fill is at least twice the corner radius); `completed_label` centred on the fill in `contrast0` and `remaining_label` on the rest in `contrast60`, each only if it fits.

## Widgets (`views::widgets`)

```rust
pub fn build_widget(kind: WidgetKind, habits: &[WidgetHabit], prefs: &ViewPrefs, clock: Clock) -> WidgetViewModel
pub fn build_habit_widget(kind: WidgetKind, habit: &WidgetHabit, stack: Option<bool>,
                          prefs: &ViewPrefs, clock: Clock) -> HabitWidgetViewModel
pub fn habit_not_found_widget() -> WidgetViewModel
pub fn build_widget_picker<T: ListHabit>(kind: WidgetKind, habits: &[T], today: LocalDate) -> WidgetPickerViewModel
```

`WidgetHabit { habit, original_entries, computed }`. `WidgetKind`: `Checkmark`, `Frequency`, `Score` ("Habit strength"), `History`, `Streaks`, `Target`.

`WidgetViewModel`:

- `Single(HabitWidgetViewModel)`: exactly one habit.
- `Stack(StackWidgetViewModel { kind, items, empty_label })`: any other number. Swipe through `items`; show `empty_label` (white, bold, centred) when there are none.
- `Error { label }`: a configured habit no longer exists ("Habit deleted / not found").

`HabitWidgetViewModel`: `uuid`, `title` (habit name), `color`, `background_alpha` and `shadow_alpha` of the rounded card (0..=255; the shadow is black, 2 dp blur, 1 dp offset), `tap`, `day`, `content`.

`tap`: `ToggleToday` (send a toggle for `day`; the app applies `actions::toggle_repetition`), `EditToday` (open the app's value popup for `day`), `OpenHabit` (open the detail screen).

`content`:

- `Checkmark(CheckmarkWidgetContent { checked, ring_fraction, label, stroked_label })`: a ring of `ring_fraction` around `label` (`Glyph(...)` or `Text("1.5")`), habit name below. `checked`: habit-colour background with `contrast0` foreground; otherwise the card background with `contrast60`. `stroked_label` draws the glyph outlined (YES_AUTO).
- `History(HistoryChartViewModel)`, `Score(ScoreChartViewModel)` (bucket from `score_spinner_position`), `Streaks(StreakChartViewModel)` (up to 10 rows), `Frequency(FrequencyChartViewModel)`, `Target(TargetChartViewModel)`: the chart under `title`.

`WidgetPickerViewModel { items: Vec<WidgetPickerItem { uuid, name }>, empty_message }`: unarchived habits in list order; the streak widget only offers yes/no habits and the target widget only numerical ones. Show `empty_message` instead of the list when it is set.

## Reminders (`views::reminders`)

```rust
pub fn next_fire_times(habits: &[ReminderHabit], now: LocalDateTime, horizon_days: i32,
                       clock: Clock, prefs: &ViewPrefs) -> ReminderSchedule
pub fn reminder_decision(habit: &Habit, computed: &ComputedHabit, date: LocalDate, clock: Clock) -> ReminderDecision
pub fn reminder_decision_with(habit: &Habit, completed_today: bool, date: LocalDate) -> ReminderDecision
pub fn build_reminder_notification(habit: &Habit, date: LocalDate, prefs: &ViewPrefs) -> ReminderNotification
pub fn build_snooze_picker(habit: &Habit) -> SnoozePickerViewModel
pub fn snooze_until(now: LocalDateTime, minutes: i32) -> LocalDateTime
pub fn upcoming_time(now: LocalDateTime, hour: i32, minute: i32) -> LocalDateTime
```

`LocalDateTime { day, hour, minute }` is local wall-clock time; the shell converts to instants in the device time zone. `ReminderHabit { habit, original_entries, computed, snoozed_until }`.

`ReminderSchedule`:

- `fires: Vec<ReminderFire { uuid, at: FireTime, snoozed, notification }>`: every reminder that would show in the `horizon_days` days from `now`, by time. Android schedules an exact alarm for each.
- `ios: IosReminderPlan { requests, overflow }`: at most 64 `UNNotificationRequest`s (`IOS_PENDING_LIMIT`). Replace all pending requests with `requests`. Each `IosNotificationRequest { identifier, uuid, trigger, next_fire, notification }`, where `trigger` is `Daily { hour, minute }` (repeats), `Weekly { weekday (1 Sun … 7 Sat), hour, minute }` (repeats) or `Once { year, month, day, hour, minute }`.

The schedule applies upstream's show-time checks (`ReminderDecision`: completed today unless "at most", archived, weekday off) to the data as it is now, so **recompute it** whenever habits, entries, preferences or snoozes change, at the start of each day and on app start. When an Android alarm fires, `reminder_decision` gives the final say. Repeating iOS triggers can't skip one occurrence, so a skipped occurrence turns that weekday into a one-shot trigger for its next showing occurrence until the next replan.

`ReminderNotification { uuid, day, date, title, text, color, category, actions, sticky }`: `title` is the habit name, `text` the question or "Have you completed this habit today?". `actions` in order: `Yes`/`No` (yes/no) or `Enter` (numerical), then `Snooze` ("Later"). `category` is the iOS notification category (`YesNo` or `Numerical`). `sticky`: Android ongoing notification. For repeating iOS triggers `day` is the first delivery's: use the delivery date.

Action handling: `Yes` → `actions::add_repetition`, `No` → `actions::remove_repetition`, `Enter` → the app's number popup for `day`, `Snooze` → show `build_snooze_picker`.

`SnoozePickerViewModel { uuid, title, color, options }`: `SnoozeOption { label, minutes }`; store `snooze_until(now, minutes)` as the habit's `snoozed_until`, or for `minutes == -1` show a time picker and store `upcoming_time(now, hour, minute)`.

## Entry actions (`views::actions`)

```rust
pub fn add_repetition(habit: &Habit, original_entries: &EntryList, date: LocalDate) -> EntryAction
pub fn remove_repetition(habit: &Habit, original_entries: &EntryList, date: LocalDate) -> EntryAction
pub fn toggle_repetition(habit: &Habit, original_entries: &EntryList, date: LocalDate, prefs: &ViewPrefs) -> EntryAction
pub fn increment(habit: &Habit, computed: &ComputedHabit, date: LocalDate, amount: i32) -> EntryAction
pub fn decrement(habit: &Habit, computed: &ComputedHabit, date: LocalDate, amount: i32) -> EntryAction
pub fn set_value(habit: &Habit, date: LocalDate, value: i32, notes: String) -> EntryUpdate
pub fn value_from_amount(amount: f64) -> i32
```

`EntryAction { update: EntryUpdate { uuid, day, value, notes }, cancel_notification }`. The app writes `update` (a sync change) and dismisses the habit's notification when `cancel_notification`. Upstream's quirks are kept: toggles read the original entry, increments the computed one (so +1 000 from an empty day writes 999). `value_from_amount` is the popups' `(amount * 1000).roundToInt()`.

## Formatting (`views::format`)

English (`Locale.US`) month and weekday names, `long_date` ("Jan 15, 2015"), `time_of_day`, `frequency_label`, `percent` / `signed_percent`, `to_short_string` ("1.5k"), and `format::strings`, the upstream string resources the builders use, under their upstream names.

## Fixtures

`fixtures/viewmodels/{show,widget,notification}__*.json` are the JSON of representative ViewModels (listed in `docs/test-port-views.md`), for the shells' screenshot tests. A core test fails when they are stale; regenerate with `UPDATE_VIEWMODEL_FIXTURES=1 nix develop -c cargo nextest run -p habits-core exported`, and review the insta snapshots with `cargo insta review`.

## Deviations

`docs/deviations.md`, rows `views-1` to `views-9`.
