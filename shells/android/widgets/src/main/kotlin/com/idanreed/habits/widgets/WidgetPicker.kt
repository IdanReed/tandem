package com.idanreed.habits.widgets

import android.appwidget.AppWidgetManager
import android.content.Intent
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.compose.foundation.background
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicText
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Checkbox
import androidx.compose.material3.CheckboxDefaults
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.idanreed.habits.shared.AppEvent
import com.idanreed.habits.shared.Event
import com.idanreed.habits.shared.RouteVm
import com.idanreed.habits.shared.ThemeVm
import com.idanreed.habits.shared.WidgetEvent
import com.idanreed.habits.shared.WidgetPickerViewModel

/**
 * The widget configuration (upstream `HabitPickerDialog` and its boolean /
 * numerical subclasses): asks the core for the picker of this widget's type
 * (`WidgetEvent.Configure`), shows `ViewModel.widget_config`, and answers
 * `WidgetEvent.Picked`. Tapping a habit picks it, as upstream; a long press
 * starts picking several, for a stacked widget.
 */
class WidgetConfigureActivity : ComponentActivity() {
    private var widgetId = AppWidgetManager.INVALID_APPWIDGET_ID
    private var picked = false

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        widgetId = intent.extras?.getInt(AppWidgetManager.EXTRA_APPWIDGET_ID, widgetId) ?: widgetId
        setResult(RESULT_CANCELED, result())
        val sink = HabitWidgets.sink
        val provider = AppWidgetManager.getInstance(this).getAppWidgetInfo(widgetId)?.provider
        val kind = HabitWidgets.kindOfProvider(provider?.className)
        if (sink == null || kind == null || widgetId == AppWidgetManager.INVALID_APPWIDGET_ID) {
            finish()
            return
        }
        if (savedInstanceState == null) sink.send(Event.Widget(WidgetEvent.Configure(widgetId, kind)))
        setContent {
            val vm = sink.viewModel
            val config = vm.widgetConfig?.takeIf { it.widgetId == widgetId }
            if (config != null) {
                WidgetPickerScreen(config.picker, vm.theme) { habits ->
                    picked = true
                    sink.send(Event.Widget(WidgetEvent.Picked(widgetId, habits)))
                    setResult(RESULT_OK, result())
                    finish()
                }
            }
        }
    }

    override fun onDestroy() {
        // Cancelled: close the picker the core opened (it is the top route).
        val sink = HabitWidgets.sink
        if (isFinishing && !picked && sink != null) {
            val vm = sink.viewModel
            if (vm.widgetConfig?.widgetId == widgetId && vm.stack.lastOrNull() == RouteVm.WIDGETCONFIG && vm.dialog == null) {
                sink.send(Event.App(AppEvent.Back))
            }
        }
        super.onDestroy()
    }

    private fun result() = Intent().putExtra(AppWidgetManager.EXTRA_APPWIDGET_ID, widgetId)
}

/**
 * The habit list of `widget_configure_activity.xml` (`simple_list_item_1`
 * rows), or `widget_empty_activity.xml`'s message. `onPick` gets the uuids.
 */
@Composable
fun WidgetPickerScreen(
    picker: WidgetPickerViewModel,
    theme: ThemeVm,
    modifier: Modifier = Modifier,
    onPick: (List<String>) -> Unit,
) {
    // Theme.AppCompat(.Light).Dialog: background_floating_material_*, primary text.
    val background = if (theme.dark) Color(0xFF424242) else Color.White
    val text = if (theme.dark) Color.White else Color(0xDE000000)
    val selected = remember { mutableStateListOf<String>() }
    val width = (LocalConfiguration.current.screenWidthDp * 0.95f).dp
    Column(
        modifier
            .width(width)
            .clip(RoundedCornerShape(2.dp))
            .background(background)
            .testTag("widget-picker"),
    ) {
        val empty = picker.emptyMessage
        if (empty != null) {
            Box(Modifier.width(250.dp).heightIn(min = 150.dp).align(Alignment.CenterHorizontally), contentAlignment = Alignment.Center) {
                BasicText(empty, style = TextStyle(color = text, fontSize = 16.sp, textAlign = TextAlign.Center))
            }
            return@Column
        }
        Column(Modifier.weight(1f, fill = false).verticalScroll(rememberScrollState())) {
            for (item in picker.items) {
                val checked = item.uuid in selected
                Row(
                    Modifier
                        .fillMaxWidth()
                        .heightIn(min = 48.dp)
                        .combinedClickable(
                            onClick = {
                                when {
                                    selected.isEmpty() -> onPick(listOf(item.uuid))
                                    checked -> selected.remove(item.uuid)
                                    else -> selected.add(item.uuid)
                                }
                            },
                            onLongClick = { if (checked) selected.remove(item.uuid) else selected.add(item.uuid) },
                        )
                        .padding(start = 24.dp, end = 16.dp)
                        .testTag("widget-picker:${item.name}"),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    BasicText(item.name, Modifier.weight(1f), style = TextStyle(color = text, fontSize = 16.sp))
                    if (selected.isNotEmpty()) {
                        Checkbox(
                            checked = checked,
                            onCheckedChange = null,
                            modifier = Modifier.size(24.dp),
                            colors = CheckboxDefaults.colors(checkedColor = text, uncheckedColor = text.copy(alpha = 0.54f)),
                        )
                    }
                }
            }
        }
        if (selected.isNotEmpty()) {
            TextButton(
                onClick = { onPick(picker.items.map { it.uuid }.filter { it in selected }) },
                modifier = Modifier.align(Alignment.End).padding(8.dp).testTag("widget-picker-ok"),
            ) {
                BasicText(stringResource(android.R.string.ok), style = TextStyle(color = text, fontSize = 14.sp))
            }
        }
    }
}
