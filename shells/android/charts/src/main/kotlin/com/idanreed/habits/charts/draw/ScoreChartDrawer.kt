package com.idanreed.habits.charts.draw

import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.PorterDuff
import android.graphics.PorterDuffXfermode
import android.graphics.RectF
import com.idanreed.habits.charts.ChartColors
import com.idanreed.habits.shared.ScoreChartViewModel
import kotlin.math.max
import kotlin.math.min

/**
 * The score line chart: upstream's `ScoreChart` (`onSizeChanged` + `onDraw`)
 * in pixels, over a [ScoreChartViewModel] (points oldest first).
 *
 * @param monthNames the twelve short month names, which only size the
 *   columns (`maxMonthWidth`); the labels drawn come from the view model.
 * @param transparent the widget mode (`setIsTransparencyEnabled`): markers
 *   punch through to the background instead of painting the card colour.
 */
class ScoreChartDrawer(
    private val chart: ScoreChartViewModel,
    private val colors: ChartColors,
    private val color: Int,
    private val units: Units,
    private val transparent: Boolean = false,
    private val monthNames: List<String> = MONTHS,
) {
    private val pText = Paint().apply { isAntiAlias = true }
    private val pGraph =
        Paint().apply {
            textAlign = Paint.Align.CENTER
            isAntiAlias = true
        }
    private val pGrid = Paint().apply { isAntiAlias = true }
    private var em = 0f
    private var baseSize = 0
    private var paddingTop = 0
    private var columnWidth = 0f
    private var columnHeight = 0
    private var nColumns = 0

    /** Scroll distance of one column, in px (`setScrollerBucketSize`). */
    val scrollBucketPx: Int get() = columnWidth.toInt()

    val maxDataOffset: Int get() = max(0, chart.points.size - nColumns)

    fun layout(width: Int, heightIn: Int) {
        val height = if (heightIn < 9) 200 else heightIn
        pText.textSize = min(height * 0.06f, units.tinyTextSize)
        em = pText.fontSpacing
        val footerHeight = (3 * em).toInt()
        paddingTop = em.toInt()
        baseSize = (height - footerHeight - paddingTop) / 8
        val maxMonthWidth = monthNames.maxOf { pText.measureText(it) }
        columnWidth = baseSize.toFloat()
        // Upstream's maxDayWidth measures the month names too.
        columnWidth = max(columnWidth, maxMonthWidth * 1.5f)
        columnWidth = max(columnWidth, maxMonthWidth * 1.2f)
        nColumns = max(1, (width / columnWidth).toInt())
        columnWidth = width.toFloat() / nColumns
        columnHeight = 8 * baseSize
        pGraph.textSize = baseSize * 0.5f
        pGraph.strokeWidth = baseSize * 0.1f
        pGrid.strokeWidth = min(units.dp(1f), baseSize * 0.05f)
    }

    fun draw(canvas: Canvas, width: Int, height: Int, dataOffset: Int) {
        layout(width, height)
        val offset = dataOffset.coerceIn(0, maxDataOffset)
        val layer = if (transparent) canvas.saveLayer(null, null) else -1

        val rect = RectF(0f, 0f, nColumns * columnWidth, columnHeight.toFloat())
        rect.offset(0f, paddingTop.toFloat())
        drawGrid(canvas, rect)

        pText.color = colors.contrast60
        val prevRect = RectF()
        for (k in 0 until nColumns) {
            val index = chart.points.size - 1 - (nColumns - k - 1 + offset)
            val point = chart.points.getOrNull(index) ?: continue
            val h = (columnHeight * point.value).toInt()
            rect.set(0f, 0f, baseSize.toFloat(), baseSize.toFloat())
            rect.offset(
                k * columnWidth + (columnWidth - baseSize) / 2,
                (paddingTop + columnHeight - h - baseSize / 2).toFloat(),
            )
            if (!prevRect.isEmpty) {
                pGraph.color = color
                canvas.drawLine(
                    prevRect.centerX(), prevRect.centerY(), rect.centerX(), rect.centerY(), pGraph,
                )
                drawMarker(canvas, prevRect)
            }
            if (k == nColumns - 1) drawMarker(canvas, rect)
            prevRect.set(rect)
            rect.set(0f, 0f, columnWidth, columnHeight.toFloat())
            rect.offset(k * columnWidth, paddingTop.toFloat())
            drawFooter(canvas, rect, point.label, point.yearLabel)
        }
        if (layer >= 0) canvas.restoreToCount(layer)
    }

    private fun drawFooter(canvas: Canvas, rect: RectF, label: String, yearLabel: String) {
        pText.textAlign = Paint.Align.CENTER
        if (yearLabel.isNotEmpty()) {
            canvas.drawText(yearLabel, rect.centerX(), rect.bottom + em * 2.2f, pText)
        }
        if (label.isNotEmpty()) {
            canvas.drawText(label, rect.centerX(), rect.bottom + em * 1.2f, pText)
        }
    }

    private fun drawGrid(canvas: Canvas, grid: RectF) {
        val nRows = chart.gridLabels.size
        val rowHeight = grid.height() / nRows
        pText.textAlign = Paint.Align.LEFT
        pText.color = colors.contrast60
        pGrid.color = colors.contrast20
        for (label in chart.gridLabels) {
            canvas.drawText(label, grid.left + 0.5f * em, grid.top + 1f * em, pText)
            canvas.drawLine(grid.left, grid.top, grid.right, grid.top, pGrid)
            grid.offset(0f, rowHeight)
        }
        canvas.drawLine(grid.left, grid.top, grid.right, grid.top, pGrid)
    }

    private fun drawMarker(canvas: Canvas, r: RectF) {
        val rect = RectF(r)
        rect.inset(baseSize * 0.225f, baseSize * 0.225f)
        if (transparent) {
            pGraph.xfermode = CLEAR
        } else {
            pGraph.color = colors.cardBackground
        }
        canvas.drawOval(rect, pGraph)
        rect.inset(baseSize * 0.1f, baseSize * 0.1f)
        if (transparent) pGraph.xfermode = SRC
        pGraph.color = color
        canvas.drawOval(rect, pGraph)
        pGraph.xfermode = null
    }

    companion object {
        private val CLEAR = PorterDuffXfermode(PorterDuff.Mode.CLEAR)
        private val SRC = PorterDuffXfermode(PorterDuff.Mode.SRC)

        /** `JavaLocalDateFormatter(Locale.US).shortMonthName`. */
        val MONTHS =
            listOf("Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec")
    }
}
