package com.idanreed.habits.ui.theme

import androidx.compose.material.ripple.RippleAlpha
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.LocalRippleConfiguration
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.RippleConfiguration
import androidx.compose.material3.Typography
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.ReadOnlyComposable
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Alignment
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.PlatformTextStyle
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.DeviceFontFamilyName
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.TextUnit
import androidx.compose.ui.unit.sp
import com.idanreed.habits.charts.FontAwesome
import com.idanreed.habits.shared.ColorVm
import com.idanreed.habits.shared.ThemeVm
import kotlin.math.roundToInt

/** Upstream `res/values/material_colors.xml` (the ones the app uses). */
object Material {
    val white = Color(0xFFFFFFFF)
    val black = Color(0xFF000000)
    val grey50 = Color(0xFFFAFAFA)
    val grey100 = Color(0xFFF5F5F5)
    val grey200 = Color(0xFFEEEEEE)
    val grey300 = Color(0xFFE0E0E0)
    val grey350 = Color(0xFFD8D8D8)
    val grey400 = Color(0xFFBDBDBD)
    val grey500 = Color(0xFF9E9E9E)
    val grey600 = Color(0xFF757575)
    val grey700 = Color(0xFF616161)
    val grey750 = Color(0xFF525252)
    val grey800 = Color(0xFF424242)
    val grey850 = Color(0xFF303030)
    val grey900 = Color(0xFF212121)
    val grey950 = Color(0xFF101010)
    val blue300 = Color(0xFF64B5F6)
    val blue700 = Color(0xFF1976D2)
    val blue800 = Color(0xFF1565C0)
    val indigo500 = Color(0xFF3F51B5)
    val errorRed = Color(0xFFD32F2F)
}

/** Upstream's 20-colour palettes (`res/values/colors.xml`). */
object Palette {
    val light =
        listOf(
            0xFFD32F2F, 0xFFE64A19, 0xFFF57C00, 0xFFFF8F00, 0xFFF9A825, 0xFFAFB42B, 0xFF7CB342,
            0xFF388E3C, 0xFF00897B, 0xFF00ACC1, 0xFF039BE5, 0xFF1976D2, 0xFF303F9F, 0xFF5E35B1,
            0xFF8E24AA, 0xFFD81B60, 0xFF5D4037, 0xFF424242, 0xFF757575, 0xFF9E9E9E,
        ).map { Color(it) }

    val dark =
        listOf(
            0xFFEF9A9A, 0xFFFFAB91, 0xFFFFCC80, 0xFFFFECB3, 0xFFFFF59D, 0xFFE6EE9C, 0xFFC5E1A5,
            0xFF69F0AE, 0xFF80CBC4, 0xFF80DEEA, 0xFF81D4FA, 0xFF64B5F6, 0xFF9FA8DA, 0xFFB39DDB,
            0xFFCE93D8, 0xFFF48FB1, 0xFFBCAAA4, 0xFFF5F5F5, 0xFFE0E0E0, 0xFF9E9E9E,
        ).map { Color(it) }
}

/**
 * Upstream's theme attributes (`res/values/styles.xml`): `AppBaseTheme`,
 * `AppBaseThemeDark` and `AppBaseThemeDark.PureBlack`.
 */
@Immutable
data class HabitsColors(
    val dark: Boolean,
    val palette: List<Color>,
    val contrast0: Color,
    val contrast20: Color,
    val contrast40: Color,
    val contrast60: Color,
    val contrast80: Color,
    val contrast100: Color,
    /** `android:textColor`. */
    val text: Color,
    val cardBg: Color,
    val windowBg: Color,
    val headerBg: Color,
    val highlightedBg: Color,
    /** `colorPrimary`: toolbars when `useHabitColorAsPrimary` is off. */
    val primary: Color,
    /** `aboutScreenColor`, also `colorAccent`. */
    val accent: Color,
    val useHabitColorAsPrimary: Boolean,
    val actionModeBg: Color,
) {
    fun palette(index: Int): Color = palette[index.coerceIn(0, palette.lastIndex)]

    fun color(vm: ColorVm): Color =
        when (vm) {
            is ColorVm.Palette -> palette(vm.index)
            ColorVm.Contrast40 -> contrast40
            ColorVm.Contrast60 -> contrast60
        }

    /** Upstream `setupToolbar`: the habit colour in light mode, else `colorPrimary`. */
    fun toolbar(paletteIndex: Int): Color = if (useHabitColorAsPrimary) palette(paletteIndex) else primary

    companion object {
        val Light =
            HabitsColors(
                dark = false,
                palette = Palette.light,
                contrast0 = Material.white,
                contrast20 = Material.grey300,
                contrast40 = Material.grey350,
                contrast60 = Material.grey500,
                contrast80 = Material.grey700,
                contrast100 = Material.grey800,
                text = Material.grey800,
                cardBg = Material.grey50,
                windowBg = Material.grey200,
                headerBg = Material.grey200,
                highlightedBg = Material.grey100,
                primary = Color(0xFF363636),
                accent = Material.blue800,
                useHabitColorAsPrimary = true,
                actionModeBg = Material.grey700,
            )

        val Dark =
            HabitsColors(
                dark = true,
                palette = Palette.dark,
                contrast0 = Material.grey900,
                contrast20 = Material.grey800,
                contrast40 = Material.grey750,
                contrast60 = Material.grey500,
                contrast80 = Material.grey300,
                contrast100 = Material.grey100,
                text = Material.grey100,
                cardBg = Material.grey850,
                windowBg = Material.grey900,
                headerBg = Material.grey900,
                highlightedBg = Material.grey800,
                primary = Material.grey950,
                accent = Material.blue300,
                useHabitColorAsPrimary = false,
                actionModeBg = Material.grey800,
            )

        val PureBlack =
            Dark.copy(
                contrast0 = Material.black,
                contrast20 = Material.grey900,
                contrast40 = Material.grey800,
                contrast60 = Material.grey500,
                contrast80 = Material.grey400,
                contrast100 = Material.grey200,
                text = Material.grey200,
                cardBg = Material.black,
                windowBg = Material.black,
                headerBg = Material.black,
                highlightedBg = Material.black,
                primary = Material.black,
            )

        fun of(theme: ThemeVm): HabitsColors =
            when {
                theme.pureBlack -> PureBlack
                theme.dark -> Dark
                else -> Light
            }
    }
}

val LocalHabitsColors = staticCompositionLocalOf { HabitsColors.Light }

object Fonts {
    /** Upstream's FontAwesome (checkmarks, icons); one copy, in `:charts`. */
    val fontAwesome: FontFamily = FontAwesome.family

    /** Upstream `NumberButtonView`: sans-serif-condensed. */
    val condensed =
        FontFamily(
            Font(DeviceFontFamilyName("sans-serif-condensed"), FontWeight.Normal),
            Font(DeviceFontFamilyName("sans-serif-condensed"), FontWeight.Bold),
        )
}

/**
 * Text measured like upstream's TextViews: line height from the font's
 * metrics with font padding, not Material 3's fixed line heights (which
 * spread 14 sp text over 24 sp lines), and no tracking (Material 3's body
 * styles add 0.25–0.5 sp, which ran every label ~6% wide; T5 D8).
 */
private fun TextStyle.textView() =
    copy(
        letterSpacing = 0.sp,
        lineHeight = TextUnit.Unspecified,
        lineHeightStyle = null,
        platformStyle = PlatformTextStyle(includeFontPadding = true),
    )

/**
 * This size as a TextView applies one from XML or a text appearance:
 * `TextView` reads `android:textSize` with `getDimensionPixelSize`, so it
 * draws at a whole number of pixels (14 sp is 36.75 px at 420 dpi and is
 * drawn at 37). The glyphs, advances and line height follow, so text at a
 * fractional size runs 1–4% narrower and a line 1–2 px shorter (T5 D11,
 * D15). Canvas-drawn text (`Paint.setTextSize(getDimension(…))`) keeps the
 * exact size and must not use this.
 */
val TextUnit.wholePx: TextUnit
    @Composable
    @ReadOnlyComposable
    get() = with(LocalDensity.current) { (toPx() + 0.5f).toInt().toSp() }

/**
 * `Gravity.CENTER_VERTICAL` as Android lays it out: the leftover space is
 * halved with integer division, so an odd remainder puts the extra pixel
 * below (Compose's `CenterVertically` rounds it the other way).
 */
val GravityCenterVertically: Alignment.Vertical = Alignment.Vertical { size, space -> (space - size) / 2 }

/**
 * A TextView's own `gravity="center"`: the line centred at a rounded offset
 * (StaticLayout draws it at a fractional one), the block vertically with
 * integer division.
 */
val TextGravityCenter: Alignment =
    Alignment { size, space, _ ->
        IntOffset(((space.width - size.width) / 2f).roundToInt(), (space.height - size.height) / 2)
    }

/** `Gravity.CENTER`, with the same integer division on both axes. */
val GravityCenter: Alignment =
    Alignment { size, space, _ -> IntOffset((space.width - size.width) / 2, (space.height - size.height) / 2) }

private val TextViewTypography: Typography =
    Typography().run {
        Typography(
            displayLarge = displayLarge.textView(),
            displayMedium = displayMedium.textView(),
            displaySmall = displaySmall.textView(),
            headlineLarge = headlineLarge.textView(),
            headlineMedium = headlineMedium.textView(),
            headlineSmall = headlineSmall.textView(),
            titleLarge = titleLarge.textView(),
            titleMedium = titleMedium.textView(),
            titleSmall = titleSmall.textView(),
            bodyLarge = bodyLarge.textView(),
            bodyMedium = bodyMedium.textView(),
            bodySmall = bodySmall.textView(),
            labelLarge = labelLarge.textView(),
            labelMedium = labelMedium.textView(),
            labelSmall = labelSmall.textView(),
        )
    }

/** Material's default ripple alphas, minus the hover overlay. */
@OptIn(ExperimentalMaterial3Api::class)
private val NoHoverRipple =
    RippleConfiguration(
        rippleAlpha = RippleAlpha(draggedAlpha = 0.16f, focusedAlpha = 0.1f, hoveredAlpha = 0f, pressedAlpha = 0.1f),
    )

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun HabitsTheme(theme: ThemeVm, content: @Composable () -> Unit) {
    val colors = HabitsColors.of(theme)
    val scheme =
        if (colors.dark) {
            darkColorScheme(
                primary = colors.accent,
                secondary = colors.accent,
                background = colors.windowBg,
                surface = colors.contrast0,
                surfaceContainerHigh = colors.contrast0,
                surfaceContainer = colors.contrast0,
                // The time picker's dial and unselected fields.
                surfaceContainerHighest = Material.grey800,
                onSurface = colors.text,
                onBackground = colors.text,
                onSurfaceVariant = colors.contrast60,
                outline = colors.contrast40,
            )
        } else {
            lightColorScheme(
                primary = colors.accent,
                secondary = colors.accent,
                background = colors.windowBg,
                surface = colors.contrast0,
                surfaceContainerHigh = colors.contrast0,
                surfaceContainer = colors.contrast0,
                surfaceContainerHighest = Material.grey200,
                onSurface = colors.text,
                onBackground = colors.text,
                onSurfaceVariant = Material.grey600,
                outline = colors.contrast40,
            )
        }
    MaterialTheme(colorScheme = scheme, typography = TextViewTypography) {
        CompositionLocalProvider(
            LocalHabitsColors provides colors,
            // Upstream's views draw no hover highlight under a mouse pointer;
            // pressed ripples stay (the T5 harness scrolls with the wheel).
            LocalRippleConfiguration provides NoHoverRipple,
            content = content,
        )
    }
}

/** FontAwesome code points upstream draws (`res/values/fontawesome.xml`). */
object Fa {
    const val CHECK = ""
    const val TIMES = ""
    const val SKIPPED = ""
    const val QUESTION = ""
    const val ARROW_CIRCLE_UP = ""
    const val ARROW_CIRCLE_DOWN = ""
    const val STAR_HALF_O = ""
    const val UMBRELLA_BEACH = ""
    const val BELL_O = ""
    const val CALENDAR = ""
    const val TAG = ""
}
