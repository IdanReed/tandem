package com.idanreed.habits.ui.widgetconfig

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.idanreed.habits.shared.Event
import com.idanreed.habits.shared.WidgetConfigVm
import com.idanreed.habits.shared.WidgetEvent
import com.idanreed.habits.ui.common.HabitsDialog
import com.idanreed.habits.ui.common.AlertFrame
import com.idanreed.habits.ui.common.dialogText
import com.idanreed.habits.ui.theme.LocalHabitsColors

/**
 * Upstream `HabitPickerDialog` for a newly placed widget: the habits the
 * widget kind accepts; picking one sends `WidgetEvent::Picked`. C2's widget
 * configuration activity drives this route.
 */
@Composable
fun WidgetConfigScreen(vm: WidgetConfigVm, onEvent: (Event) -> Unit, onDismiss: () -> Unit) {
    val colors = LocalHabitsColors.current
    Box(Modifier.fillMaxSize().background(colors.windowBg)) {
        HabitsDialog(onDismissRequest = onDismiss) {
            AlertFrame(null, buttons = emptyList()) {
                val empty = vm.picker.emptyMessage
                if (empty != null) {
                    Text(empty, color = colors.dialogText, fontSize = 16.sp, modifier = Modifier.padding(24.dp))
                } else {
                    LazyColumn(Modifier.padding(vertical = 8.dp)) {
                        itemsIndexed(vm.picker.items) { i, item ->
                            Text(
                                item.name,
                                color = colors.dialogText,
                                fontSize = 16.sp,
                                modifier =
                                    Modifier.fillMaxWidth()
                                        .clickable { onEvent(Event.Widget(WidgetEvent.Picked(vm.widgetId, listOf(item.uuid)))) }
                                        .padding(horizontal = 24.dp, vertical = 14.dp)
                                        .testTag("widget-pick:$i"),
                            )
                        }
                    }
                }
            }
        }
        Box(Modifier.align(Alignment.Center))
    }
}
