package com.idanreed.habits.charts.draw

import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.PorterDuff
import android.graphics.PorterDuffXfermode
import android.graphics.RectF
import android.graphics.Typeface
import android.text.TextPaint

/**
 * Upstream's `RingView.onDraw`: a pie of `fraction` in `color`, the rest in
 * `inactiveColor`, hollowed by `thickness` (painted `backgroundColor`, or
 * cleared when `transparent`), with optional centred text.
 */
object RingDrawer {
    private val CLEAR = PorterDuffXfermode(PorterDuff.Mode.CLEAR)

    /** `RingView`'s default inactive colour: `contrast100` at 15% alpha. */
    fun inactive(contrast100: Int) = Colors.withAlpha(contrast100, 0.15f)

    fun draw(
        canvas: Canvas,
        left: Float,
        top: Float,
        diameter: Float,
        fraction: Float,
        color: Int,
        inactiveColor: Int,
        backgroundColor: Int,
        thickness: Float,
        transparent: Boolean = false,
        text: String = "",
        textSize: Float = 0f,
        typeface: Typeface? = null,
        strokedText: Boolean = false,
    ) {
        val layer = if (transparent) canvas.saveLayer(left, top, left + diameter, top + diameter, null) else -1
        val paint =
            TextPaint().apply {
                isAntiAlias = true
                textAlign = Paint.Align.CENTER
            }
        val rect = RectF(left, top, left + diameter, top + diameter)
        val angle = 360 * fraction
        paint.color = color
        canvas.drawArc(rect, -90f, angle, true, paint)
        paint.color = inactiveColor
        canvas.drawArc(rect, angle - 90, 360 - angle, true, paint)
        if (thickness > 0) {
            if (transparent) paint.xfermode = CLEAR else paint.color = backgroundColor
            rect.inset(thickness, thickness)
            canvas.drawArc(rect, 0f, 360f, true, paint)
            paint.xfermode = null
            if (text.isNotEmpty()) {
                paint.color = color
                paint.textSize = textSize
                if (typeface != null) paint.typeface = typeface
                // `em` is measured in onMeasure, before the typeface is set.
                val em = TextPaint().apply { this.textSize = textSize }.measureText("M")
                if (strokedText) {
                    paint.style = Paint.Style.STROKE
                    paint.strokeWidth = textSize / 15f
                }
                canvas.drawText(text, rect.centerX(), rect.centerY() + 0.4f * em, paint)
            }
        }
        if (layer >= 0) canvas.restoreToCount(layer)
    }
}
