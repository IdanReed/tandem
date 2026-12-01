package com.idanreed.habits.effects

import android.content.Context
import com.idanreed.habits.shared.WidgetData
import com.idanreed.habits.shared.WidgetsOperation
import com.idanreed.habits.widgets.WidgetDataStore
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow

/**
 * The core's `Widgets` effect: every placed widget's view goes to `:widgets`'
 * `WidgetDataStore`, which stores it and redraws that widget
 * (docs/android-widgets.md). Non-blocking, main-thread safe.
 */
class WidgetEffects(private val context: Context) {
    private val _latest = MutableStateFlow<List<WidgetData>>(emptyList())

    /** The last `Update` (a test hook). */
    val latest: StateFlow<List<WidgetData>> = _latest.asStateFlow()

    fun handle(op: WidgetsOperation) {
        when (op) {
            is WidgetsOperation.Update -> {
                _latest.value = op.widgets
                WidgetDataStore.putAll(context, op.widgets)
            }
        }
    }
}
