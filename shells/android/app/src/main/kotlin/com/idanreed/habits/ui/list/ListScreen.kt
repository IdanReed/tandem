package com.idanreed.habits.ui.list

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.material3.Checkbox
import androidx.compose.material3.CheckboxDefaults
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.zIndex
import com.idanreed.habits.R
import com.idanreed.habits.shared.CheckItemVm
import com.idanreed.habits.shared.EmptyIcon
import com.idanreed.habits.shared.EmptyVm
import com.idanreed.habits.shared.Event
import com.idanreed.habits.shared.HintVm
import com.idanreed.habits.shared.ListEvent
import com.idanreed.habits.shared.ListVm
import com.idanreed.habits.shared.SearchVm
import com.idanreed.habits.shared.SelectionVm
import com.idanreed.habits.shared.SortArrow
import com.idanreed.habits.shared.SortKind
import com.idanreed.habits.ui.common.Toolbar
import com.idanreed.habits.ui.common.ToolbarIcon
import com.idanreed.habits.ui.common.ToolbarOverflow
import com.idanreed.habits.ui.common.truncated
import com.idanreed.habits.ui.theme.Fa
import com.idanreed.habits.ui.theme.Fonts
import com.idanreed.habits.ui.theme.LocalHabitsColors
import com.idanreed.habits.ui.theme.Material
import com.idanreed.habits.ui.theme.wholePx

/** Upstream `ListHabitsRootView.setupToolbar`: palette colour 17 (or `colorPrimary`). */
private const val LIST_TOOLBAR_COLOR = 17

/**
 * The habit list (upstream `ListHabitsActivity`): toolbar (or search bar, or
 * the selection action mode), the day header, the cards, the empty state
 * and the hint.
 */
@Composable
fun ListScreen(vm: ListVm, onEvent: (Event) -> Unit, modifier: Modifier = Modifier) {
    val colors = LocalHabitsColors.current
    Column(modifier.fillMaxSize().background(colors.windowBg)) {
        val selection = vm.selection
        val search = vm.search
        when {
            selection != null -> SelectionBar(selection, onEvent)
            search != null -> SearchBar(search, onEvent)
            else -> ListToolbar(vm, onEvent)
        }
        BoxWithConstraints(Modifier.weight(1f).fillMaxWidth()) {
            val count = buttonCount(maxWidth, vm.days.size)
            var offset by rememberSaveable { mutableIntStateOf(0) }
            val maxOffset = (vm.days.size - count).coerceAtLeast(0)
            if (offset > maxOffset) offset = maxOffset
            Column(Modifier.fillMaxSize()) {
                Header(vm.days, count, offset, vm.reverseDays, onOffsetChange = { offset = it }, modifier = Modifier.zIndex(1f))
                Box(Modifier.weight(1f).fillMaxWidth()) {
                    HabitList(
                        rows = vm.rows,
                        canReorder = vm.canReorder,
                        count = count,
                        offset = offset,
                        reverse = vm.reverseDays,
                        onEvent = onEvent,
                        contentPadding = WindowInsets.navigationBars.asPaddingValues(),
                    )
                    vm.empty?.let { EmptyList(it, Modifier.align(Alignment.Center)) }
                    vm.hint?.let {
                        Hint(
                            it,
                            onDismiss = { onEvent(Event.List(ListEvent.HintDismissed)) },
                            modifier = Modifier.align(Alignment.BottomCenter),
                        )
                    }
                }
            }
        }
    }
}

@Composable
private fun ListToolbar(vm: ListVm, onEvent: (Event) -> Unit) {
    val colors = LocalHabitsColors.current
    var filterOpen by remember { mutableStateOf(false) }
    var sortOpen by remember { mutableStateOf(false) }
    var overflowOpen by remember { mutableStateOf(false) }
    val send = { e: ListEvent -> onEvent(Event.List(e)) }
    Toolbar(vm.title, colors.toolbar(LIST_TOOLBAR_COLOR)) {
        ToolbarIcon(R.drawable.ic_action_add_dark, vm.addLabel, "add", { send(ListEvent.CreateHabit) })
        Box {
            ToolbarIcon(R.drawable.ic_action_filter_dark, vm.menu.filterLabel, "filter", { filterOpen = true })
            DropdownMenu(expanded = filterOpen, onDismissRequest = { filterOpen = false }) {
                CheckMenuItem(vm.menu.hideArchived, "menu:hide-archived") {
                    filterOpen = false
                    send(ListEvent.ToggleShowArchived)
                }
                CheckMenuItem(vm.menu.hideCompleted, "menu:hide-completed") {
                    filterOpen = false
                    send(ListEvent.ToggleShowCompleted)
                }
                MenuItem(vm.menu.sortLabel, "menu:sort") {
                    filterOpen = false
                    sortOpen = true
                }
                MenuItem(vm.menu.searchLabel, "menu:search") {
                    filterOpen = false
                    send(ListEvent.OpenSearch)
                }
            }
            DropdownMenu(expanded = sortOpen, onDismissRequest = { sortOpen = false }) {
                for (item in vm.menu.sort) {
                    DropdownMenuItem(
                        text = { Text(item.label, fontSize = 16.sp.wholePx) },
                        trailingIcon =
                            item.arrow?.let { arrow ->
                                {
                                    Icon(
                                        painterResource(
                                            if (arrow == SortArrow.UP) R.drawable.ic_arrow_up_dark else R.drawable.ic_arrow_down_dark,
                                        ),
                                        contentDescription = null,
                                        tint = colors.text,
                                    )
                                }
                            },
                        onClick = {
                            sortOpen = false
                            send(
                                when (item.kind) {
                                    SortKind.MANUALLY -> ListEvent.SortManually
                                    SortKind.BYNAME -> ListEvent.SortByName
                                    SortKind.BYCOLOR -> ListEvent.SortByColor
                                    SortKind.BYSCORE -> ListEvent.SortByScore
                                    SortKind.BYSTATUS -> ListEvent.SortByStatus
                                },
                            )
                        },
                        modifier = Modifier.testTag("sort:${item.kind.name.lowercase()}"),
                    )
                }
            }
        }
        Box {
            ToolbarOverflow(stringResource(R.string.more_options), "overflow") { overflowOpen = true }
            DropdownMenu(expanded = overflowOpen, onDismissRequest = { overflowOpen = false }) {
                CheckMenuItem(vm.menu.nightMode, "menu:night-mode") {
                    overflowOpen = false
                    send(ListEvent.ToggleNightMode)
                }
                MenuItem(vm.menu.settingsLabel, "menu:settings") {
                    overflowOpen = false
                    send(ListEvent.OpenSettings)
                }
                MenuItem(vm.menu.helpLabel, "menu:help") {
                    overflowOpen = false
                    send(ListEvent.OpenHelp)
                }
                MenuItem(vm.menu.aboutLabel, "menu:about") {
                    overflowOpen = false
                    send(ListEvent.OpenAbout)
                }
            }
        }
    }
}

@Composable
internal fun MenuItem(label: String, tag: String, onClick: () -> Unit) {
    DropdownMenuItem(text = { Text(label, fontSize = 16.sp.wholePx) }, onClick = onClick, modifier = Modifier.testTag(tag))
}

@Composable
private fun CheckMenuItem(item: CheckItemVm, tag: String, onClick: () -> Unit) {
    val colors = LocalHabitsColors.current
    DropdownMenuItem(
        text = { Text(item.label, fontSize = 16.sp.wholePx) },
        trailingIcon = {
            Checkbox(
                checked = item.checked,
                onCheckedChange = { onClick() },
                colors = CheckboxDefaults.colors(checkedColor = colors.accent),
            )
        },
        onClick = onClick,
        modifier = Modifier.testTag(tag),
    )
}

/** Upstream's toolbar `SearchView`, expanded: the query, and a close button. */
@Composable
private fun SearchBar(search: SearchVm, onEvent: (Event) -> Unit) {
    val colors = LocalHabitsColors.current
    // The query stays local (SearchChanged per keystroke keeps the core in step).
    var query by remember { mutableStateOf(search.query) }
    val focus = remember { FocusRequester() }
    LaunchedEffect(Unit) { runCatching { focus.requestFocus() } }
    Toolbar(
        title = "",
        background = colors.toolbar(LIST_TOOLBAR_COLOR),
        onBack = { onEvent(Event.List(ListEvent.CloseSearch)) },
        backTag = "search-back",
    ) {
        Box(Modifier.weight(1f).padding(end = 4.dp), contentAlignment = Alignment.CenterStart) {
            if (query.isEmpty()) Text(search.hint, color = Color.White.copy(alpha = 0.7f), fontSize = 18.sp.wholePx)
            BasicTextField(
                value = query,
                onValueChange = {
                    query = it
                    onEvent(Event.List(ListEvent.SearchChanged(it)))
                },
                singleLine = true,
                textStyle = TextStyle(color = Color.White, fontSize = 18.sp.wholePx),
                cursorBrush = SolidColor(Color.White),
                modifier = Modifier.fillMaxWidth().focusRequester(focus).testTag("search-field"),
            )
        }
        ToolbarIcon(R.drawable.ic_close, stringResource(R.string.clear_search), "search-close", {
            onEvent(Event.List(ListEvent.CloseSearch))
        })
    }
}

/** Upstream `ListHabitsSelectionMenu` (an action mode over the toolbar). */
@Composable
private fun SelectionBar(selection: SelectionVm, onEvent: (Event) -> Unit) {
    val colors = LocalHabitsColors.current
    var overflowOpen by remember { mutableStateOf(false) }
    val send = { e: ListEvent -> onEvent(Event.List(e)) }
    Toolbar(
        title = selection.title,
        background = colors.actionModeBg,
        onBack = { send(ListEvent.ClearSelection) },
        backTag = "sel:close",
    ) {
        if (selection.canEdit) {
            ToolbarIcon(R.drawable.ic_action_edit_dark, selection.editLabel, "sel:edit", { send(ListEvent.EditSelected) })
        }
        ToolbarIcon(
            R.drawable.ic_action_color_dark,
            selection.colorLabel,
            "sel:color",
            { send(ListEvent.ChangeColorOfSelected) },
        )
        Box {
            ToolbarOverflow(stringResource(R.string.more_options), "sel:overflow") { overflowOpen = true }
            DropdownMenu(expanded = overflowOpen, onDismissRequest = { overflowOpen = false }) {
                @Composable
                fun item(label: String, tag: String, event: ListEvent) =
                    MenuItem(label, tag) {
                        overflowOpen = false
                        send(event)
                    }
                if (selection.canArchive) item(selection.archiveLabel, "sel:archive", ListEvent.ArchiveSelected)
                if (selection.canUnarchive) item(selection.unarchiveLabel, "sel:unarchive", ListEvent.UnarchiveSelected)
                item(selection.categorizeLabel, "sel:categorize", ListEvent.CategorizeSelected)
                item(selection.deleteLabel, "sel:delete", ListEvent.DeleteSelected)
                if (selection.canNotify) item(selection.notifyLabel, "sel:notify", ListEvent.NotifySelected)
            }
        }
    }
}

/** Upstream `EmptyListView`: a 40 sp FontAwesome icon over the message. */
@Composable
private fun EmptyList(empty: EmptyVm, modifier: Modifier = Modifier) {
    val colors = LocalHabitsColors.current
    Column(modifier.testTag("empty"), horizontalAlignment = Alignment.CenterHorizontally) {
        Text(
            if (empty.icon == EmptyIcon.UMBRELLABEACH) Fa.UMBRELLA_BEACH else Fa.STAR_HALF_O,
            fontFamily = Fonts.fontAwesome,
            fontSize = 40.sp.wholePx,
            color = colors.contrast60,
        )
        Spacer(Modifier.height(20.dp))
        Text(empty.text, color = colors.contrast60, fontSize = 14.sp.wholePx)
    }
}

/** Upstream `HintView`: indigo, at the bottom; a tap dismisses it. */
@Composable
private fun Hint(hint: HintVm, onDismiss: () -> Unit, modifier: Modifier = Modifier) {
    Column(
        modifier
            .fillMaxWidth()
            .background(Material.indigo500)
            .clickable(onClick = onDismiss)
            .windowInsetsPadding(WindowInsets.navigationBars)
            .padding(start = 16.dp.truncated, top = 16.dp.truncated, end = 4.dp.truncated, bottom = 16.dp.truncated)
            .testTag("hint"),
    ) {
        Text(hint.title, color = Color.White, fontWeight = FontWeight.Bold, fontSize = 14.sp.wholePx)
        Text(hint.text, color = Color.White, fontSize = 14.sp.wholePx, modifier = Modifier.padding(top = 5.dp.truncated))
    }
}
