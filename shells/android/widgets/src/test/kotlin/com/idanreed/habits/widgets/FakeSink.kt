package com.idanreed.habits.widgets

import com.idanreed.habits.shared.Event
import com.idanreed.habits.shared.ViewModel
import com.idanreed.habits.shared.WidgetConfigVm
import com.idanreed.habits.shared.WidgetKind
import com.idanreed.habits.shared.WidgetPickerViewModel
import com.idanreed.habits.testing.Fixtures

/** A recording [WidgetActionSink] over the `app__list` view model. */
class FakeSink(override var viewModel: ViewModel = Fixtures.load("app__list")) : WidgetActionSink {
    val events = mutableListOf<Event>()

    override fun send(event: Event) {
        events += event
    }

    /** The core's state after `Configure { widgetId, kind }`: the picker is open. */
    fun configuring(widgetId: Int, kind: WidgetKind, picker: WidgetPickerViewModel) {
        viewModel = viewModel.copy(widgetConfig = WidgetConfigVm(widgetId, kind, picker))
    }
}
