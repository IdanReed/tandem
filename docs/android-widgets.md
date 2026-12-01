# Android: habit screen, charts and widgets (`:charts`, `:widgets`)

Two Gradle modules in `shells/android` (M3, track C2) that render the core's view models and send its events. They hold no behaviour: what a card shows, what a tap does and what a widget contains all come from `habits-core` (`docs/core-views.md`, `docs/core.md`).

```
:app ──▶ :charts   ShowHabitScreen, HistoryEditorScreen, the cards and charts
  │        ▲
  └──▶ :widgets   six Glance widgets + stacks, WidgetDataStore, WidgetActionSink, the habit picker
           │
           └──▶ :shared (generated types)
```

## `:charts`

| File | What |
|---|---|
| `ShowHabitScreen.kt` | The habit screen (upstream `ShowHabitActivity`, `show_habit.xml`): toolbar with the menu, then the cards in the view model's order. |
| `HistoryEditorScreen.kt` | The history editor dialog (upstream `HistoryEditorDialog`). |
| `Cards.kt` | One composable per card: subtitle, notes, overview, target, score, bar ("History"), history ("Calendar"), streaks, frequency. Card chrome follows `@style/Card` / `CardHeader`. |
| `Charts.kt` | Compose wrappers for the charts, with upstream's horizontal scrolling (drag right goes back in time, fling at half the velocity). |
| `draw/` | The chart drawing, ported from upstream: core `HistoryChart` and `BarChart` on a dp canvas (`DpCanvas` = upstream's `AndroidCanvas`), and `ScoreChart`, `StreakChart`, `FrequencyChart`, `TargetChart`, `RingView` in pixels. Shared with the widgets, which draw the same code into bitmaps. |
| `ChartColors.kt` | Upstream's colours per theme: light, dark, pure black (`ThemeVm`) and the widget theme. Palette indices resolve here. |
| `Glyphs.kt` | FontAwesome 4 (`res/font/fontawesome.ttf`, upstream's font, SIL OFL 1.1) and the `Glyph` → character map. `FontAwesome.family` / `typeface(context)` are reusable by `:app` (list check marks). |

## `:widgets`

| File | What |
|---|---|
| `HabitGlanceWidget.kt` | The six `GlanceAppWidget`s and their receivers. A single habit is one bitmap (upstream draws each widget's `View` into an `ImageView`); a stack is a `StackView` of those bitmaps with upstream's empty label; the error widget is text. `SizeMode.Exact`: drawn at the launcher's exact size. |
| `WidgetRenderer.kt` | Draws one habit's widget into a bitmap: the rounded card with its shadow (`HabitWidgetView`), the checkmark ring and label (`CheckmarkWidgetView`), or the title and chart (`GraphWidgetView`). |
| `WidgetDataStore.kt` | What each widget shows (below). |
| `HabitWidgets.kt` | `WidgetActionSink` and its registry. |
| `WidgetActions.kt` | Tap handlers: `WidgetActionReceiver` (toggles) and `WidgetActionActivity` (an invisible trampoline that sends the event and brings the app forward). |
| `WidgetPicker.kt` | `WidgetConfigureActivity`, every provider's `android:configure` (upstream `HabitPickerDialog` and its yes/no and measurable variants). |
| `AndroidManifest.xml`, `res/xml/widgets_*_info.xml` | Merged into the app: the providers with upstream's labels, minimum and resize sizes, update period and preview images. |

### The widgets

| Widget | Provider | Min size | Tap |
|---|---|---|---|
| Checkmark | `CheckmarkWidgetReceiver` | 50 × 50 dp | toggle today (yes/no), value popup (measurable) |
| History | `HistoryWidgetReceiver` | 100 × 100 dp (resizes to 40 dp wide) | open the habit |
| Score | `ScoreWidgetReceiver` | 100 × 100 dp | open the habit |
| Streaks | `StreakWidgetReceiver` | 100 × 100 dp | open the habit |
| Frequency | `FrequencyWidgetReceiver` | 100 × 100 dp | open the habit |
| Target | `TargetWidgetReceiver` | 100 × 100 dp | open the habit |

Each becomes a stack when configured with several habits (`WidgetViewModel::Stack`); the core decides, and also what each card's tap does (`HabitWidgetViewModel.tap`).

## Integration contract for `:app`

### 1. The habit screen

```kotlin
@Composable
fun ShowHabitScreen(
    vm: ShowHabitViewModel,                    // ViewModel.detail
    onEvent: (Event) -> Unit,                  // Core.update
    modifier: Modifier = Modifier,
    theme: ThemeVm = ThemeVm(false, false),    // ViewModel.theme
    historyEditor: HistoryEditorViewModel? = null, // ViewModel.history_editor
)
```

Draw it when `ViewModel.stack.last() == RouteVm.DETAIL`. It sends:

| Interaction | Event |
|---|---|
| Toolbar up arrow | `Event.App(AppEvent.Back)` |
| Menu item (Edit icon; Export, Archive/Unarchive, Delete in the overflow) | `Event.Detail(DetailEvent.Menu(action))` |
| Score / bar card spinner | `DetailEvent.ScoreSpinnerChanged(index)` / `BarSpinnerChanged(index)` |
| Calendar card "EDIT" | `DetailEvent.OpenHistoryEditor` |
| History editor: tap / long press on a day | `DetailEvent.HistoryTapped(day)` / `HistoryLongPressed(day)` |
| History editor dismissed | `Event.App(AppEvent.Back)` |

For T5 (`docs/parity.md`), the vertical scroll container carries the test tag `detail.scroll` and each card `card.<name>` (`ShowHabitTags`, the names in `tools/parity/screens.json`), on the card's bounds without `@style/Card`'s margins, like upstream's views. `:app` exposes them as resource ids with `testTagsAsResourceId` at its root.

While `historyEditor` is set, the editor shows as a `Dialog` over the screen. The core then opens its popups (`ViewModel.dialog`: checkmark, number, delete confirmation) for those presses; compose your dialog host **after** `ShowHabitScreen` so they stack above the editor. `HistoryEditorScreen(vm, onEvent, theme)` is public too if you would rather host it yourself. The screen draws its own toolbar (habit colour in the light theme, `colorPrimary` in dark ones) and handles the status and navigation bar insets; it has no `BackHandler` (the app's root one sends `AppEvent.Back`).

### 2. `WidgetActionSink`

```kotlin
interface WidgetActionSink {
    fun send(event: Event)          // → Core.update, called on the main thread
    val viewModel: ViewModel        // Core.view, Compose snapshot state
}

// Application.onCreate:
HabitWidgets.install(sink)
```

Install it in `Application.onCreate`, because widget broadcasts, the trampoline and the configure activity can run when no activity of the app exists (cold start from the home screen). The sink therefore needs a core that lives with the process, not with `MainActivity`. Events sent before the core is loaded are fine: the core queues them. Without a sink, events are dropped with a log line.

What reaches the sink:

| Source | Event |
|---|---|
| Checkmark widget tap, yes/no | `WidgetEvent.ToggleRepetition(habit, day)` (broadcast, the app's UI doesn't open) |
| Checkmark tap, measurable or a stack with one | `WidgetEvent.EditToday(habit, day)`, then the app's launch intent (the core shows the value popup over the list) |
| Graph widget tap | `WidgetEvent.OpenHabit(habit)`, then the launch intent |
| Provider `onUpdate` (placed, hourly, after boot) | `WidgetEvent.Refresh` |
| Widget deleted | `WidgetEvent.Removed(widgetId)` |
| Configure activity opened | `WidgetEvent.Configure(widgetId, kind)` |
| Habit(s) picked | `WidgetEvent.Picked(widgetId, habits)` |
| Picker cancelled (back / outside) | `WidgetEvent.ConfigureCancelled(widgetId)` |

The configure activity shows `viewModel.widgetConfig` once its `widgetId` matches. A tap picks one habit, as upstream; a long press starts a multi-selection with an OK button, which makes a stack.

`Configure` opens `ViewModel.widget_config`, and `Picked` or `ConfigureCancelled` (for the same widget id) closes it. It is not a route on the core's navigation stack: `WidgetConfigureActivity` draws it over the launcher while `MainActivity`, if alive, keeps drawing its own screens, and the app's back never closes the picker.

### 3. `WidgetDataStore`

```kotlin
// The Widgets effect handler:
is Effect.Widgets -> when (val op = effect.value) {
    is WidgetsOperation.Update -> WidgetDataStore.putAll(context, op.widgets)
}
```

- `putAll(context, widgets: List<WidgetData>)` / `put(context, widgetId, view: WidgetViewModel)`: stores each widget's view (memory, plus `files/widgets/<id>.bin` as bincode) and redraws that widget. Cheap and non-blocking: callable on the main thread straight from the effect handler. Writes and redraws run in call order on one background thread.
- `get(context, widgetId)`: the stored view, or `null` before the core sent one (the widget then stays blank, like upstream's empty `widget_wrapper`).
- `remove(context, widgetId)`: called by the providers' `onDeleted`; the app doesn't need it.

The core pushes every placed widget's view at startup, on foreground, after every edit, sync and opacity change, at midnight and on `Refresh`, so stored views stay current, and a widget redraws from disk after a reboot without starting the core.

## Tests

```sh
nix develop .#android -c bash -c 'cd shells/android && gradle :charts:testDebugUnitTest :widgets:testDebugUnitTest'
```

- **Screenshots (Roborazzi, Robolectric native graphics)**: every `fixtures/viewmodels/show__*` (the screen at 411 dp × 420 dpi, the editor for `show__history_editor_*`; plus dark and pure-black variants) and every `widget__*` fixture. Widgets go through Glance for real: `GlanceRemoteViews` composes the widget into `RemoteViews`, which `RemoteViews.apply` inflates on a wallpaper-coloured host, at a launcher size per type. Goldens live in `<module>/src/test/screenshots/`. A plain `testDebugUnitTest` (T2) **verifies** them (`testShared/.../Screenshots.kt`); `-Proborazzi.test.record=true` rewrites them. Update goldens only with a viewed diff.
- **Behaviour (Robolectric)**: every screen interaction sends the event in the table above; chart hit-testing, scrolling bounds and colour maths against upstream's formulas; widget taps through the real `PendingIntent`s, deletion, the data store across a restart, and the picker (single pick, stack pick, cancel).
- **On the emulator** (`:widgets:connectedDebugAndroidTest`, part of T3): the test is the widget host. It binds a checkmark widget (`appwidget grantbind`), stores a view, waits for the provider's `RemoteViews` in the `AppWidgetHostView`, taps it and expects the toggle at the sink; then replaces the view and sees the redraw.
- Fixtures load through `testShared/.../Fixtures.kt`, a reflection-based decoder from serde JSON to the generated Kotlin types (shared by both modules' tests).

Robolectric doesn't run `RemoteViews`' in-memory collection adapter, so the stack screenshots hand the `StackView` the same item views the provider builds (`stackItems`); the emulator test covers single widgets only.

## Known differences from upstream

- Stacks draw each card as a bitmap inside a `StackView` (upstream: a `RemoteViewsService` producing the same bitmaps). Cards are scaled down evenly if all of them together would exceed the launcher's bitmap budget.
- The picker's multi-selection (long press) is ours: upstream's picker at `82c1ff28` only picks one habit, so stacks could not be created any more.
- Chart labels don't change while scrolling (core deviation views-1).
