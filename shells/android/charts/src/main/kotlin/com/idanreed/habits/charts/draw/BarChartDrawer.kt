package com.idanreed.habits.charts.draw

import android.graphics.Paint
import com.idanreed.habits.charts.ChartColors
import com.idanreed.habits.shared.BarChartViewModel
import kotlin.math.floor
import kotlin.math.max
import kotlin.math.round

/**
 * The bar card's chart: upstream's core `BarChart.draw` (one series) on a
 * [DpCanvas], over a [BarChartViewModel] (bars oldest first).
 */
class BarChartDrawer(
    private val chart: BarChartViewModel,
    private val colors: ChartColors,
    private val color: Int,
) {
    private val paddingTop = 20.0
    private val footerHeight = 40.0
    private val barGroupMargin = 4.0
    private val barMargin = 3.0
    private val barWidth = 12.0
    private val smallTextSize = 10.0
    private var nColumns = 0

    /** Upstream's `dataColumnWidth` (scroll distance of one bar, dp). */
    val dataColumnWidth: Double get() = barWidth + barMargin * 2

    val maxDataOffset: Int get() = max(0, chart.bars.size - nColumns)

    fun draw(canvas: DpCanvas, dataOffset: Int) {
        val width = canvas.width
        val height = canvas.height
        val barGroupWidth = 2 * barGroupMargin + (barWidth + 2 * barMargin)
        nColumns = floor(width / barGroupWidth).toInt()
        val marginLeft = (width - nColumns * barGroupWidth) / 2
        val maxBarHeight = height - footerHeight - paddingTop
        val offset = dataOffset.coerceIn(0, maxDataOffset)

        canvas.setColor(colors.chartBackground)
        canvas.fill()

        fun barGroupOffset(c: Int) = marginLeft + c * barGroupWidth

        /** Upstream indexes newest first; the view model lists oldest first. */
        fun bar(c: Int) = chart.bars.getOrNull(chart.bars.size - 1 - (nColumns - c - 1 + offset))

        // drawMajorGrid
        canvas.setStrokeWidth(1.0)
        for (k in 1 until chart.gridLines + 1) {
            val pct = 1.0 - (k.toDouble() / chart.gridLines)
            val y = paddingTop + maxBarHeight * pct
            canvas.setColor(colors.lowContrastText)
            canvas.setStrokeWidth(0.5)
            canvas.drawLine(0.0, y, width, y)
        }

        // drawSeries
        for (c in 0 until nColumns) {
            val bar = bar(c) ?: continue
            if (bar.height <= 0.0) continue
            val barHeight = round(maxBarHeight * bar.height)
            val x = barGroupOffset(c) + barGroupMargin + barMargin
            val y = height - footerHeight - barHeight
            canvas.setColor(color)
            val r = round(barWidth * 0.15)
            if (2 * r < barHeight) {
                canvas.fillRect(x, y + r, barWidth, barHeight - r)
                canvas.fillRect(x + r, y, barWidth - 2 * r, r + 1)
                canvas.fillCircle(x + r, y + r, r)
                canvas.fillCircle(x + barWidth - r, y + r, r)
            } else {
                canvas.fillRect(x, y, barWidth, barHeight)
            }
            canvas.setFontSize(smallTextSize)
            canvas.setTextAlign(Paint.Align.CENTER)
            canvas.setColor(color)
            canvas.drawText(bar.valueLabel, x + barWidth / 2, y - smallTextSize * 0.80)
        }

        // drawAxis
        val y = paddingTop + maxBarHeight
        canvas.setColor(colors.lowContrastText)
        canvas.drawLine(0.0, y, width, y)
        canvas.setColor(colors.mediumContrastText)
        canvas.setTextAlign(Paint.Align.CENTER)
        canvas.setFontSize(smallTextSize)
        for (c in 0 until nColumns) {
            val bar = bar(c) ?: continue
            val x = barGroupOffset(c)
            canvas.drawText(bar.label, x + barGroupWidth / 2, y + smallTextSize * 1.0)
            if (bar.yearLabel.isNotEmpty()) {
                canvas.drawText(bar.yearLabel, x + barGroupWidth / 2, y + smallTextSize * 2.3)
            }
        }
    }
}
