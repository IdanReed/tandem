package com.idanreed.habits.ui.show

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.idanreed.habits.R
import com.idanreed.habits.shared.AppEvent
import com.idanreed.habits.shared.DetailEvent
import com.idanreed.habits.shared.Event
import com.idanreed.habits.shared.ShowHabitViewModel
import com.idanreed.habits.shared.ShowMenuAction
import com.idanreed.habits.ui.common.Toolbar
import com.idanreed.habits.ui.common.ToolbarIcon
import com.idanreed.habits.ui.theme.LocalHabitsColors

/**
 * Stand-in for the habit screen until C2's `:charts` module lands with the
 * real `ShowHabitScreen(vm, onEvent)` (cards, charts, history editor). It
 * keeps the same signature so the swap is one import: the toolbar in the
 * habit's colour, the edit action and the subtitle. The `detail.scroll` and
 * `card.*` tags are the T5 parity contract (tools/parity/screens.json).
 */
@Composable
fun ShowHabitScreen(vm: ShowHabitViewModel, onEvent: (Event) -> Unit, modifier: Modifier = Modifier) {
    val colors = LocalHabitsColors.current
    Column(modifier.fillMaxSize().background(colors.windowBg).testTag("show-habit")) {
        Toolbar(
            title = vm.title,
            background = colors.toolbar(vm.color),
            onBack = { onEvent(Event.App(AppEvent.Back)) },
            backTag = "show-back",
        ) {
            if (vm.menu.any { it.action == ShowMenuAction.EDIT }) {
                ToolbarIcon(R.drawable.ic_action_edit_dark, "Edit", "show-edit", {
                    onEvent(Event.Detail(DetailEvent.Menu(ShowMenuAction.EDIT)))
                })
            }
        }
        Column(Modifier.weight(1f).fillMaxWidth().verticalScroll(rememberScrollState()).testTag("detail.scroll")) {
            Column(Modifier.fillMaxWidth().background(colors.headerBg).padding(16.dp).testTag("card.subtitle")) {
                vm.subtitle.question?.let { Text(it, color = colors.palette(vm.color), fontSize = 16.sp) }
                Text(
                    listOfNotNull(vm.subtitle.frequencyLabel, vm.subtitle.reminderLabel).joinToString("   "),
                    color = colors.contrast60,
                    fontSize = 14.sp,
                    modifier = Modifier.padding(top = 8.dp),
                )
            }
        }
    }
}
