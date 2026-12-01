package com.idanreed.habits.charts.draw

import android.graphics.Canvas
import android.graphics.Paint
import android.text.TextPaint
import com.idanreed.habits.charts.ChartColors
import com.idanreed.habits.shared.HistoryCell
import com.idanreed.habits.shared.HistoryChartViewModel
import com.idanreed.habits.shared.NotesDot
import com.idanreed.habits.shared.SquareState
import kotlin.math.floor
import kotlin.math.max
import kotlin.math.min
import kotlin.math.round

/**
 * The calendar grid: upstream's core `HistoryChart.draw` on a [DpCanvas],
 * over a [HistoryChartViewModel] (columns oldest first, today last).
 *
 * @param padding upstream's `padding` in dp (0 on the card, 10 in the
 *   history editor, 2.5 on the widget).
 * @param dataOffset weeks scrolled back from today.
 */
class HistoryChartDrawer(
    private val chart: HistoryChartViewModel,
    private val colors: ChartColors,
    private val color: Int,
    private val padding: Double = 0.0,
) {
    private val squareSpacing = 1.0
    private var squareSize = 0.0
    private var width = 0.0
    private var nColumns = 0
    private var firstColumn = 0

    /** Upstream's `dataColumnWidth`: the scroll distance of one week, in dp. */
    val dataColumnWidth: Double get() = squareSpacing + squareSize

    /** How far back the chart scrolls: the weeks left of the first visible one. */
    val maxDataOffset: Int get() = max(0, chart.columns.size - nColumns)

    private val measurePaint = TextPaint().apply { isAntiAlias = true }

    /** The weekday labels for this width (one letter under 80dp, as upstream's widget). */
    private val weekdayLabels: List<String>
        get() = if (width < 80) chart.narrowWeekdayLabels else chart.weekdayLabels

    /**
     * Sizes the grid for a `widthDp` × `heightDp` chart scrolled back
     * `dataOffset` weeks. [draw] does this itself; call it before [cellAt]
     * when the chart may not have been drawn at this size yet.
     */
    fun layout(widthDp: Double, heightDp: Double, density: Float, dataOffset: Int) {
        width = widthDp
        squareSize = round((heightDp - 2 * padding) / 8.0)
        measurePaint.textSize = (min(14.0, heightDp * 0.06) * density).toFloat()
        val weekdayColumnWidth =
            if (width < 80) 0.0 else weekdayLabels.maxOfOrNull { measurePaint.measureText(it) / density + 1.5 } ?: 0.0
        nColumns =
            if (squareSize > 0) max(0, floor((width - 2 * padding - weekdayColumnWidth) / squareSize).toInt()) else 0
        firstColumn = chart.columns.size - nColumns - dataOffset.coerceIn(0, maxDataOffset)
    }

    fun draw(dpCanvas: DpCanvas, dataOffset: Int) {
        val canvas = dpCanvas
        val height = canvas.height
        layout(canvas.width, height, canvas.density, dataOffset)

        canvas.setColor(colors.chartBackground)
        canvas.fill()
        canvas.setFontSize(min(14.0, height * 0.06))
        val weekdayLabels = weekdayLabels

        var headerOverflow = 0.0
        for (column in 0 until nColumns) {
            val data = chart.columns.getOrNull(firstColumn + column) ?: continue
            // drawHeader
            canvas.setColor(colors.mediumContrastText)
            canvas.setTextAlign(Paint.Align.LEFT)
            canvas.drawText(
                data.header,
                headerOverflow + padding + column * squareSize,
                padding + squareSize / 2,
            )
            headerOverflow += canvas.measureText(data.header) + 0.1 * squareSize
            headerOverflow = max(0.0, headerOverflow - squareSize)
            // drawColumn
            data.cells.forEachIndexed { row, cell ->
                drawSquare(
                    canvas,
                    padding + column * squareSize,
                    padding + (row + 1) * squareSize,
                    squareSize - squareSpacing,
                    squareSize - squareSpacing,
                    cell,
                )
            }
        }

        canvas.setColor(colors.mediumContrastText)
        weekdayLabels.forEachIndexed { row, label ->
            canvas.setTextAlign(Paint.Align.LEFT)
            canvas.drawText(
                label,
                padding + nColumns * squareSize + 1.5,
                padding + squareSize * (row + 1) + squareSize / 2,
            )
        }
    }

    private fun drawSquare(
        canvas: DpCanvas,
        x: Double,
        y: Double,
        width: Double,
        height: Double,
        cell: HistoryCell,
    ) {
        val squareColor =
            when (cell.square) {
                SquareState.ON -> color
                SquareState.OFF -> colors.lowContrastText
                SquareState.GREY -> colors.mediumContrastText
                SquareState.DIMMED, SquareState.HATCHED ->
                    Colors.blend(color, colors.chartBackground, 0.5)
            }
        canvas.setColor(squareColor)
        canvas.fillRoundRect(x, y, width, height, width * 0.15)

        if (cell.square == SquareState.HATCHED) {
            canvas.setStrokeWidth(0.75)
            canvas.setColor(colors.chartBackground)
            var k = width / 10
            repeat(5) {
                canvas.drawLine(x + k, y, x, y + k)
                canvas.drawLine(x + width - k, y + height, x + width, y + height - k)
                k += width / 5
            }
        }

        val textColor =
            if (colors.chartBackground == android.graphics.Color.TRANSPARENT) {
                colors.highContrastText
            } else {
                val c1 = Colors.contrast(squareColor, colors.chartBackground)
                val c2 = Colors.contrast(squareColor, colors.mediumContrastText)
                if (c1 > c2) colors.chartBackground else colors.mediumContrastText
            }
        canvas.setColor(textColor)
        canvas.setTextAlign(Paint.Align.CENTER)
        canvas.drawText(cell.dayLabel, x + width / 2, y + width / 2)

        val dot = cell.notesDot ?: return
        canvas.setColor(
            when (dot) {
                NotesDot.LOWCONTRAST -> colors.lowContrastText
                NotesDot.HABITCOLOR -> color
            },
        )
        canvas.fillCircle(x + width - width / 5, y + width / 5, width / 12)
    }

    /**
     * The day under (`x`, `y`) in dp, as upstream's `onDateClicked`: none on
     * the header row, the weekday labels, or past today. Call after [draw].
     */
    fun cellAt(x: Double, y: Double): HistoryCell? {
        if (squareSize <= 0.0 || x - padding < 0 || y - padding < 0) return null
        val col = ((x - padding) / squareSize).toInt()
        val row = ((y - padding) / squareSize).toInt()
        if (row == 0 || row > 7 || col >= nColumns) return null
        return chart.columns.getOrNull(firstColumn + col)?.cells?.getOrNull(row - 1)
    }

    companion object {
        /** Draws `chart` onto a bitmap-sized `canvas` of `widthPx` × `heightPx`. */
        fun draw(
            canvas: Canvas,
            widthPx: Int,
            heightPx: Int,
            density: Float,
            drawer: HistoryChartDrawer,
            dataOffset: Int = 0,
        ) {
            drawer.draw(DpCanvas(canvas, density, widthPx, heightPx), dataOffset)
        }
    }
}
