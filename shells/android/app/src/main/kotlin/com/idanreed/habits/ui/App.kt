package com.idanreed.habits.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import com.idanreed.habits.shared.AppEvent
import com.idanreed.habits.shared.Event
import com.idanreed.habits.shared.RouteVm
import com.idanreed.habits.shared.ViewModel
import com.idanreed.habits.ui.about.AboutScreen
import com.idanreed.habits.ui.dialogs.DialogHost
import com.idanreed.habits.ui.edit.EditScreen
import com.idanreed.habits.ui.intro.IntroScreen
import com.idanreed.habits.ui.list.ListScreen
import com.idanreed.habits.ui.settings.SettingsScreen
import com.idanreed.habits.charts.ShowHabitScreen
import com.idanreed.habits.ui.theme.HabitsTheme
import com.idanreed.habits.ui.theme.LocalHabitsColors

/**
 * The whole UI as a function of the core's [ViewModel]: the theme, the top
 * route of `stack` and the open dialog. Navigation is the core's; the shell
 * draws the last route.
 */
@Composable
fun AppContent(vm: ViewModel, onEvent: (Event) -> Unit, openUrl: (String) -> Unit, modifier: Modifier = Modifier) {
    HabitsTheme(vm.theme) {
        val colors = LocalHabitsColors.current
        Box(modifier.fillMaxSize().background(colors.windowBg)) {
            if (vm.loading) {
                Box(Modifier.fillMaxSize().testTag("loading"))
                return@Box
            }
            val list = @Composable { ListScreen(vm.list, onEvent) }
            // WIDGETCONFIG belongs to :widgets' configure activity, which
            // runs over us: keep drawing the route below it.
            when (vm.stack.lastOrNull { it != RouteVm.WIDGETCONFIG } ?: RouteVm.LIST) {
                RouteVm.LIST -> list()
                // :charts; the history editor is its dialog, and the core's
                // popups (DialogHost below) stack above it.
                RouteVm.DETAIL ->
                    vm.detail?.let { ShowHabitScreen(it, onEvent, theme = vm.theme, historyEditor = vm.historyEditor) }
                        ?: list()
                RouteVm.EDIT -> vm.edit?.let { EditScreen(it, onEvent) } ?: list()
                RouteVm.SETTINGS -> vm.settings?.let { SettingsScreen(it, vm.sync, onEvent) } ?: list()
                RouteVm.INTRO -> vm.intro?.let { IntroScreen(it, onEvent) } ?: list()
                RouteVm.ABOUT -> vm.about?.let { AboutScreen(it, onEvent, openUrl) } ?: list()
                RouteVm.WIDGETCONFIG -> list()
            }
            vm.dialog?.let { DialogHost(it, onEvent) }
        }
    }
}
