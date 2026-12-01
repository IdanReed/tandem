package com.idanreed.habits.charts

import android.graphics.Color
import com.idanreed.habits.shared.ThemeVm

/**
 * Upstream's theme colours, as ARGB ints, for one of its themes.
 *
 * Two upstream colour systems meet here: the Android theme attributes
 * (`contrast0` … `contrast100`, `cardBgColor`, the palettes in
 * `res/values/colors.xml`) used by the `View` charts, and the core
 * `Theme` classes (`core/ui/views/Themes.kt`) used by `HistoryChart` and
 * `BarChart`. Where they agree they share a field.
 */
class ChartColors(
    val contrast0: Int,
    val contrast20: Int,
    val contrast40: Int,
    val contrast60: Int,
    val contrast80: Int,
    val contrast100: Int,
    /** `cardBgColor`. */
    val cardBackground: Int,
    /** `windowBackgroundColor`. */
    val windowBackground: Int,
    /** `headerBackgroundColor` (the subtitle card). */
    val headerBackground: Int,
    /** `colorPrimary`, or null when the toolbar takes the habit colour. */
    val toolbar: Int?,
    /** Default text colour (`android:textColor`). */
    val text: Int,
    private val palette: IntArray,
    /** Core `Theme.cardBackgroundColor` (transparent on widgets). */
    val chartBackground: Int,
    /** Core `Theme.lowContrastTextColor`. */
    val lowContrastText: Int,
    /** Core `Theme.mediumContrastTextColor`. */
    val mediumContrastText: Int,
    /** Core `Theme.highContrastTextColor`. */
    val highContrastText: Int,
    val isDark: Boolean,
) {
    /** A palette index (0..19) in this theme; out of range is upstream's fallback. */
    fun palette(index: Int): Int =
        palette.getOrElse(index) { if (isDark) Color.WHITE else Color.BLACK }

    companion object {
        private fun rgb(hex: Int) = hex or 0xFF000000.toInt()

        // res/values/material_colors.xml
        private val GREY_50 = rgb(0xFAFAFA)
        private val GREY_100 = rgb(0xF5F5F5)
        private val GREY_200 = rgb(0xEEEEEE)
        private val GREY_300 = rgb(0xE0E0E0)
        private val GREY_350 = rgb(0xD8D8D8)
        private val GREY_400 = rgb(0xBDBDBD)
        private val GREY_500 = rgb(0x9E9E9E)
        private val GREY_700 = rgb(0x616161)
        private val GREY_750 = rgb(0x525252)
        private val GREY_800 = rgb(0x424242)
        private val GREY_850 = rgb(0x303030)
        private val GREY_900 = rgb(0x212121)
        private val GREY_950 = rgb(0x101010)

        /** `lightPalette` (= core `LightTheme`). */
        val LIGHT_PALETTE =
            intArrayOf(
                0xD32F2F, 0xE64A19, 0xF57C00, 0xFF8F00, 0xF9A825, 0xAFB42B, 0x7CB342, 0x388E3C,
                0x00897B, 0x00ACC1, 0x039BE5, 0x1976D2, 0x303F9F, 0x5E35B1, 0x8E24AA, 0xD81B60,
                0x5D4037, 0x424242, 0x757575, 0x9E9E9E,
            ).map(::rgb).toIntArray()

        /** `darkPalette` (= core `DarkTheme`). */
        val DARK_PALETTE =
            intArrayOf(
                0xEF9A9A, 0xFFAB91, 0xFFCC80, 0xFFECB3, 0xFFF59D, 0xE6EE9C, 0xC5E1A5, 0x69F0AE,
                0x80CBC4, 0x80DEEA, 0x81D4FA, 0x64B5F6, 0x9FA8DA, 0xB39DDB, 0xCE93D8, 0xF48FB1,
                0xBCAAA4, 0xF5F5F5, 0xE0E0E0, 0x9E9E9E,
            ).map(::rgb).toIntArray()

        /** Core `WidgetTheme.color`, which every upstream widget uses. */
        val WIDGET_PALETTE =
            intArrayOf(
                0xD32F2F, 0xE64A19, 0xF57C00, 0xFF8F00, 0xF9A825, 0xAFB42B, 0x7CB342, 0x388E3C,
                0x00897B, 0x00ACC1, 0x039BE5, 0x1976D2, 0x6275F0, 0x5E35B1, 0x8E24AA, 0xD81B60,
                0x5D4037, 0x757575, 0x757575, 0x9E9E9E,
            ).map(::rgb).toIntArray()

        /** `AppBaseTheme` + core `LightTheme`. */
        val LIGHT =
            ChartColors(
                contrast0 = Color.WHITE,
                contrast20 = GREY_300,
                contrast40 = GREY_350,
                contrast60 = GREY_500,
                contrast80 = GREY_700,
                contrast100 = GREY_800,
                cardBackground = GREY_50,
                windowBackground = GREY_200,
                headerBackground = GREY_200,
                toolbar = null,
                text = GREY_800,
                palette = LIGHT_PALETTE,
                chartBackground = GREY_50,
                lowContrastText = GREY_300,
                mediumContrastText = GREY_500,
                highContrastText = rgb(0x202020),
                isDark = false,
            )

        /** `AppBaseThemeDark` + core `DarkTheme`. */
        val DARK =
            ChartColors(
                contrast0 = GREY_900,
                contrast20 = GREY_800,
                contrast40 = GREY_750,
                contrast60 = GREY_500,
                contrast80 = GREY_300,
                contrast100 = GREY_100,
                cardBackground = GREY_850,
                windowBackground = GREY_900,
                headerBackground = GREY_900,
                toolbar = GREY_950,
                text = GREY_100,
                palette = DARK_PALETTE,
                chartBackground = GREY_850,
                lowContrastText = GREY_800,
                mediumContrastText = GREY_500,
                highContrastText = GREY_100,
                isDark = true,
            )

        /** `AppBaseThemeDark.PureBlack` + core `PureBlackTheme`. */
        val PURE_BLACK =
            ChartColors(
                contrast0 = Color.BLACK,
                contrast20 = GREY_900,
                contrast40 = GREY_800,
                contrast60 = GREY_500,
                contrast80 = GREY_400,
                contrast100 = GREY_200,
                cardBackground = Color.BLACK,
                windowBackground = Color.BLACK,
                headerBackground = Color.BLACK,
                toolbar = Color.BLACK,
                text = GREY_200,
                palette = DARK_PALETTE,
                chartBackground = Color.BLACK,
                lowContrastText = GREY_900,
                mediumContrastText = GREY_500,
                highContrastText = GREY_100,
                isDark = true,
            )

        /**
         * The `WidgetTheme` style (widgets' `View` charts and backgrounds) +
         * core `WidgetTheme` (their history chart).
         */
        val WIDGET =
            ChartColors(
                contrast0 = Color.WHITE,
                contrast20 = 0x0FFFFFFF, // white_a0
                contrast40 = GREY_750,
                contrast60 = 0xAFFFFFFF.toInt(), // white_aa
                contrast80 = GREY_800,
                contrast100 = Color.WHITE,
                cardBackground = GREY_850,
                windowBackground = Color.TRANSPARENT,
                headerBackground = Color.TRANSPARENT,
                toolbar = null,
                text = Color.WHITE,
                palette = WIDGET_PALETTE,
                chartBackground = Color.TRANSPARENT,
                lowContrastText = Color.argb(26, 255, 255, 255), // WHITE.withAlpha(0.10)
                mediumContrastText = Color.argb(128, 255, 255, 255), // WHITE.withAlpha(0.50)
                highContrastText = Color.WHITE,
                isDark = true,
            )

        /** The app theme for a core `ThemeVm` (`ThemeSwitcher.apply`). */
        fun of(theme: ThemeVm): ChartColors =
            when {
                theme.dark && theme.pureBlack -> PURE_BLACK
                theme.dark -> DARK
                else -> LIGHT
            }
    }
}
