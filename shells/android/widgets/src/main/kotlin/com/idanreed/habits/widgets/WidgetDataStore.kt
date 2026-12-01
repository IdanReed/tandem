package com.idanreed.habits.widgets

import android.appwidget.AppWidgetManager
import android.content.Context
import android.util.Log
import androidx.glance.appwidget.GlanceAppWidgetManager
import com.idanreed.habits.shared.WidgetData
import com.idanreed.habits.shared.WidgetViewModel
import java.io.File
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.Executors
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.asCoroutineDispatcher
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.launch

/**
 * What each placed widget shows: the core's `WidgetViewModel` per
 * platform widget id, kept in memory and in `files/widgets/<id>.bin`
 * (bincode), so a widget redraws after a reboot or a process death without
 * waiting for the core.
 *
 * `:app`'s `Widgets` effect handler calls [putAll] with
 * `WidgetsOperation.Update.widgets`. Each put redraws that widget. Writes
 * go to one background thread in call order; reads see the newest put at once.
 */
object WidgetDataStore {
    private const val TAG = "WidgetDataStore"
    private val io = Executors.newSingleThreadExecutor { Thread(it, "widget-data-store") }
    private val scope = CoroutineScope(SupervisorJob() + io.asCoroutineDispatcher())
    private val flows = ConcurrentHashMap<Int, MutableStateFlow<WidgetViewModel?>>()

    private fun dir(context: Context) = File(context.applicationContext.filesDir, "widgets")

    private fun file(context: Context, widgetId: Int) = File(dir(context), "$widgetId.bin")

    /** Stores and draws every widget of a `Widgets::Update` effect. */
    fun putAll(context: Context, widgets: List<WidgetData>) {
        for (w in widgets) put(context, w.widgetId, w.view)
    }

    /** Stores what widget `widgetId` shows, then redraws it. */
    fun put(context: Context, widgetId: Int, view: WidgetViewModel) {
        val app = context.applicationContext
        // No disk read: the put replaces whatever the file held.
        flows.compute(widgetId) { _, flow ->
            (flow ?: MutableStateFlow<WidgetViewModel?>(null)).also { it.value = view }
        }
        val bytes = view.bincodeSerialize()
        scope.launch {
            write(app, widgetId, bytes)
            redraw(app, widgetId)
        }
    }

    /** The stored view of `widgetId`, or null before the core sent one. */
    fun get(context: Context, widgetId: Int): WidgetViewModel? = flow(context, widgetId).value

    /** Forgets a deleted widget. */
    fun remove(context: Context, widgetId: Int) {
        val app = context.applicationContext
        flows.remove(widgetId)
        scope.launch { file(app, widgetId).delete() }
    }

    /** Tests: waits for queued writes and redraws. */
    internal fun awaitWrites() {
        io.submit {}.get()
    }

    /** Tests: forgets the in-memory copies, as a new process would. */
    internal fun forgetCached() = flows.clear()

    /** Observed by the running Glance session, so a put recomposes it. */
    internal fun flow(context: Context, widgetId: Int): StateFlow<WidgetViewModel?> =
        flowOf(context, widgetId)

    private fun flowOf(context: Context, widgetId: Int): MutableStateFlow<WidgetViewModel?> =
        flows.getOrPut(widgetId) { MutableStateFlow(read(context, widgetId)) }

    private fun read(context: Context, widgetId: Int): WidgetViewModel? {
        val f = file(context, widgetId)
        if (!f.exists()) return null
        return runCatching { WidgetViewModel.bincodeDeserialize(f.readBytes()) }
            .onFailure { Log.w(TAG, "unreadable widget data for $widgetId", it) }
            .getOrNull()
    }

    private fun write(context: Context, widgetId: Int, bytes: ByteArray) {
        val d = dir(context)
        d.mkdirs()
        val tmp = File(d, "$widgetId.tmp")
        tmp.writeBytes(bytes)
        if (!tmp.renameTo(file(context, widgetId))) Log.w(TAG, "could not store widget $widgetId")
    }

    /** Asks the widget's Glance provider to recompose it (starting a session if none runs). */
    private suspend fun redraw(context: Context, widgetId: Int) {
        val info = AppWidgetManager.getInstance(context).getAppWidgetInfo(widgetId) ?: return
        val kind = HabitWidgets.kindOfProvider(info.provider.className) ?: return
        runCatching {
            val glanceId = GlanceAppWidgetManager(context).getGlanceIdBy(widgetId)
            HabitGlanceWidget.of(kind).update(context, glanceId)
        }.onFailure { Log.w(TAG, "could not redraw widget $widgetId", it) }
    }
}
