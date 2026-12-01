package com.idanreed.habits.charts.draw

import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.RectF
import com.idanreed.habits.charts.ChartColors
import com.idanreed.habits.shared.TargetChartViewModel

/**
 * The target progress bars: upstream's `TargetChart` in pixels, over a
 * [TargetChartViewModel].
 */
class TargetChartDrawer(
    private val chart: TargetChartViewModel,
    private val colors: ChartColors,
    private val color: Int,
    private val units: Units,
) {
    private val paint =
        Paint().apply {
            textAlign = Paint.Align.CENTER
            isAntiAlias = true
        }

    /** Height on the card (`WRAP`-like: one `baseSize` row per interval). */
    val wrapHeight: Int get() = chart.rows.size * units.baseSize

    /**
     * Draws into `width` × `height`. With `fill` (the widget's
     * `MATCH_PARENT`), the rows share the height; else they are `baseSize`
     * tall and centred.
     */
    fun draw(canvas: Canvas, width: Int, height: Int, fill: Boolean = false) {
        val rows = chart.rows
        if (rows.isEmpty()) return
        val baseSize = if (fill) height / rows.size else units.baseSize
        paint.textSize = units.tinyTextSize
        val maxLabelSize = rows.maxOf { paint.measureText(it.label) }
        val marginTop = (height - baseSize * rows.size) / 2.0f
        val rect = RectF(0f, marginTop, width.toFloat(), marginTop + baseSize)
        val padding = units.dp(4f)
        val round = units.dp(2f)
        val stop = maxLabelSize + padding * 2
        for (row in rows) {
            paint.color = colors.contrast60
            paint.textSize = units.tinyTextSize
            paint.textAlign = Paint.Align.RIGHT
            var yTextAdjust = (paint.descent() + paint.ascent()) / 2.0f
            canvas.drawText(row.label, rect.left + stop - padding, rect.centerY() - yTextAdjust, paint)

            paint.color = colors.contrast20
            val barRect =
                RectF(
                    rect.left + stop + padding,
                    rect.top + baseSize * 0.05f,
                    rect.right - padding,
                    rect.bottom - baseSize * 0.05f,
                )
            canvas.drawRoundRect(barRect, round, round, paint)

            var completedWidth = row.fraction * barRect.width()
            if (completedWidth > 0 && completedWidth < 2 * round) completedWidth = 2 * round
            val remainingWidth = barRect.width() - completedWidth
            paint.color = color
            barRect.set(barRect.left, barRect.top, barRect.left + completedWidth, barRect.bottom)
            canvas.drawRoundRect(barRect, round, round, paint)

            paint.textAlign = Paint.Align.CENTER
            yTextAdjust = (paint.descent() + paint.ascent()) / 2.0f
            if (completedWidth > paint.measureText(row.completedLabel) + 2 * padding) {
                paint.color = colors.contrast0
                canvas.drawText(row.completedLabel, barRect.centerX(), barRect.centerY() - yTextAdjust, paint)
            }
            if (remainingWidth > paint.measureText(row.remainingLabel) + 2 * padding) {
                paint.color = colors.contrast60
                barRect.set(
                    rect.left + stop + padding + completedWidth,
                    barRect.top,
                    rect.right - padding,
                    barRect.bottom,
                )
                canvas.drawText(row.remainingLabel, barRect.centerX(), barRect.centerY() - yTextAdjust, paint)
            }
            rect.offset(0f, baseSize.toFloat())
        }
    }
}
