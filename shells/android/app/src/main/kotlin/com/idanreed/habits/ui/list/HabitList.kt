package com.idanreed.habits.ui.list

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.gestures.waitForUpOrCancellation
import androidx.compose.foundation.indication
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.PressInteraction
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.material3.LocalTextStyle
import androidx.compose.material3.Text
import androidx.compose.material3.ripple
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.changedToUp
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.input.pointer.positionChange
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.style.LineBreak
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.zIndex
import com.idanreed.habits.shared.Event
import com.idanreed.habits.shared.HabitRowVm
import com.idanreed.habits.shared.ListEvent
import com.idanreed.habits.shared.ListRowVm
import com.idanreed.habits.ui.common.CheckmarkSize
import com.idanreed.habits.ui.common.Ring
import com.idanreed.habits.ui.common.truncated
import com.idanreed.habits.ui.theme.GravityCenterVertically
import com.idanreed.habits.ui.theme.LocalHabitsColors
import com.idanreed.habits.ui.theme.Material
import com.idanreed.habits.ui.theme.wholePx
import kotlinx.coroutines.delay
import kotlinx.coroutines.withTimeoutOrNull

private fun ListRowVm.key(): String =
    when (this) {
        is ListRowVm.Category -> "category:$name"
        is ListRowVm.Habit -> "habit:${value.uuid}"
    }

/** A row's slot when a drag started (index into `rows`, top and height in px). */
private data class Slot(val index: Int, val top: Int, val size: Int)

/**
 * A drag: the row's index in `rows` when it started ([from]) and where it
 * would drop ([to]), the slots as laid out when it started, and how far the
 * finger has moved. Slots come from that snapshot, so the result doesn't
 * depend on a relayout between move events. After the drop it stays
 * [committed] until the core's new order arrives, so the row doesn't jump
 * back for a frame.
 */
private data class Drag(
    val key: String,
    val from: Int,
    val to: Int,
    val slots: List<Slot>,
    val total: Float = 0f,
    val committed: Boolean = false,
) {
    val start: Slot? get() = slots.firstOrNull { it.index == from }
}

/**
 * Upstream `HabitCardListView`: category headers and habit cards. A long
 * press selects a habit (`HabitLongPressed`) and, in manual order, starts a
 * drag; dropping it elsewhere sends `Reorder { from, to }` (indices into
 * `rows`). The rows are reordered locally only while dragging.
 */
@Composable
fun HabitList(
    rows: List<ListRowVm>,
    canReorder: Boolean,
    count: Int,
    offset: Int,
    reverse: Boolean,
    onEvent: (Event) -> Unit,
    modifier: Modifier = Modifier,
    contentPadding: PaddingValues = PaddingValues(),
    state: LazyListState = rememberLazyListState(),
) {
    var drag by remember { mutableStateOf<Drag?>(null) }
    val order = rows.map { it.key() }
    // A new order from the core (or a selection change after a drop) ends the drag.
    LaunchedEffect(order) { if (drag?.committed == true) drag = null }
    LaunchedEffect(drag?.committed) {
        if (drag?.committed == true) {
            delay(1_000)
            drag = null
        }
    }
    val shown =
        drag?.let { d -> rows.toMutableList().apply { add(d.to, removeAt(d.from)) } } ?: rows
    val send by rememberUpdatedState(onEvent)

    fun onDrag(key: String, dy: Float) {
        val d = drag ?: return
        if (d.key != key || d.committed) return
        val total = d.total + dy
        val start = d.start ?: return
        val center = start.top + total + start.size / 2f
        // The slot under the dragged row's centre, clamped to the list.
        val target =
            d.slots.firstOrNull { center >= it.top && center < it.top + it.size }
                ?: if (center < (d.slots.firstOrNull()?.top ?: 0)) d.slots.first() else d.slots.last()
        drag = d.copy(to = target.index.coerceIn(0, rows.lastIndex), total = total)
    }

    fun startDrag(key: String, index: Int) {
        val slots = state.layoutInfo.visibleItemsInfo.map { Slot(it.index, it.offset, it.size) }
        drag = Drag(key, index, index, slots)
    }

    /** Where the dragged row is drawn: under the finger, whatever slot it is in now. */
    fun translation(key: String): Float {
        val d = drag ?: return 0f
        if (d.committed) return 0f
        val start = d.start ?: return 0f
        val now = state.layoutInfo.visibleItemsInfo.firstOrNull { it.key == key }?.offset ?: start.top
        return start.top + d.total - now
    }

    LazyColumn(modifier.fillMaxSize(), state = state, contentPadding = contentPadding) {
        itemsIndexed(shown, key = { _, row -> row.key() }) { index, row ->
            when (row) {
                is ListRowVm.Category -> CategoryRow(row.name, onLongPress = { send(Event.List(ListEvent.CategoryLongPressed(row.name))) })
                is ListRowVm.Habit -> {
                    val key = row.key()
                    val dragged = drag?.key == key
                    HabitCard(
                        row = row.value,
                        count = count,
                        offset = offset,
                        reverse = reverse,
                        onEvent = send,
                        onTap = { send(Event.List(ListEvent.HabitClicked(row.value.uuid))) },
                        onLongPress = {
                            send(Event.List(ListEvent.HabitLongPressed(row.value.uuid)))
                            if (canReorder) startDrag(key, index)
                        },
                        onDrag = { dy -> onDrag(key, dy) },
                        onDragEnd = {
                            val d = drag
                            if (d != null && d.key == key && d.from != d.to) {
                                send(Event.List(ListEvent.Reorder(d.from.toUInt(), d.to.toUInt())))
                                drag = d.copy(committed = true)
                            } else {
                                drag = null
                            }
                        },
                        modifier =
                            if (dragged) {
                                Modifier.zIndex(1f).graphicsLayer { translationY = translation(key) }
                            } else {
                                Modifier
                            },
                        dragging = dragged,
                    )
                }
            }
        }
    }
}

/**
 * Upstream `CategoryView`: 48 dp, contrast80 label (the theme's 14 sp) 3 dp
 * + 8 dp in, both truncated to pixels; a long press renames it.
 */
@Composable
fun CategoryRow(name: String, onLongPress: () -> Unit) {
    val colors = LocalHabitsColors.current
    Row(
        Modifier.fillMaxWidth()
            .height(CheckmarkSize)
            .padding(horizontal = 3.dp.truncated)
            .pointerInput(name) { detectTapGestures(onLongPress = { onLongPress() }) }
            .testTag("category:$name"),
        verticalAlignment = GravityCenterVertically,
    ) {
        Text(name, color = colors.contrast80, fontSize = 14.sp.wholePx, modifier = Modifier.padding(start = 8.dp.truncated))
    }
}

/**
 * Upstream `HabitCardView`: score ring, name (two lines at most) and the
 * button panel, on a 1 dp card with 3 dp margins; a selected card is
 * highlighted with a grey border (`selected_box`).
 */
@Composable
fun HabitCard(
    row: HabitRowVm,
    count: Int,
    offset: Int,
    reverse: Boolean,
    onEvent: (Event) -> Unit,
    onTap: () -> Unit,
    onLongPress: () -> Unit,
    onDrag: (Float) -> Unit,
    onDragEnd: () -> Unit,
    modifier: Modifier = Modifier,
    dragging: Boolean = false,
) {
    val colors = LocalHabitsColors.current
    val active = colors.color(row.color)
    val interaction = remember { MutableInteractionSource() }
    val tap by rememberUpdatedState(onTap)
    val longPress by rememberUpdatedState(onLongPress)
    val dragBy by rememberUpdatedState(onDrag)
    val dragEnd by rememberUpdatedState(onDragEnd)
    val frame =
        Modifier.fillMaxWidth()
            .shadow(if (dragging) 6.dp else 1.dp)
            .background(if (row.selected) colors.highlightedBg else colors.cardBg)
            .then(if (row.selected) Modifier.border(2.dp, Material.grey500) else Modifier)
            .indication(interaction, ripple())
            .pointerInput(row.uuid) {
                awaitEachGesture {
                    val down = awaitFirstDown()
                    val press = PressInteraction.Press(down.position)
                    interaction.tryEmit(press)
                    var cancelled = false
                    val up =
                        withTimeoutOrNull(viewConfiguration.longPressTimeoutMillis) {
                            waitForUpOrCancellation().also { if (it == null) cancelled = true }
                        }
                    when {
                        up != null -> {
                            interaction.tryEmit(PressInteraction.Release(press))
                            tap()
                        }
                        cancelled -> interaction.tryEmit(PressInteraction.Cancel(press))
                        else -> {
                            interaction.tryEmit(PressInteraction.Release(press))
                            longPress()
                            // Follow the finger until it lifts (a drag in manual order).
                            while (true) {
                                val event = awaitPointerEvent()
                                val change = event.changes.firstOrNull { it.id == down.id } ?: break
                                if (change.changedToUp()) break
                                val dy = change.positionChange().y
                                if (dy != 0f) {
                                    change.consume()
                                    dragBy(dy)
                                }
                            }
                            dragEnd()
                        }
                    }
                }
            }
            .testTag("habit:${row.name}")
    // HabitCardView: `dp(3f).toInt()` padding (7 px at 420 dpi) and the ring's
    // `dp(8f).toInt()` margins and `dp(15f).toInt()` size, all truncated.
    val margin = 3.dp.truncated
    Box(modifier.fillMaxWidth().padding(start = margin, end = margin, bottom = margin)) {
        Row(frame, verticalAlignment = GravityCenterVertically) {
            Spacer(Modifier.width(8.dp.truncated))
            Ring(
                row.score,
                active,
                Modifier.size(15.dp.truncated),
                hole = if (row.selected) colors.highlightedBg else colors.cardBg,
            )
            Spacer(Modifier.width(8.dp.truncated))
            Text(
                row.name,
                color = active,
                fontSize = 14.sp.wholePx,
                maxLines = 2,
                overflow = TextOverflow.Ellipsis,
                // BREAK_STRATEGY_BALANCED (API 29+).
                style = LocalTextStyle.current.copy(lineBreak = LineBreak(LineBreak.Strategy.Balanced, LineBreak.Strictness.Default, LineBreak.WordBreak.Default)),
                modifier = Modifier.weight(1f),
            )
            Row {
                for ((day, cell) in visibleCells(row.cells, count, offset, reverse)) {
                    CellButton(cell, active, row.isNumerical, tag = "cell:${row.name}:$day") { long, x, y ->
                        val event =
                            if (long) {
                                ListEvent.CellLongPressed(row.uuid, cell.date, x, y)
                            } else {
                                ListEvent.CellTapped(row.uuid, cell.date, x, y)
                            }
                        onEvent(Event.List(event))
                    }
                }
            }
        }
    }
}
