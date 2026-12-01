package com.idanreed.habits.charts.draw

import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.RectF
import com.idanreed.habits.charts.ChartColors
import com.idanreed.habits.shared.FrequencyChartViewModel
import kotlin.math.max

/**
 * The weekday punchcard: upstream's `FrequencyChart` in pixels, over a
 * [FrequencyChartViewModel] (months oldest first, the current one last).
 * The rightmost column holds the weekday labels.
 */
class FrequencyChartDrawer(
    private val chart: FrequencyChartViewModel,
    private val colors: ChartColors,
    color: Int,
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
    private var columnWidth = 0f
    private var columnHeight = 0
    private var nColumns = 0

    /** `colors[0..3]`: `contrast20`, two mixes, the habit colour. */
    private val shades =
        intArrayOf(
            colors.contrast20,
            Colors.mix(colors.contrast20, color, 0.66f),
            Colors.mix(colors.contrast20, color, 0.33f),
            color,
        )

    /** Scroll distance of one month, in px. */
    val scrollBucketPx: Int get() = baseSize

    val maxDataOffset: Int get() = max(0, chart.columns.size - (nColumns - 1))

    fun layout(width: Int, heightIn: Int) {
        val height = if (heightIn < 9) 200 else heightIn
        baseSize = height / 8
        pText.textSize = baseSize * 0.4f
        pGraph.textSize = baseSize * 0.4f
        pGraph.strokeWidth = baseSize * 0.1f
        pGrid.strokeWidth = baseSize * 0.05f
        em = pText.fontSpacing
        // The view model's month names only size the columns.
        columnWidth = max(baseSize.toFloat(), (chart.monthNames.maxOfOrNull { pText.measureText(it) } ?: 0f) * 1.2f)
        columnHeight = 8 * baseSize
        nColumns = if (columnWidth > 0) (width / columnWidth).toInt() else 0
    }

    fun draw(canvas: Canvas, width: Int, height: Int, dataOffset: Int) {
        layout(width, height)
        val offset = dataOffset.coerceIn(0, maxDataOffset)
        val rect = RectF(0f, 0f, nColumns * columnWidth, columnHeight.toFloat())
        drawGrid(canvas, rect)
        pText.textAlign = Paint.Align.CENTER
        pText.color = colors.contrast60
        for (i in 0 until nColumns - 1) {
            rect.set(0f, 0f, columnWidth, columnHeight.toFloat())
            rect.offset(i * columnWidth, 0f)
            // Column i shows the month (nColumns - 2 - i + offset) before the current one.
            val index = chart.columns.size - 1 - offset - (nColumns - 2 - i)
            drawColumn(canvas, rect, index)
        }
    }

    private fun drawColumn(canvas: Canvas, column: RectF, index: Int) {
        val data = chart.columns.getOrNull(index)
        val rowHeight = column.height() / 8.0f
        val rect = RectF()
        for (j in 0 until 7) {
            rect.set(0f, 0f, baseSize.toFloat(), baseSize.toFloat())
            rect.offset(column.left, column.top + baseSize * j)
            data?.cells?.getOrNull(j)?.let { cell ->
                if (cell.scale > 0f) {
                    val padding = rect.height() * 0.2f
                    val maxRadius = (rect.height() - 2 * padding) / 2.0f
                    pGraph.color = shades[cell.shade.coerceIn(0, 3)]
                    canvas.drawCircle(rect.centerX(), rect.centerY(), maxRadius * cell.scale, pGraph)
                }
            }
            rect.offset(0f, rowHeight)
        }
        // drawFooter, in the eighth row
        if (data == null) return
        canvas.drawText(data.monthLabel, rect.centerX(), rect.centerY() - 0.1f * em, pText)
        if (data.yearLabel.isNotEmpty()) {
            canvas.drawText(data.yearLabel, rect.centerX(), rect.centerY() + 0.9f * em, pText)
        }
    }

    private fun drawGrid(canvas: Canvas, grid: RectF) {
        val rowHeight = grid.height() / 8
        pText.textAlign = Paint.Align.LEFT
        pText.color = colors.contrast60
        pGrid.color = colors.contrast20
        pGrid.strokeWidth = 1f
        for (day in chart.weekdayLabels) {
            canvas.drawText(day, grid.right - columnWidth, grid.top + rowHeight / 2 + 0.25f * em, pText)
            canvas.drawLine(grid.left, grid.top, grid.right, grid.top, pGrid)
            grid.offset(0f, rowHeight)
        }
        canvas.drawLine(grid.left, grid.top, grid.right, grid.top, pGrid)
    }
}
