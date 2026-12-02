package com.idanreed.habits.ui.list

import android.graphics.Paint
import android.graphics.Typeface
import android.text.TextPaint
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.drawIntoCanvas
import androidx.compose.ui.graphics.nativeCanvas
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.boundsInWindow
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.idanreed.habits.charts.FontAwesome
import com.idanreed.habits.shared.CellContent
import com.idanreed.habits.shared.CellVm
import com.idanreed.habits.shared.DayVm
import com.idanreed.habits.shared.Glyph
import com.idanreed.habits.ui.common.CheckmarkSize
import com.idanreed.habits.ui.common.HabitNameWidth
import com.idanreed.habits.ui.common.text
import com.idanreed.habits.ui.theme.LocalHabitsColors

/**
 * The typefaces upstream's list views paint with: FontAwesome for glyphs,
 * sans-serif-condensed for numbers (`NumberButtonView`).
 */
private class ListTypefaces(val fontAwesome: Typeface?) {
    val condensedBold: Typeface = Typeface.create("sans-serif-condensed", Typeface.BOLD)
    val condensed: Typeface = Typeface.create("sans-serif-condensed", Typeface.NORMAL)
}

@Composable
private fun rememberTypefaces(): ListTypefaces {
    val context = LocalContext.current
    return remember(context) {
        ListTypefaces(runCatching { FontAwesome.typeface(context) }.getOrNull())
    }
}

private fun textPaint(typeface: Typeface?, size: Float, color: Int) =
    TextPaint().apply {
        this.typeface = typeface
        textSize = size
        this.color = color
        isAntiAlias = true
        textAlign = Paint.Align.CENTER
    }

/** Upstream `drawNotesIndicator`: an 8 px dot, 0.8 em from the top-right corner. */
private fun DrawScope.drawNotesDot(color: Color, em: Float) {
    val cy = 0.8f * em
    drawCircle(color, radius = 8f, center = androidx.compose.ui.geometry.Offset(size.width - cy, cy))
}

/**
 * One checkmark or number button (upstream `CheckmarkButtonView` /
 * `NumberButtonView`, 48×48 dp), drawn with the same paints as upstream.
 * [numerical] picks the number button's layout, which also draws its skip
 * and "?" glyphs, with the unit under them. Presses go to the core as they
 * are; the core decides toggle vs popup (`pref_short_toggle`). [onPress]
 * gets the button centre in window coordinates for the confetti.
 */
@OptIn(ExperimentalFoundationApi::class)
@Composable
fun CellButton(
    cell: CellVm,
    rowColor: Color,
    numerical: Boolean,
    tag: String,
    onPress: (long: Boolean, x: Float, y: Float) -> Unit,
) {
    val colors = LocalHabitsColors.current
    val fonts = rememberTypefaces()
    var cx by remember { mutableFloatStateOf(0f) }
    var cy by remember { mutableFloatStateOf(0f) }
    val color = colors.color(cell.color).toArgb()
    val press by rememberUpdatedState(onPress)
    Canvas(
        Modifier.size(CheckmarkSize)
            .onGloballyPositioned { c ->
                val b = c.boundsInWindow()
                cx = b.center.x
                cy = b.center.y
            }
            .combinedClickable(
                onClick = { press(false, cx, cy) },
                onLongClick = { press(true, cx, cy) },
            )
            .semantics { contentDescription = cell.describe() }
            .testTag(tag),
    ) {
        val em =
            when (val content = cell.content) {
                is CellContent.Glyph ->
                    if (numerical) {
                        drawNumberGlyph(fonts, content.glyph, cell.unit, color)
                    } else {
                        drawGlyph(fonts, content.glyph, content.stroked, color, colors.cardBg.toArgb())
                    }
                is CellContent.Number -> drawNumber(fonts, content.text, cell.unit, color)
            }
        // Upstream draws the dot in the row's active colour (`state.color`).
        if (cell.hasNotes) drawNotesDot(rowColor, em)
    }
}

/** What the button shows, for accessibility and tests: "check", "check auto", "1.5 miles", … */
fun CellVm.describe(): String =
    when (val c = content) {
        is CellContent.Glyph -> c.glyph.name.lowercase() + if (c.stroked) " auto" else ""
        is CellContent.Number -> "${c.text} $unit".trim()
    } + if (hasNotes) ", notes" else ""

/** `CheckmarkButtonView.Drawer.draw`; returns the paint's em. */
private fun DrawScope.drawGlyph(fonts: ListTypefaces, glyph: Glyph, stroked: Boolean, color: Int, background: Int): Float {
    val size =
        when {
            glyph == Glyph.QUESTION -> 12.sp
            stroked -> 13.sp
            else -> 14.sp
        }
    val paint = textPaint(fonts.fontAwesome, size.toPx(), color)
    if (stroked) {
        paint.strokeWidth = 5f
        paint.style = Paint.Style.STROKE
    }
    val label = glyph.text()
    val em = paint.measureText("m")
    val x = this.size.width / 2
    val y = this.size.height / 2 + 0.4f * em
    drawIntoCanvas { canvas ->
        canvas.nativeCanvas.drawText(label, x, y, paint)
        if (stroked) {
            // YES_AUTO: fill the outline with the card colour.
            paint.color = background
            paint.style = Paint.Style.FILL
            canvas.nativeCanvas.drawText(label, x, y, paint)
        }
    }
    return em
}

/**
 * `NumberButtonView.Drawer.draw` for a skip or "?": the FontAwesome glyph
 * takes the number's place (skip at `smallTextSize`, "?" at
 * `smallerTextSize`), with the unit under it as for a number
 * (upstream `NumberButton.kt:157-205`).
 */
private fun DrawScope.drawNumberGlyph(fonts: ListTypefaces, glyph: Glyph, unit: String, color: Int): Float {
    val size = if (glyph == Glyph.QUESTION) 12.sp else 14.sp
    return drawNumber(fonts, glyph.text(), unit, color, textPaint(fonts.fontAwesome, size.toPx(), color))
}

/**
 * `NumberButtonView.Drawer.draw`: the label on the centre line and the unit
 * 1.3 em below it, or the label 0.5 em low without a unit. The em is the
 * bold number paint's whatever [label] draws with; returns it.
 */
private fun DrawScope.drawNumber(
    fonts: ListTypefaces,
    text: String,
    unit: String,
    color: Int,
    label: TextPaint? = null,
): Float {
    val boldNumber = textPaint(fonts.condensedBold, 14.sp.toPx(), color)
    val number = label ?: boldNumber
    val units = textPaint(fonts.condensed, 12.sp.toPx(), color)
    val em = boldNumber.measureText("m")
    val x = size.width / 2
    drawIntoCanvas { canvas ->
        if (unit.isBlank()) {
            canvas.nativeCanvas.drawText(text, x, size.height / 2 + 0.5f * em, number)
        } else {
            canvas.nativeCanvas.drawText(text, x, size.height / 2, number)
            var trimmed = unit
            while (trimmed.length > 2 && units.measureText(trimmed) > size.width * 0.9f) {
                trimmed = trimmed.dropLast(2) + "…"
            }
            canvas.nativeCanvas.drawText(trimmed, x, size.height / 2 + 1.3f * em, units)
        }
    }
    return em
}

/**
 * Upstream `HeaderView`: the visible days' weekday and day of month (10 sp
 * bold, contrast60), aligned with the buttons; dragging it sideways scrolls
 * back through the 60 days (`ScrollableChart`).
 */
@Composable
fun Header(
    days: List<DayVm>,
    count: Int,
    offset: Int,
    reverse: Boolean,
    onOffsetChange: (Int) -> Unit,
    modifier: Modifier = Modifier,
) {
    val colors = LocalHabitsColors.current
    val bucket = with(LocalDensity.current) { CheckmarkSize.toPx() }
    val maxOffset = (days.size - count).coerceAtLeast(0)
    var scrollX by remember { mutableFloatStateOf(offset * bucket) }
    val currentOffset by rememberUpdatedState(offset)
    val change by rememberUpdatedState(onOffsetChange)
    val text = colors.contrast60.toArgb()
    Canvas(
        modifier
            .fillMaxWidth()
            .height(CheckmarkSize)
            .shadow(2.dp)
            .background(colors.headerBg)
            .pointerInput(reverse, maxOffset, bucket) {
                detectHorizontalDragGestures(onDragStart = { scrollX = currentOffset * bucket }) { pointer, drag ->
                    pointer.consume()
                    // ScrollableChart.onScroll: the distance (-drag) times -direction,
                    // where direction is -1, or +1 with reversed days.
                    val direction = if (reverse) 1 else -1
                    scrollX = (scrollX + drag * direction).coerceIn(0f, maxOffset * bucket)
                    val next = (scrollX / bucket).toInt().coerceIn(0, maxOffset)
                    if (next != currentOffset) change(next)
                }
            }
            .testTag("header"),
    ) {
        val paint = textPaint(Typeface.DEFAULT_BOLD, 10.sp.toPx(), text)
        val em = paint.measureText("m")
        val width = CheckmarkSize.toPx()
        drawIntoCanvas { canvas ->
            for (index in 0 until count) {
                val day = days.getOrNull(index + offset) ?: continue
                val right = size.width - 3.dp.toPx()
                val left = if (reverse) right - (index + 1) * width else right + (index - count) * width
                val x = left + width / 2
                val cy = size.height / 2
                canvas.nativeCanvas.drawText(day.weekday, x, cy - 0.25f * em, paint)
                canvas.nativeCanvas.drawText(day.day, x, cy + 1.25f * em, paint)
            }
        }
    }
}

/**
 * The visible cells of a row, left to right (upstream `ButtonPanelView`):
 * today first on the left, or on the right with reversed days.
 */
fun visibleCells(cells: List<CellVm>, count: Int, offset: Int, reverse: Boolean): List<Pair<Int, CellVm>> {
    val shown = (0 until count).mapNotNull { i -> cells.getOrNull(i + offset)?.let { (i + offset) to it } }
    return if (reverse) shown.reversed() else shown
}

/** `ListHabitsRootView.getCheckmarkCount`. */
fun buttonCount(width: Dp, max: Int): Int {
    val label = maxOf(width / 3, HabitNameWidth)
    val count = ((width - label) / CheckmarkSize).toInt()
    return count.coerceIn(0, max)
}
