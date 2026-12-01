package com.idanreed.habits.widgets

import android.content.Context
import com.idanreed.habits.shared.WidgetData
import com.idanreed.habits.shared.WidgetsOperation
import java.io.File
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow

/**
 * Where widget payloads go. The Glance widgets (C2's `:widgets` module,
 * `WidgetDataStore.put(widgetId, payload)`) replace [InterimWidgetSink] when
 * they land; until then the latest payloads are kept so nothing is lost.
 */
fun interface WidgetSink {
    fun put(widgets: List<WidgetData>)
}

/** Keeps each placed widget's latest bincode `WidgetData` in `files/widgets/`. */
class InterimWidgetSink(context: Context) : WidgetSink {
    private val dir = File(context.filesDir, "widgets")

    override fun put(widgets: List<WidgetData>) {
        dir.mkdirs()
        val keep = widgets.map { "${it.widgetId}.bin" }.toSet()
        dir.listFiles()?.filter { it.name !in keep }?.forEach { it.delete() }
        for (w in widgets) File(dir, "${w.widgetId}.bin").writeBytes(w.bincodeSerialize())
    }
}

/** The core's `Widgets` effect: redraw every placed widget. */
class WidgetEffects(var sink: WidgetSink) {
    private val _latest = MutableStateFlow<List<WidgetData>>(emptyList())

    /** The last `Update` (a test hook, and for C2's integration). */
    val latest: StateFlow<List<WidgetData>> = _latest.asStateFlow()

    fun handle(op: WidgetsOperation) {
        when (op) {
            is WidgetsOperation.Update -> {
                _latest.value = op.widgets
                sink.put(op.widgets)
            }
        }
    }
}
