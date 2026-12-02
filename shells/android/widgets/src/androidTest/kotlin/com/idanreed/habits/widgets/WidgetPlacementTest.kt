package com.idanreed.habits.widgets

import android.appwidget.AppWidgetHost
import android.appwidget.AppWidgetHostView
import android.appwidget.AppWidgetManager
import android.content.ComponentName
import android.content.Context
import android.os.SystemClock
import android.view.View
import android.view.ViewGroup
import android.widget.ImageView
import android.widget.StackView
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import com.idanreed.habits.shared.CheckmarkLabel
import com.idanreed.habits.shared.CheckmarkWidgetContent
import com.idanreed.habits.shared.Event
import com.idanreed.habits.shared.Glyph
import com.idanreed.habits.shared.HabitWidgetViewModel
import com.idanreed.habits.shared.StackWidgetViewModel
import com.idanreed.habits.shared.ViewModel
import com.idanreed.habits.shared.WidgetContent
import com.idanreed.habits.shared.WidgetEvent
import com.idanreed.habits.shared.WidgetKind
import com.idanreed.habits.shared.WidgetTap
import com.idanreed.habits.shared.WidgetViewModel
import java.util.concurrent.CopyOnWriteArrayList
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith

/**
 * A real placement on the device: this test is the widget host (a launcher
 * would be), binds a checkmark widget, stores a view for it in
 * [WidgetDataStore], waits for the provider's `RemoteViews` to arrive in
 * the host view, then taps it and expects the toggle at the sink.
 */
@RunWith(AndroidJUnit4::class)
class WidgetPlacementTest {
    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val context: Context = instrumentation.targetContext
    private val manager = AppWidgetManager.getInstance(context)
    private val host = AppWidgetHost(context, HOST_ID)
    private val events = CopyOnWriteArrayList<Event>()
    private var widgetId = AppWidgetManager.INVALID_APPWIDGET_ID

    @Before
    fun setUp() {
        HabitWidgets.install(
            object : WidgetActionSink {
                override fun send(event: Event) {
                    events += event
                }

                // Unused here: only the configure activity reads it.
                override val viewModel: ViewModel get() = error("no view model in this test")
            },
        )
        // Lets this app bind widgets without the system's confirmation dialog.
        shell("appwidget grantbind --package ${context.packageName} --user 0")
        instrumentation.runOnMainSync { host.startListening() }
        widgetId = host.allocateAppWidgetId()
    }

    @After
    fun tearDown() {
        val bound = manager.getAppWidgetInfo(widgetId) != null
        instrumentation.runOnMainSync {
            host.deleteAppWidgetId(widgetId)
            host.stopListening()
        }
        // The provider's onDeleted (`WidgetEvent.Removed`) arrives by
        // broadcast, after this returns: wait for it here, or it reaches the
        // next test's sink.
        if (bound) waitFor("the removal at the sink") { events.firstOrNull { it == Event.Widget(WidgetEvent.Removed(widgetId)) } }
    }

    @Test
    fun a_placed_widget_draws_the_stored_view_and_a_tap_toggles_today() {
        val provider = ComponentName(context, CheckmarkWidgetReceiver::class.java)
        assertTrue("bind $provider", manager.bindAppWidgetIdIfAllowed(widgetId, provider))
        lateinit var hostView: AppWidgetHostView
        instrumentation.runOnMainSync {
            hostView = host.createView(context, widgetId, manager.getAppWidgetInfo(widgetId))
            hostView.measure(exactly(300), exactly(380))
            hostView.layout(0, 0, 300, 380)
        }

        WidgetDataStore.put(context, widgetId, WidgetViewModel.Single(meditate))

        // The provider's composition reaches the host as RemoteViews.
        val image =
            waitFor("the widget's bitmap") {
                find(hostView) { it is ImageView && it.contentDescription == meditate.title && it.drawable != null }
            }
        val clickable = generateSequence(image) { it.parent as? View }.firstOrNull { it.hasOnClickListeners() }
        assertNotNull("a clickable view around the bitmap", clickable)
        instrumentation.runOnMainSync { clickable!!.performClick() }

        val toggle = Event.Widget(WidgetEvent.ToggleRepetition(meditate.uuid, meditate.day))
        val refresh = Event.Widget(WidgetEvent.Refresh)
        waitFor("the toggle at the sink") { events.firstOrNull { it == toggle } }
        // Binding ran the provider's onUpdate, which asks the core for fresh data.
        waitFor("the refresh at the sink") { events.firstOrNull { it == refresh } }
        assertEquals(listOf<Event>(toggle), events.filter { it != refresh })
    }

    @Test
    fun a_new_view_replaces_the_drawn_one() {
        val provider = ComponentName(context, CheckmarkWidgetReceiver::class.java)
        assertTrue(manager.bindAppWidgetIdIfAllowed(widgetId, provider))
        lateinit var hostView: AppWidgetHostView
        instrumentation.runOnMainSync {
            hostView = host.createView(context, widgetId, manager.getAppWidgetInfo(widgetId))
        }
        WidgetDataStore.put(context, widgetId, WidgetViewModel.Single(meditate))
        waitFor("the first view") { find(hostView) { it.contentDescription == meditate.title } }

        WidgetDataStore.put(context, widgetId, WidgetViewModel.Error("Habit deleted / not found"))
        waitFor("the error view") {
            find(hostView) { it is android.widget.TextView && it.text.toString() == "Habit deleted / not found" }
        }
        assertEquals(WidgetViewModel.Error("Habit deleted / not found"), WidgetDataStore.get(context, widgetId))
    }

    @Test
    fun a_stack_lists_one_card_per_habit() {
        val provider = ComponentName(context, CheckmarkWidgetReceiver::class.java)
        assertTrue(manager.bindAppWidgetIdIfAllowed(widgetId, provider))
        lateinit var hostView: AppWidgetHostView
        instrumentation.runOnMainSync {
            hostView = host.createView(context, widgetId, manager.getAppWidgetInfo(widgetId))
            hostView.measure(exactly(300), exactly(380))
            hostView.layout(0, 0, 300, 380)
        }
        val cards = listOf(meditate, meditate.copy(uuid = "00000000000000000000000000000002", title = "Gym"))
        WidgetDataStore.put(context, widgetId, WidgetViewModel.Stack(StackWidgetViewModel(WidgetKind.CHECKMARK, cards, "Checkmark Stack Widget")))

        // The launcher-side StackView gets the cards through the in-memory collection adapter.
        val stack = waitFor("the stack's adapter") { find(hostView) { it is StackView && it.adapter?.count == 2 } as StackView? }
        var titles = emptyList<CharSequence?>()
        instrumentation.runOnMainSync {
            titles =
                (0 until 2).map { i ->
                    val card = stack.adapter.getView(i, null, stack)
                    findIn(card) { it is ImageView && it.drawable != null }?.contentDescription
                }
        }
        assertEquals(listOf<CharSequence?>("Meditate", "Gym"), titles)
    }

    private fun shell(command: String) {
        instrumentation.uiAutomation.executeShellCommand(command).use { fd ->
            android.os.ParcelFileDescriptor.AutoCloseInputStream(fd).readBytes()
        }
    }

    private fun exactly(px: Int) = View.MeasureSpec.makeMeasureSpec(px, View.MeasureSpec.EXACTLY)

    private fun find(root: View, predicate: (View) -> Boolean): View? {
        var found: View? = null
        instrumentation.runOnMainSync { found = findIn(root, predicate) }
        return found
    }

    private fun findIn(view: View, predicate: (View) -> Boolean): View? {
        if (predicate(view)) return view
        if (view is ViewGroup) {
            for (i in 0 until view.childCount) findIn(view.getChildAt(i), predicate)?.let { return it }
        }
        return null
    }

    private fun <T : Any> waitFor(what: String, timeoutMs: Long = 20_000, probe: () -> T?): T {
        val deadline = SystemClock.uptimeMillis() + timeoutMs
        while (SystemClock.uptimeMillis() < deadline) {
            probe()?.let { return it }
            SystemClock.sleep(100)
        }
        throw AssertionError("timed out waiting for $what")
    }

    companion object {
        private const val HOST_ID = 4711

        val meditate =
            HabitWidgetViewModel(
                uuid = "00000000000000000000000000000001",
                title = "Meditate",
                color = 7,
                backgroundAlpha = 255,
                shadowAlpha = 79,
                tap = WidgetTap.TOGGLETODAY,
                day = 5503,
                content =
                    WidgetContent.Checkmark(
                        CheckmarkWidgetContent(
                            checked = true,
                            ringFraction = 0.84f,
                            label = CheckmarkLabel.Glyph(Glyph.CHECK),
                            strokedLabel = false,
                        ),
                    ),
            )
    }
}
