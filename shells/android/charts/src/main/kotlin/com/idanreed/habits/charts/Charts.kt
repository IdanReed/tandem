package com.idanreed.habits.charts

import androidx.compose.animation.core.AnimationState
import androidx.compose.animation.core.animateDecay
import androidx.compose.animation.rememberSplineBasedDecay
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.height
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.composed
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.drawIntoCanvas
import androidx.compose.ui.graphics.nativeCanvas
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.input.pointer.util.VelocityTracker
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import com.idanreed.habits.charts.draw.BarChartDrawer
import com.idanreed.habits.charts.draw.DpCanvas
import com.idanreed.habits.charts.draw.FrequencyChartDrawer
import com.idanreed.habits.charts.draw.HistoryChartDrawer
import com.idanreed.habits.charts.draw.RingDrawer
import com.idanreed.habits.charts.draw.ScoreChartDrawer
import com.idanreed.habits.charts.draw.StreakChartDrawer
import com.idanreed.habits.charts.draw.TargetChartDrawer
import com.idanreed.habits.charts.draw.Units
import com.idanreed.habits.shared.BarChartViewModel
import com.idanreed.habits.shared.FrequencyChartViewModel
import com.idanreed.habits.shared.HistoryCell
import com.idanreed.habits.shared.HistoryChartViewModel
import com.idanreed.habits.shared.ScoreChartViewModel
import com.idanreed.habits.shared.StreakChartViewModel
import com.idanreed.habits.shared.TargetChartViewModel
import kotlin.math.max
import kotlin.math.min
import kotlinx.coroutines.Job
import kotlinx.coroutines.launch

/**
 * How far a chart is scrolled back in time, in px (upstream's `Scroller`
 * x). Dragging right goes into the past; a fling continues at half the
 * velocity, as upstream's `onFling`.
 */
@Stable
class ChartScroll {
    var px by mutableFloatStateOf(0f)

    /** The data offset: whole columns scrolled back. */
    fun offset(bucketPx: Float): Int = if (bucketPx <= 0f) 0 else (px / bucketPx).toInt()

    internal fun by(delta: Float, maxPx: Float): Boolean {
        val before = px
        px = (px + delta).coerceIn(0f, max(0f, maxPx))
        return px != before
    }
}

internal fun Modifier.chartScroll(scroll: ChartScroll, maxPx: () -> Float): Modifier =
    composed {
        val decay = rememberSplineBasedDecay<Float>()
        val scope = rememberCoroutineScope()
        val holder = remember { arrayOfNulls<Job>(1) }
        pointerInput(scroll) {
            val tracker = VelocityTracker()
            detectHorizontalDragGestures(
                onDragStart = {
                    holder[0]?.cancel()
                    tracker.resetTracking()
                },
                onDragEnd = {
                    val velocity = tracker.calculateVelocity().x / 2
                    holder[0] =
                        scope.launch {
                            var last = 0f
                            AnimationState(0f, velocity).animateDecay(decay) {
                                val delta = value - last
                                last = value
                                if (!scroll.by(delta, maxPx())) cancelAnimation()
                            }
                        }
                },
                onHorizontalDrag = { change, amount ->
                    tracker.addPosition(change.uptimeMillis, change.position)
                    change.consume()
                    scroll.by(amount, maxPx())
                },
            )
        }
    }

private inline fun DrawScope.native(block: (android.graphics.Canvas, Int, Int) -> Unit) {
    drawIntoCanvas { block(it.nativeCanvas, size.width.toInt(), size.height.toInt()) }
}

/** The calendar grid (card, editor). `onPress(cell, long)` makes days tappable. */
@Composable
fun HistoryChart(
    chart: HistoryChartViewModel,
    colors: ChartColors,
    color: Int,
    modifier: Modifier = Modifier,
    padding: Double = 0.0,
    onPress: ((HistoryCell, Boolean) -> Unit)? = null,
) {
    val density = LocalDensity.current.density
    val drawer = remember(chart, colors, color, padding) { HistoryChartDrawer(chart, colors, color, padding) }
    val scroll = remember(chart) { ChartScroll() }
    val bucket = { (drawer.dataColumnWidth * density).toFloat() }
    var tap = Modifier as Modifier
    if (onPress != null) {
        tap =
            Modifier.pointerInput(drawer) {
                fun cellAt(o: androidx.compose.ui.geometry.Offset): HistoryCell? {
                    // Lay out at this size first: a tap may come before a draw.
                    val w = size.width / density.toDouble()
                    val h = size.height / density.toDouble()
                    drawer.layout(w, h, density, 0)
                    drawer.layout(w, h, density, scroll.offset(bucket()))
                    return drawer.cellAt(o.x / density.toDouble(), o.y / density.toDouble())
                }
                detectTapGestures(
                    onTap = { o -> cellAt(o)?.let { onPress(it, false) } },
                    onLongPress = { o -> cellAt(o)?.let { onPress(it, true) } },
                )
            }
    }
    Spacer(
        modifier
            .chartScroll(scroll) { drawer.maxDataOffset * bucket() }
            .then(tap)
            .drawBehind {
                native { canvas, w, h ->
                    drawer.draw(DpCanvas(canvas, density, w, h), scroll.offset(bucket()))
                }
            },
    )
}

/** The bar card's chart. */
@Composable
fun BarChart(
    chart: BarChartViewModel,
    colors: ChartColors,
    color: Int,
    modifier: Modifier = Modifier,
) {
    val density = LocalDensity.current.density
    val drawer = remember(chart, colors, color) { BarChartDrawer(chart, colors, color) }
    val scroll = remember(chart) { ChartScroll() }
    val bucket = { (drawer.dataColumnWidth * density).toFloat() }
    Spacer(
        modifier
            .chartScroll(scroll) { drawer.maxDataOffset * bucket() }
            .drawBehind {
                native { canvas, w, h ->
                    drawer.draw(DpCanvas(canvas, density, w, h), scroll.offset(bucket()))
                }
            },
    )
}

/** The score line chart. */
@Composable
fun ScoreChart(
    chart: ScoreChartViewModel,
    colors: ChartColors,
    color: Int,
    modifier: Modifier = Modifier,
) {
    val d = LocalDensity.current
    val drawer = remember(chart, colors, color, d) { ScoreChartDrawer(chart, colors, color, Units(d.density, d.fontScale)) }
    val scroll = remember(chart) { ChartScroll() }
    Spacer(
        modifier
            .chartScroll(scroll) { drawer.maxDataOffset * drawer.scrollBucketPx.toFloat() }
            .drawBehind {
                native { canvas, w, h ->
                    drawer.layout(w, h)
                    drawer.draw(canvas, w, h, scroll.offset(drawer.scrollBucketPx.toFloat()))
                }
            },
    )
}

/** The weekday punchcard. */
@Composable
fun FrequencyChart(
    chart: FrequencyChartViewModel,
    colors: ChartColors,
    color: Int,
    modifier: Modifier = Modifier,
) {
    val drawer = remember(chart, colors, color) { FrequencyChartDrawer(chart, colors, color) }
    // Upstream never resets this chart's scroll.
    val scroll = remember { ChartScroll() }
    Spacer(
        modifier
            .chartScroll(scroll) { drawer.maxDataOffset * drawer.scrollBucketPx.toFloat() }
            .drawBehind {
                native { canvas, w, h ->
                    drawer.layout(w, h)
                    drawer.draw(canvas, w, h, scroll.offset(drawer.scrollBucketPx.toFloat()))
                }
            },
    )
}

/** The best-streaks bars; as tall as its rows (`WRAP_CONTENT`). */
@Composable
fun StreakChart(
    chart: StreakChartViewModel,
    colors: ChartColors,
    color: Int,
    modifier: Modifier = Modifier,
) {
    val d = LocalDensity.current
    val drawer = remember(chart, colors, color, d) { StreakChartDrawer(chart, colors, color, Units(d.density, d.fontScale)) }
    val height: Dp = with(d) { drawer.wrapHeight.toDp() }
    Spacer(modifier.height(height).drawBehind { native { canvas, w, _ -> drawer.draw(canvas, w) } })
}

/** The target bars; one 20dp row per interval. */
@Composable
fun TargetChart(
    chart: TargetChartViewModel,
    colors: ChartColors,
    color: Int,
    modifier: Modifier = Modifier,
) {
    val d = LocalDensity.current
    val drawer = remember(chart, colors, color, d) { TargetChartDrawer(chart, colors, color, Units(d.density, d.fontScale)) }
    val height: Dp = with(d) { drawer.wrapHeight.toDp() }
    Spacer(modifier.height(height).drawBehind { native { canvas, w, h -> drawer.draw(canvas, w, h) } })
}

/** The overview card's score ring (`RingView`, thickness 5dp). */
@Composable
fun ScoreRing(
    fraction: Float,
    colors: ChartColors,
    color: Int,
    modifier: Modifier = Modifier,
    thickness: Dp = 5.dp,
) {
    val d = LocalDensity.current
    Spacer(
        modifier.drawBehind {
            native { canvas, w, h ->
                RingDrawer.draw(
                    canvas,
                    0f,
                    0f,
                    min(w, h).toFloat(),
                    fraction,
                    color,
                    RingDrawer.inactive(colors.contrast100),
                    colors.cardBackground,
                    with(d) { thickness.toPx() },
                )
            }
        },
    )
}
