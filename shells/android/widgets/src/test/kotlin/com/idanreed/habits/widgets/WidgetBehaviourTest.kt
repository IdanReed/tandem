package com.idanreed.habits.widgets

import android.app.Activity
import android.appwidget.AppWidgetManager
import android.appwidget.AppWidgetProviderInfo
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.view.View
import android.view.ViewGroup
import android.widget.FrameLayout
import androidx.activity.ComponentActivity
import androidx.compose.ui.test.junit4.v2.createEmptyComposeRule
import androidx.compose.ui.test.longClick
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.unit.DpSize
import androidx.compose.ui.unit.dp
import androidx.glance.appwidget.ExperimentalGlanceRemoteViewsApi
import androidx.glance.appwidget.GlanceRemoteViews
import androidx.test.core.app.ActivityScenario
import androidx.test.core.app.ApplicationProvider
import com.idanreed.habits.shared.AppEvent
import com.idanreed.habits.shared.Event
import com.idanreed.habits.shared.WidgetEvent
import com.idanreed.habits.shared.WidgetKind
import com.idanreed.habits.shared.WidgetPickerViewModel
import com.idanreed.habits.shared.WidgetViewModel
import com.idanreed.habits.testing.Fixtures
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode
import org.robolectric.shadows.ShadowLooper

/** Widget taps, placement, deletion and the data store, end to end in Robolectric. */
@OptIn(ExperimentalGlanceRemoteViewsApi::class)
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [36], qualifiers = "w411dp-h891dp-420dpi")
class WidgetBehaviourTest {
    @get:Rule val compose = createEmptyComposeRule()

    private val context: Context = ApplicationProvider.getApplicationContext()
    private val sink = FakeSink()

    @Before
    fun installSink() = HabitWidgets.install(sink)

    /** Composes `view` as the launcher would, then clicks the widget. */
    private fun tap(view: WidgetViewModel) {
        val activity = Robolectric.buildActivity(ComponentActivity::class.java).setup().get()
        val result = runBlocking { GlanceRemoteViews().compose(activity, DpSize(72.dp, 90.dp)) { WidgetBody(7, view) } }
        val host = FrameLayout(activity)
        val widget = result.remoteViews.apply(activity, host)
        host.addView(widget)
        activity.setContentView(host)
        clickable(widget)!!.performClick()
        ShadowLooper.idleMainLooper()
    }

    private fun clickable(v: View): View? {
        if (v.hasOnClickListeners()) return v
        if (v is ViewGroup) for (i in 0 until v.childCount) clickable(v.getChildAt(i))?.let { return it }
        return null
    }

    @Test
    fun checkmark_tap_toggles_today_through_the_receiver() {
        val view = Fixtures.load<WidgetViewModel>("widget__checkmark__yes_no_checked")
        tap(view)
        val broadcast = shadowOf(context as android.app.Application).broadcastIntents.single()
        assertEquals(WidgetActionReceiver::class.java.name, broadcast.component?.className)
        // Robolectric delivered it to the manifest's receiver.
        val habit = (view as WidgetViewModel.Single).value
        assertEquals(listOf<Event>(Event.Widget(WidgetEvent.ToggleRepetition(habit.uuid, habit.day))), sink.events)
    }

    @Test
    fun graph_tap_opens_the_habit_through_the_trampoline() {
        val view = Fixtures.load<WidgetViewModel>("widget__score__three_per_week")
        tap(view)
        val started = shadowOf(context as android.app.Application).nextStartedActivity
        assertEquals(WidgetActionActivity::class.java.name, started.component?.className)
        val trampoline = Robolectric.buildActivity(WidgetActionActivity::class.java, started).setup().get()
        assertTrue(trampoline.isFinishing)
        val habit = (view as WidgetViewModel.Single).value
        assertEquals(listOf<Event>(Event.Widget(WidgetEvent.OpenHabit(habit.uuid))), sink.events)
    }

    @Test
    fun numerical_checkmark_tap_opens_the_value_popup() {
        val view = Fixtures.load<WidgetViewModel>("widget__checkmark__numerical")
        tap(view)
        val started = shadowOf(context as android.app.Application).nextStartedActivity
        Robolectric.buildActivity(WidgetActionActivity::class.java, started).setup()
        val habit = (view as WidgetViewModel.Single).value
        assertEquals(listOf<Event>(Event.Widget(WidgetEvent.EditToday(habit.uuid, habit.day))), sink.events)
    }

    @Test
    fun deleting_a_widget_tells_the_core_and_forgets_its_data() {
        val view = Fixtures.load<WidgetViewModel>("widget__error__not_found")
        WidgetDataStore.put(context, 11, view)
        WidgetDataStore.awaitWrites()
        // As the system deletes a widget: a broadcast to its provider.
        context.sendBroadcast(
            Intent(AppWidgetManager.ACTION_APPWIDGET_DELETED)
                .setComponent(ComponentName(context, CheckmarkWidgetReceiver::class.java))
                .putExtra(AppWidgetManager.EXTRA_APPWIDGET_ID, 11),
        )
        ShadowLooper.idleMainLooper()
        WidgetDataStore.awaitWrites()
        WidgetDataStore.forgetCached()
        assertNull(WidgetDataStore.get(context, 11))
        assertEquals(listOf<Event>(Event.Widget(WidgetEvent.Removed(11))), sink.events)
    }

    @Test
    fun data_store_keeps_the_newest_view_across_a_restart() {
        val a = Fixtures.load<WidgetViewModel>("widget__checkmark__yes_no_checked")
        val b = Fixtures.load<WidgetViewModel>("widget__history_stack__two")
        WidgetDataStore.put(context, 5, a)
        WidgetDataStore.put(context, 5, b)
        assertEquals(b, WidgetDataStore.get(context, 5))
        WidgetDataStore.awaitWrites()
        WidgetDataStore.forgetCached()
        assertEquals(b, WidgetDataStore.get(context, 5))
        assertNull(WidgetDataStore.get(context, 6))
    }

    /** The configure activity of a placed streak widget. */
    private fun configure(widgetId: Int): ActivityScenario<WidgetConfigureActivity> {
        val info = AppWidgetProviderInfo().apply { provider = ComponentName(context, StreakWidgetReceiver::class.java) }
        shadowOf(AppWidgetManager.getInstance(context)).addBoundWidget(widgetId, info)
        sink.configuring(widgetId, WidgetKind.STREAKS, Fixtures.load<WidgetPickerViewModel>("widget__picker__streaks"))
        val intent =
            Intent(context, WidgetConfigureActivity::class.java)
                .putExtra(AppWidgetManager.EXTRA_APPWIDGET_ID, widgetId)
        return ActivityScenario.launchActivityForResult(intent)
    }

    @Test
    fun configuring_asks_the_core_for_the_picker_and_a_tap_picks_one_habit() {
        val scenario = configure(21)
        compose.onNodeWithText("Gym").performClick()
        assertEquals(
            listOf<Event>(
                Event.Widget(WidgetEvent.Configure(21, WidgetKind.STREAKS)),
                Event.Widget(WidgetEvent.Picked(21, listOf("00000000000000000000000000000002"))),
            ),
            sink.events,
        )
        assertEquals(Activity.RESULT_OK, scenario.result.resultCode)
        assertEquals(21, scenario.result.resultData.getIntExtra(AppWidgetManager.EXTRA_APPWIDGET_ID, 0))
    }

    @Test
    fun a_long_press_picks_several_habits_for_a_stack() {
        configure(22)
        compose.onNodeWithText("Read").performTouchInput { longClick() }
        compose.onNodeWithText("Meditate").performClick()
        compose.onNodeWithTag("widget-picker-ok").performClick()
        // In list order: Meditate (…01) before Read (…08).
        assertEquals(
            Event.Widget(
                WidgetEvent.Picked(22, listOf("00000000000000000000000000000001", "00000000000000000000000000000008")),
            ),
            sink.events.last(),
        )
    }

    @Test
    fun cancelling_closes_the_picker_route() {
        val scenario = configure(23)
        scenario.onActivity { it.finish() }
        scenario.close()
        assertEquals(Event.App(AppEvent.Back), sink.events.last())
        assertEquals(Activity.RESULT_CANCELED, scenario.result.resultCode)
    }
}
