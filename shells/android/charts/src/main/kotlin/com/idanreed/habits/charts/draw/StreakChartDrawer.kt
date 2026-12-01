package com.idanreed.habits.charts.draw

import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.RectF
import com.idanreed.habits.charts.ChartColors
import com.idanreed.habits.shared.StreakChartViewModel
import com.idanreed.habits.shared.StreakRow
import com.idanreed.habits.shared.StreakShade
import kotlin.math.max
import kotlin.math.min

/**
 * The best-streaks bars: upstream's `StreakChart` in pixels, over a
 * [StreakChartViewModel] (newest first). Each row is `baseSize` (20dp) tall.
 */
class StreakChartDrawer(
    chart: StreakChartViewModel,
    private val colors: ChartColors,
    private val color: Int,
    private val units: Units,
    /**
     * How many rows fit (the streak widget: `floor(height / baseSize)`);
     * keeps the rows with `length_rank < maxRows`, in order (deviation views-8).
     */
    maxRows: Int = Int.MAX_VALUE,
) {
    private val rows: List<StreakRow> = chart.rows.filter { it.lengthRank < maxRows }
    private val paint =
        Paint().apply {
            textAlign = Paint.Align.CENTER
            isAntiAlias = true
        }
    val baseSize: Int = units.baseSize

    /** Height the card gives the chart (`WRAP_CONTENT`). */
    val wrapHeight: Int get() = rows.size * baseSize

    fun draw(canvas: Canvas, width: Int) {
        if (rows.isEmpty()) return
        paint.textSize = max(min(baseSize * 0.5f, units.regularTextSize), units.tinyTextSize)
        val em = paint.fontSpacing
        val textMargin = 0.5f * em
        var maxLabelWidth = 0f
        for (row in rows) {
            maxLabelWidth =
                max(maxLabelWidth, max(paint.measureText(row.startLabel), paint.measureText(row.endLabel)))
        }
        val showLabels = width - 2 * maxLabelWidth >= width * 0.25f
        if (!showLabels) maxLabelWidth = 0f

        val rect = RectF(0f, 0f, width.toFloat(), baseSize.toFloat())
        val round = units.dp(2f)
        for (row in rows) {
            var available = width - 2 * maxLabelWidth
            if (showLabels) available -= 2 * textMargin
            val barWidth = max(row.fraction * available, paint.measureText(row.lengthLabel) + em)
            val gap = (width - barWidth) / 2
            val paddingTopBottom = baseSize * 0.05f
            paint.color =
                when (row.shade) {
                    StreakShade.FULL -> color
                    StreakShade.STRONG -> argb(192, color)
                    StreakShade.LIGHT -> argb(96, color)
                    StreakShade.GREY -> colors.contrast20
                }
            canvas.drawRoundRect(
                rect.left + gap,
                rect.top + paddingTopBottom,
                rect.right - gap,
                rect.bottom - paddingTopBottom,
                round,
                round,
                paint,
            )
            val y = rect.centerY() + 0.3f * em
            paint.color = if (row.lightText) colors.contrast0 else colors.contrast60
            paint.textAlign = Paint.Align.CENTER
            canvas.drawText(row.lengthLabel, rect.centerX(), y, paint)
            if (showLabels) {
                paint.color = colors.contrast60
                paint.textAlign = Paint.Align.RIGHT
                canvas.drawText(row.startLabel, gap - textMargin, y, paint)
                paint.textAlign = Paint.Align.LEFT
                canvas.drawText(row.endLabel, width - gap + textMargin, y, paint)
            }
            rect.offset(0f, baseSize.toFloat())
        }
    }

    private fun argb(alpha: Int, c: Int) = (alpha shl 24) or (c and 0x00FFFFFF)
}
