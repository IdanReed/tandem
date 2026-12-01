package com.idanreed.habits.widgets

import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Handler
import android.os.Looper
import android.util.Log
import com.idanreed.habits.shared.Event
import com.idanreed.habits.shared.ViewModel
import com.idanreed.habits.shared.WidgetEvent
import com.idanreed.habits.shared.WidgetKind

/**
 * How the widgets reach the core. `:app` implements it over its `Core` and
 * registers it with [HabitWidgets.install] in `Application.onCreate`, so it
 * is there before any widget receiver or activity runs.
 */
interface WidgetActionSink {
    /** Send `event` to the core (`Core.update`). Always called on the main thread. */
    fun send(event: Event)

    /**
     * The core's current view model. Read during composition by the habit
     * picker (`widget_config`, `theme`, `stack`), so back it with Compose
     * snapshot state (e.g. `Core.view`), and recomposition follows the core.
     */
    val viewModel: ViewModel
}

/** The registry for the [WidgetActionSink], and the widget kinds' receivers. */
object HabitWidgets {
    private const val TAG = "HabitWidgets"
    private val main = Handler(Looper.getMainLooper())

    @Volatile
    var sink: WidgetActionSink? = null
        private set

    /** Registers the app's sink. Call once from `Application.onCreate`. */
    fun install(sink: WidgetActionSink) {
        this.sink = sink
    }

    /** Sends `event` through the sink on the main thread (dropped, logged, if none). */
    fun send(event: Event) {
        val run: () -> Unit = {
            val s = sink
            if (s == null) {
                Log.w(TAG, "no WidgetActionSink installed; dropped $event")
            } else {
                s.send(event)
            }
        }
        if (Looper.myLooper() == Looper.getMainLooper()) run() else main.post(run)
    }

    fun send(event: WidgetEvent) = send(Event.Widget(event))

    /** The receiver class of each widget kind (the provider `android:configure` resolves). */
    internal val receivers: Map<WidgetKind, Class<*>> =
        mapOf(
            WidgetKind.CHECKMARK to CheckmarkWidgetReceiver::class.java,
            WidgetKind.FREQUENCY to FrequencyWidgetReceiver::class.java,
            WidgetKind.SCORE to ScoreWidgetReceiver::class.java,
            WidgetKind.HISTORY to HistoryWidgetReceiver::class.java,
            WidgetKind.STREAKS to StreakWidgetReceiver::class.java,
            WidgetKind.TARGET to TargetWidgetReceiver::class.java,
        )

    internal fun kindOfProvider(className: String?): WidgetKind? =
        receivers.entries.firstOrNull { it.value.name == className }?.key
}

/** Core events carried by widget `PendingIntent`s, as bincode. */
internal object WidgetIntents {
    const val EXTRA_EVENT = "com.idanreed.habits.widgets.EVENT"

    /** A unique data URI keeps distinct `PendingIntent`s from overwriting each other. */
    private fun uri(widgetId: Int, tag: String) = Uri.parse("habits-widget://$widgetId/$tag")

    fun broadcast(context: Context, widgetId: Int, tag: String, event: WidgetEvent): Intent =
        Intent(context, WidgetActionReceiver::class.java)
            .setData(uri(widgetId, tag))
            .putExtra(EXTRA_EVENT, Event.Widget(event).bincodeSerialize())

    fun activity(context: Context, widgetId: Int, tag: String, event: WidgetEvent): Intent =
        Intent(context, WidgetActionActivity::class.java)
            .setData(uri(widgetId, tag))
            .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            .putExtra(EXTRA_EVENT, Event.Widget(event).bincodeSerialize())

    /** A collection item's fill-in: only the event (and a distinct URI). */
    fun fillIn(widgetId: Int, tag: String, event: WidgetEvent): Intent =
        Intent()
            .setData(uri(widgetId, tag))
            .putExtra(EXTRA_EVENT, Event.Widget(event).bincodeSerialize())

    fun eventOf(intent: Intent?): Event? =
        intent?.getByteArrayExtra(EXTRA_EVENT)?.let {
            runCatching { Event.bincodeDeserialize(it) }.getOrNull()
        }
}
