package com.idanreed.habits.charts

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.windowInsetsBottomHeight
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.em
import androidx.compose.ui.unit.sp
import androidx.compose.ui.zIndex
import com.idanreed.habits.shared.AppEvent
import com.idanreed.habits.shared.DetailEvent
import com.idanreed.habits.shared.Event
import com.idanreed.habits.shared.HistoryEditorViewModel
import com.idanreed.habits.shared.ShowHabitViewModel
import com.idanreed.habits.shared.ShowMenuItem
import com.idanreed.habits.shared.ThemeVm

/**
 * The habit screen (upstream `ShowHabitActivity` / `show_habit.xml`): the
 * toolbar with its menu, then the cards the view model carries, in order.
 *
 * Every interaction is sent as a core [Event]: the up arrow `AppEvent.Back`,
 * menu items `DetailEvent.Menu`, the spinners `ScoreSpinnerChanged` /
 * `BarSpinnerChanged`, the calendar's edit button `OpenHistoryEditor`.
 *
 * @param theme `ViewModel.theme` (light, dark, pure black).
 * @param historyEditor `ViewModel.history_editor`: shown as a dialog over
 *   the screen while set (see [HistoryEditorScreen]).
 */
@Composable
fun ShowHabitScreen(
    vm: ShowHabitViewModel,
    onEvent: (Event) -> Unit,
    modifier: Modifier = Modifier,
    theme: ThemeVm = ThemeVm(dark = false, pureBlack = false),
    historyEditor: HistoryEditorViewModel? = null,
) {
    val colors = ChartColors.of(theme)
    val habitColor = colors.palette(vm.color)
    fun detail(event: DetailEvent) = onEvent(Event.Detail(event))

    Column(modifier.fillMaxSize().background(Color(colors.windowBackground))) {
        Toolbar(
            title = vm.title,
            background = colors.toolbar ?: habitColor,
            menu = vm.menu,
            onBack = { onEvent(Event.App(AppEvent.Back)) },
            onMenu = { detail(DetailEvent.Menu(it.action)) },
        )
        Column(
            Modifier
                .fillMaxSize()
                .verticalScroll(rememberScrollState())
                .testTag(ShowHabitTags.SCROLL),
        ) {
            // Elevation 2dp over the cards' 1dp: its shadow falls on the next card.
            SubtitleCard(vm.subtitle, colors, habitColor, Modifier.zIndex(1f))
            vm.notes?.let { NotesCard(it, colors) }
            vm.overview?.let { OverviewCard(it, colors, habitColor) }
            vm.target?.let { TargetCard(it, colors, habitColor) }
            ScoreCard(vm.score, colors, habitColor, { detail(DetailEvent.ScoreSpinnerChanged(it)) })
            BarCard(vm.bar, colors, habitColor, { detail(DetailEvent.BarSpinnerChanged(it)) })
            HistoryCard(vm.history, colors, habitColor, { detail(DetailEvent.OpenHistoryEditor) })
            StreakCard(vm.streaks, colors, habitColor)
            FrequencyCard(vm.frequency, colors, habitColor)
            Spacer(Modifier.windowInsetsBottomHeight(WindowInsets.navigationBars))
        }
    }
    historyEditor?.let { HistoryEditorScreen(it, onEvent, theme = theme) }
}

/**
 * `@style/Toolbar` as `setupToolbar` styles it: `?actionBarSize` (56dp) in
 * the habit colour (light theme) or `colorPrimary`, elevation 2dp (drawn
 * over the cards, T5 D13), a 56dp navigation button and the white 20sp
 * medium title at 72dp, then the action items: `ic_action_edit_dark` (32dp,
 * so 56dp wide with AppCompat's 12dp either side) and the 40dp overflow
 * button (6dp, the 24dp icon, 10dp; T5 D7). Children are centred as
 * `Gravity` does, rounding down.
 */
@Composable
private fun Toolbar(
    title: String,
    background: Int,
    menu: List<ShowMenuItem>,
    onBack: () -> Unit,
    onMenu: (ShowMenuItem) -> Unit,
) {
    Box(
        Modifier
            .zIndex(1f)
            .fillMaxWidth()
            .shadow(2.dp)
            .background(Color(background))
            .windowInsetsPadding(WindowInsets.statusBars),
    ) {
        Row(Modifier.fillMaxWidth().height(56.dp), verticalAlignment = GravityCenterVertically) {
            ToolbarIcon(Icons.ArrowBack, stringResource(R.string.charts_navigate_up), Modifier.width(56.dp).fillMaxHeight(), onBack)
            Spacer(Modifier.width(16.dp))
            ViewText(
                title,
                20.sp,
                android.graphics.Color.WHITE,
                Modifier.weight(1f),
                weight = FontWeight.Medium,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                // MDC's toolbar title appearance (Headline6) tracks 0.0125 em.
                tracking = 0.0125.em,
            )
            for (item in menu.filter { it.showAsIcon }) {
                // ic_action_edit_dark is the only icon item (`menu/show_habit.xml`).
                ToolbarIcon(
                    Icons.Edit,
                    item.label,
                    Modifier.height(48.dp).widthIn(min = 48.dp).padding(horizontal = 12.dp),
                    { onMenu(item) },
                    iconSize = 32,
                    tint = 0xFFD8D9D9.toInt(),
                )
            }
            val overflow = menu.filter { !it.showAsIcon }
            if (overflow.isNotEmpty()) {
                var open by remember { mutableStateOf(false) }
                Box {
                    ToolbarIcon(
                        Icons.MoreVert,
                        stringResource(R.string.charts_more_options),
                        Modifier.height(48.dp).padding(start = 6.dp, end = 10.dp).testTag("show-habit-overflow"),
                        { open = true },
                    )
                    DropdownMenu(expanded = open, onDismissRequest = { open = false }) {
                        for (item in overflow) {
                            DropdownMenuItem(
                                text = { Text(item.label) },
                                onClick = {
                                    open = false
                                    onMenu(item)
                                },
                            )
                        }
                    }
                }
            }
        }
    }
}

/** `Gravity.CENTER_VERTICAL`: integer division, the odd pixel below. */
internal val GravityCenterVertically = Alignment.Vertical { size, space -> (space - size) / 2 }

/** An icon centred in [modifier]'s bounds; the click area is the whole box. */
@Composable
private fun ToolbarIcon(
    icon: ImageVector,
    description: String,
    modifier: Modifier,
    onClick: () -> Unit,
    iconSize: Int = 24,
    tint: Int = android.graphics.Color.WHITE,
) {
    Box(Modifier.clickable(onClick = onClick).then(modifier), contentAlignment = Alignment.Center) {
        Image(icon, description, Modifier.size(iconSize.dp), colorFilter = ColorFilter.tint(Color(tint)))
    }
}
