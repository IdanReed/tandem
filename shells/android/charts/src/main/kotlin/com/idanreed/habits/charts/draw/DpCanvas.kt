package com.idanreed.habits.charts.draw

import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.Rect
import android.graphics.Typeface
import android.text.TextPaint
import kotlin.math.roundToInt

/**
 * Upstream's `AndroidCanvas` (`org.isoron.platform.gui`): the dp-based
 * canvas the core `HistoryChart` and `BarChart` draw on. Coordinates and
 * font sizes are dp; text is drawn with its baseline 0.6 × the height of
 * an "m" below `y`, so `y` is roughly the text's vertical centre.
 */
class DpCanvas(val canvas: Canvas, val density: Float, val widthPx: Int, val heightPx: Int) {
    private val paint = Paint().apply { isAntiAlias = true }
    private val textPaint =
        TextPaint().apply {
            isAntiAlias = true
            textAlign = Paint.Align.CENTER
        }
    private val textBounds = Rect()
    private var mHeight = 15

    val width: Double get() = widthPx / density.toDouble()
    val height: Double get() = heightPx / density.toDouble()

    private fun Double.px() = (this * density).toFloat()

    fun setColor(color: Int) {
        paint.color = color
        textPaint.color = color
    }

    fun fill() {
        val style = paint.style
        paint.style = Paint.Style.FILL
        canvas.drawRect(0f, 0f, widthPx.toFloat(), heightPx.toFloat(), paint)
        paint.style = style
    }

    fun drawLine(x1: Double, y1: Double, x2: Double, y2: Double) {
        canvas.drawLine(x1.px(), y1.px(), x2.px(), y2.px(), paint)
    }

    fun drawText(text: String, x: Double, y: Double) {
        canvas.drawText(text, x.px(), y.px() + 0.6f * mHeight, textPaint)
    }

    fun fillRect(x: Double, y: Double, width: Double, height: Double) {
        paint.style = Paint.Style.FILL
        canvas.drawRect(x.px(), y.px(), (x + width).px(), (y + height).px(), paint)
    }

    fun fillRoundRect(x: Double, y: Double, width: Double, height: Double, radius: Double) {
        paint.style = Paint.Style.FILL
        canvas.drawRoundRect(
            x.px(), y.px(), (x + width).px(), (y + height).px(), radius.px(), radius.px(), paint,
        )
    }

    fun fillCircle(centerX: Double, centerY: Double, radius: Double) {
        paint.style = Paint.Style.FILL
        canvas.drawCircle(centerX.px(), centerY.px(), radius.px(), paint)
    }

    fun setStrokeWidth(size: Double) {
        paint.strokeWidth = size.px()
    }

    fun setFontSize(size: Double) {
        textPaint.textSize = size.px()
        textPaint.getTextBounds("m", 0, 1, textBounds)
        mHeight = textBounds.height()
    }

    fun setTypeface(typeface: Typeface) {
        textPaint.typeface = typeface
        textPaint.getTextBounds("m", 0, 1, textBounds)
        mHeight = textBounds.height()
    }

    fun setTextAlign(align: Paint.Align) {
        textPaint.textAlign = align
    }

    fun measureText(text: String): Double = textPaint.measureText(text) / density.toDouble()
}

/** Upstream's `platform.gui.Color` maths on ARGB ints. */
object Colors {
    private fun channel(c: Int, shift: Int) = ((c shr shift) and 0xFF) / 255.0

    /** `Color.blendWith(other, weight)`, every channel (alpha included). */
    fun blend(c: Int, other: Int, weight: Double): Int {
        fun mix(shift: Int) =
            (255 * (channel(c, shift) * (1 - weight) + channel(other, shift) * weight)).roundToInt()
        return (mix(24) shl 24) or (mix(16) shl 16) or (mix(8) shl 8) or mix(0)
    }

    private fun luminosity(c: Int) =
        0.21 * channel(c, 16) + 0.72 * channel(c, 8) + 0.07 * channel(c, 0)

    /** `Color.contrast(other)`. */
    fun contrast(c: Int, other: Int): Double {
        val r = (luminosity(c) + 0.05) / (luminosity(other) + 0.05)
        return if (r >= 1) r else 1 / r
    }

    /** `ColorUtils.mixColors(c1, c2, amount)`: `amount` of `c1`, the rest `c2`. */
    fun mix(c1: Int, c2: Int, amount: Float): Int {
        fun ch(shift: Int): Int {
            val a = ((c1 shr shift) and 0xff).toFloat() * amount
            val b = ((c2 shr shift) and 0xff).toFloat() * (1.0f - amount)
            return ((a + b).toInt() and 0xff) shl shift
        }
        return ch(24) or ch(16) or ch(8) or ch(0)
    }

    /** `ColorUtils.setAlpha(color, alpha)`. */
    fun withAlpha(color: Int, alpha: Float): Int =
        ((alpha * 255).toInt() shl 24) or (color and 0x00FFFFFF)
}

/** dp and sp → px for a display (upstream's `dpToPixels` / `getDimension`). */
data class Units(val density: Float, val fontScale: Float = 1f) {
    fun dp(v: Float) = v * density

    fun sp(v: Float) = v * density * fontScale

    /** `R.dimen.baseSize` (20dp), as `getDimensionPixelSize` rounds it. */
    val baseSize: Int get() = (dp(20f) + 0.5f).toInt().coerceAtLeast(1)

    /** `R.dimen.tinyTextSize` (10sp). */
    val tinyTextSize: Float get() = sp(10f)

    /** `R.dimen.smallTextSize` (14sp). */
    val smallTextSize: Float get() = sp(14f)

    /** `R.dimen.regularTextSize` (16sp). */
    val regularTextSize: Float get() = sp(16f)
}
