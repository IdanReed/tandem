package com.idanreed.habits.charts

import android.graphics.Bitmap
import android.graphics.Canvas
import com.idanreed.habits.charts.draw.Colors
import com.idanreed.habits.charts.draw.DpCanvas
import com.idanreed.habits.charts.draw.HistoryChartDrawer
import com.idanreed.habits.charts.draw.Units
import com.idanreed.habits.shared.HistoryCell
import com.idanreed.habits.shared.HistoryChartViewModel
import com.idanreed.habits.shared.HistoryColumn
import com.idanreed.habits.shared.SquareState
import com.idanreed.habits.shared.ThemeVm
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** The drawing helpers' geometry and colour maths, against upstream's formulas. */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [36])
class ChartGeometryTest {
    /** 60 weeks; cell `day` = column × 7 + row; the last week stops at its third day (today). */
    private val chart =
        HistoryChartViewModel(
            weekdayLabels = listOf("Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"),
            narrowWeekdayLabels = listOf("S", "M", "T", "W", "T", "F", "S"),
            columns =
                List(60) { c ->
                    val rows = if (c == 59) 3 else 7
                    HistoryColumn(
                        header = "",
                        cells =
                            List(rows) { r ->
                                HistoryCell(c * 7 + r, "$r", SquareState.OFF, null, c == 59 && r == 2, null)
                            },
                    )
                },
        )

    /** A 70dp × 80dp chart at density 1: narrow labels, 10dp squares, 7 columns. */
    private fun drawn(dataOffset: Int = 0, padding: Double = 0.0, height: Int = 80): HistoryChartDrawer {
        val drawer = HistoryChartDrawer(chart, ChartColors.LIGHT, 0xFF388E3C.toInt(), padding)
        val bitmap = Bitmap.createBitmap(70, height, Bitmap.Config.ARGB_8888)
        drawer.draw(DpCanvas(Canvas(bitmap), 1f, 70, height), dataOffset)
        return drawer
    }

    @Test
    fun history_shows_the_newest_weeks_right_aligned() {
        val drawer = drawn()
        // Row 0 is the month header; the leftmost column is week 53, the rightmost today's.
        assertEquals(53 * 7, drawer.cellAt(5.0, 15.0)!!.day)
        assertEquals(59 * 7, drawer.cellAt(65.0, 15.0)!!.day)
        assertEquals(59 * 7 + 2, drawer.cellAt(65.0, 35.0)!!.day)
        assertEquals(53, drawer.maxDataOffset)
    }

    @Test
    fun history_hit_test_ignores_the_header_the_future_and_the_margins() {
        val drawer = drawn()
        assertNull(drawer.cellAt(5.0, 5.0)) // header row
        assertNull(drawer.cellAt(65.0, 75.0)) // after today in the last week
        assertNull(drawer.cellAt(-1.0, 15.0))
        assertNull(drawer.cellAt(71.0, 15.0)) // right of the last column
    }

    @Test
    fun history_scrolls_back_by_whole_weeks_and_stops_at_the_oldest() {
        assertEquals(51 * 7 + 4, drawn(dataOffset = 2).cellAt(5.0, 55.0)!!.day)
        assertEquals(0, drawn(dataOffset = 999).cellAt(5.0, 15.0)!!.day)
    }

    @Test
    fun history_padding_offsets_the_grid_and_sizes_the_squares() {
        // 100dp tall with 10dp padding: round(80 / 8) = 10dp squares, from (10, 10).
        val drawer = drawn(padding = 10.0, height = 100)
        assertNull(drawer.cellAt(5.0, 25.0))
        // floor((70 − 20) / 10) = 5 columns: weeks 55..59.
        assertEquals(55 * 7, drawer.cellAt(15.0, 25.0)!!.day)
        assertEquals(10.0 + 1, drawer.dataColumnWidth, 0.0)
    }

    @Test
    fun colour_maths_matches_upstream() {
        // Color.blendWith(cardBackground, 0.5) of green_700 on grey_50: (0x38+0xFA)/2 …
        assertEquals(0xFF99C49B.toInt(), Colors.blend(0xFF388E3C.toInt(), 0xFFFAFAFA.toInt(), 0.5))
        // Blending with transparent halves the alpha too (the widget theme).
        assertEquals(0x801C471E.toInt(), Colors.blend(0xFF388E3C.toInt(), 0, 0.5))
        // ColorUtils.mixColors truncates each channel: 224 × 0.66 + 56 × 0.34 = 166.88 → 0xA6.
        assertEquals(0xA6C4A8, Colors.mix(0xFFE0E0E0.toInt(), 0xFF388E3C.toInt(), 0.66f) and 0xFFFFFF)
        // RingView's inactive colour: contrast100 at (0.15 × 255).toInt() alpha.
        assertEquals(0x26424242, Colors.withAlpha(0xFF424242.toInt(), 0.15f))
        assertEquals(1.0, Colors.contrast(0xFF9E9E9E.toInt(), 0xFF9E9E9E.toInt()), 1e-12)
    }

    @Test
    fun units_round_base_size_like_get_dimension_pixel_size() {
        assertEquals(53, Units(2.625f).baseSize) // 52.5 → 53
        assertEquals(26.25f, Units(2.625f).tinyTextSize, 1e-4f)
        assertEquals(40, Units(2f).baseSize)
    }

    @Test
    fun theme_view_model_picks_the_palette() {
        assertSame(ChartColors.LIGHT, ChartColors.of(ThemeVm(dark = false, pureBlack = true)))
        assertSame(ChartColors.DARK, ChartColors.of(ThemeVm(dark = true, pureBlack = false)))
        assertSame(ChartColors.PURE_BLACK, ChartColors.of(ThemeVm(dark = true, pureBlack = true)))
        assertEquals(0xFF69F0AE.toInt(), ChartColors.DARK.palette(7))
        assertEquals(0xFF6275F0.toInt(), ChartColors.WIDGET.palette(12))
        assertEquals(android.graphics.Color.BLACK, ChartColors.LIGHT.palette(20))
    }
}
