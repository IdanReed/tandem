package com.idanreed.habits.widgets

import android.content.Context
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.graphics.Rect
import android.graphics.RectF
import android.graphics.Typeface
import android.text.Layout
import android.text.StaticLayout
import android.text.TextPaint
import android.text.TextUtils
import com.idanreed.habits.charts.ChartColors
import com.idanreed.habits.charts.FontAwesome
import com.idanreed.habits.charts.draw.DpCanvas
import com.idanreed.habits.charts.draw.FrequencyChartDrawer
import com.idanreed.habits.charts.draw.HistoryChartDrawer
import com.idanreed.habits.charts.draw.RingDrawer
import com.idanreed.habits.charts.draw.ScoreChartDrawer
import com.idanreed.habits.charts.draw.StreakChartDrawer
import com.idanreed.habits.charts.draw.TargetChartDrawer
import com.idanreed.habits.charts.draw.Units
import com.idanreed.habits.charts.text
import com.idanreed.habits.shared.CheckmarkLabel
import com.idanreed.habits.shared.CheckmarkWidgetContent
import com.idanreed.habits.shared.HabitWidgetViewModel
import com.idanreed.habits.shared.WidgetContent
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt

/**
 * Draws one habit widget into a bitmap, as upstream does (`BaseWidget`
 * measures its `View` at the widget's size and puts `view.draw()`'s bitmap
 * in an `ImageView`). Ports `HabitWidgetView` (the card), `CheckmarkWidgetView`
 * + `widget_checkmark.xml`, and `GraphWidgetView` + `widget_graph.xml`.
 */
object WidgetRenderer {
    private val colors = ChartColors.WIDGET

    /**
     * The bitmap for `vm` in a `widthPx` × `heightPx` widget. A checkmark
     * widget's bitmap may be smaller (its view keeps a ≤ 1.5 aspect ratio);
     * show it centred and scaled to fit, like upstream's `ImageView`.
     */
    fun render(context: Context, vm: HabitWidgetViewModel, widthPx: Int, heightPx: Int): Bitmap {
        val metrics = context.resources.displayMetrics
        val units = Units(metrics.density, context.resources.configuration.fontScale)
        val content = vm.content
        if (content is WidgetContent.Checkmark) {
            var w = max(1, widthPx)
            var h = max(1, heightPx)
            // CheckmarkWidgetView.onMeasure
            if (h >= w) h = min(h, (w * 1.5).roundToInt()) else w = min(w, h)
            val bitmap = Bitmap.createBitmap(w, h, Bitmap.Config.ARGB_8888)
            drawCheckmark(context, Canvas(bitmap), w, h, units, vm, content.value)
            return bitmap
        }
        val w = max(1, widthPx)
        val h = max(1, heightPx)
        val bitmap = Bitmap.createBitmap(w, h, Bitmap.Config.ARGB_8888)
        drawGraph(Canvas(bitmap), w, h, units, vm)
        return bitmap
    }

    /**
     * `HabitWidgetView.rebuildBackground`: an 18dp rounded card with a black
     * shadow (2dp radius, 1dp offset), inset so the shadow fits. Returns the
     * inset, which is also the frame's padding (an `InsetDrawable` background).
     */
    private fun drawCard(canvas: Canvas, w: Int, h: Int, units: Units, color: Int, alpha: Int, shadowAlpha: Int): Rect {
        val shadowRadius = units.dp(2f).toInt()
        val shadowOffset = units.dp(1f).toInt()
        val corner = units.dp(18f)
        val lt = max(shadowRadius - shadowOffset, 0)
        val rb = shadowRadius + shadowOffset
        val paint = Paint(Paint.ANTI_ALIAS_FLAG)
        paint.setShadowLayer(
            shadowRadius.toFloat(),
            shadowOffset.toFloat(),
            shadowOffset.toFloat(),
            Color.argb(shadowAlpha, 0, 0, 0),
        )
        paint.color = color
        paint.alpha = alpha
        canvas.drawRoundRect(RectF(lt.toFloat(), lt.toFloat(), (w - rb).toFloat(), (h - rb).toFloat()), corner, corner, paint)
        return Rect(lt, lt, rb, rb)
    }

    private fun drawCheckmark(
        context: Context,
        canvas: Canvas,
        w: Int,
        h: Int,
        units: Units,
        vm: HabitWidgetViewModel,
        c: CheckmarkWidgetContent,
    ) {
        // CheckmarkWidgetView.refresh: checked → habit colour + contrast0, else cardBgColor + contrast60.
        val background = if (c.checked) colors.palette(vm.color) else colors.cardBackground
        val foreground = if (c.checked) colors.contrast0 else colors.contrast60
        val pad = drawCard(canvas, w, h, units, background, vm.backgroundAlpha, vm.shadowAlpha)
        val innerW = w - pad.left - pad.right
        val innerH = h - pad.top - pad.bottom

        val textSize = min(0.175f * w, units.smallTextSize)
        val isNumber = c.label is CheckmarkLabel.Text

        // The label: sans-serif-condensed, centred, at most 2 balanced lines, ellipsized.
        val labelPaint =
            TextPaint(Paint.ANTI_ALIAS_FLAG).apply {
                this.textSize = textSize
                color = foreground
                typeface = Typeface.create("sans-serif-condensed", Typeface.NORMAL)
            }
        val labelWidth = max(1, innerW - units.dp(12f).roundToInt())
        val label =
            StaticLayout.Builder.obtain(vm.title, 0, vm.title.length, labelPaint, labelWidth)
                .setAlignment(Layout.Alignment.ALIGN_CENTER)
                .setBreakStrategy(Layout.BREAK_STRATEGY_BALANCED)
                .setMaxLines(2)
                .setEllipsize(TextUtils.TruncateAt.END)
                .build()
        val labelH = label.height

        // widget_checkmark.xml: ring (weight 0.9, top margin 8dp) over label (weight 0.1, margins 4dp).
        val m8 = units.dp(8f).roundToInt()
        val m4 = units.dp(4f).roundToInt()
        val remaining = innerH - m8 - (m4 + labelH + m4)
        val ringShare = max(0, (0.9f * remaining).toInt())
        val labelBoxH = labelH + max(0, remaining - ringShare)
        val diameter = max(1, min(ringShare, innerW - 2 * m4))
        val totalLength = m8 + diameter + m4 + labelBoxH + m4
        val top = pad.top + (innerH - totalLength) / 2
        val ringTop = top + m8
        val ringLeft = pad.left + (innerW - diameter) / 2
        RingDrawer.draw(
            canvas,
            ringLeft.toFloat(),
            ringTop.toFloat(),
            diameter.toFloat(),
            c.ringFraction,
            foreground,
            RingDrawer.inactive(colors.contrast100),
            background,
            thickness = 0.03f * w,
            transparent = true,
            text =
                when (val l = c.label) {
                    is CheckmarkLabel.Glyph -> l.value.text
                    is CheckmarkLabel.Text -> l.value
                },
            textSize = if (isNumber) textSize * 0.9f else textSize,
            typeface = FontAwesome.typeface(context),
            strokedText = c.strokedLabel,
        )
        // gravity="center" in the label's (weight-stretched) box.
        val labelTop = ringTop + diameter + m4 + (labelBoxH - labelH) / 2
        canvas.save()
        canvas.translate((pad.left + units.dp(6f).roundToInt()).toFloat(), labelTop.toFloat())
        label.draw(canvas)
        canvas.restore()
    }

    private fun drawGraph(canvas: Canvas, w: Int, h: Int, units: Units, vm: HabitWidgetViewModel) {
        val pad = drawCard(canvas, w, h, units, colors.cardBackground, vm.backgroundAlpha, vm.shadowAlpha)
        // widget_graph.xml: innerFrame padding 4dp top, 8dp elsewhere; title 14sp white, ≤ 2 lines.
        val left = pad.left + units.dp(8f).roundToInt()
        val right = w - pad.right - units.dp(8f).roundToInt()
        var top = pad.top + units.dp(4f).roundToInt()
        val bottom = h - pad.bottom - units.dp(8f).roundToInt()
        val width = max(1, right - left)

        val titlePaint =
            TextPaint(Paint.ANTI_ALIAS_FLAG).apply {
                textSize = units.smallTextSize
                color = Color.WHITE
            }
        val title =
            StaticLayout.Builder.obtain(vm.title, 0, vm.title.length, titlePaint, width)
                .setAlignment(Layout.Alignment.ALIGN_CENTER)
                .setMaxLines(2)
                .build()
        canvas.save()
        canvas.translate(left.toFloat(), top.toFloat())
        title.draw(canvas)
        canvas.restore()
        top += title.height

        val chartW = max(1, right - left)
        val chartH = max(1, bottom - top)
        val color = colors.palette(vm.color)
        canvas.save()
        canvas.translate(left.toFloat(), top.toFloat())
        canvas.clipRect(0, 0, chartW, chartH)
        when (val content = vm.content) {
            is WidgetContent.History ->
                HistoryChartDrawer(content.value, colors, color, padding = 2.5)
                    .draw(DpCanvas(canvas, units.density, chartW, chartH), 0)
            is WidgetContent.Score ->
                ScoreChartDrawer(content.value, colors, color, units, transparent = true)
                    .draw(canvas, chartW, chartH, 0)
            is WidgetContent.Streaks ->
                StreakChartDrawer(content.value, colors, color, units, maxRows = chartH / units.baseSize)
                    .draw(canvas, chartW)
            is WidgetContent.Frequency ->
                FrequencyChartDrawer(content.value, colors, color).draw(canvas, chartW, chartH, 0)
            is WidgetContent.Target ->
                TargetChartDrawer(content.value, colors, color, units).draw(canvas, chartW, chartH, fill = true)
            is WidgetContent.Checkmark -> Unit
        }
        canvas.restore()
    }
}
