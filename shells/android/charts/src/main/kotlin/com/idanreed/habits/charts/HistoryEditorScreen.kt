package com.idanreed.habits.charts

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.min
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import com.idanreed.habits.shared.AppEvent
import com.idanreed.habits.shared.DetailEvent
import com.idanreed.habits.shared.Event
import com.idanreed.habits.shared.HistoryEditorViewModel
import com.idanreed.habits.shared.ThemeVm

/**
 * The history editor (upstream `HistoryEditorDialog`): the calendar in a
 * dialog as wide as the screen and at most 350dp tall, its squares sized by
 * `padding` 10dp. A tap sends `DetailEvent.HistoryTapped`, a long press
 * `HistoryLongPressed` (the core decides what each does, as the cells'
 * `edit` describes); dismissing sends `AppEvent.Back`.
 *
 * The core opens its popups (`ViewModel.dialog`) over this one: compose them
 * after it so they stack on top.
 */
@Composable
fun HistoryEditorScreen(
    vm: HistoryEditorViewModel,
    onEvent: (Event) -> Unit,
    theme: ThemeVm = ThemeVm(dark = false, pureBlack = false),
) {
    Dialog(
        onDismissRequest = { onEvent(Event.App(AppEvent.Back)) },
        properties = DialogProperties(usePlatformDefaultWidth = false),
    ) {
        HistoryEditorContent(vm, onEvent, theme = theme)
    }
}

/** The editor's window content: full width, `min(screen, 350dp)` tall, inset 16dp. */
@Composable
fun HistoryEditorContent(
    vm: HistoryEditorViewModel,
    onEvent: (Event) -> Unit,
    modifier: Modifier = Modifier,
    theme: ThemeVm = ThemeVm(dark = false, pureBlack = false),
) {
    val colors = ChartColors.of(theme)
    val height = min(LocalConfiguration.current.screenHeightDp.dp, 350.dp)
    Box(modifier.fillMaxWidth().height(height).padding(16.dp)) {
        HistoryChart(
            vm.chart,
            colors,
            colors.palette(vm.color),
            Modifier
                .fillMaxSize()
                .clip(RoundedCornerShape(2.dp))
                .background(Color(colors.cardBackground))
                .testTag("history-editor"),
            padding = 10.0,
        ) { cell, long ->
            val event =
                if (long) DetailEvent.HistoryLongPressed(cell.day) else DetailEvent.HistoryTapped(cell.day)
            onEvent(Event.Detail(event))
        }
    }
}
