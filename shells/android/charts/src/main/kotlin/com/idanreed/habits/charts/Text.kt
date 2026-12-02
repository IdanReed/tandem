package com.idanreed.habits.charts

import androidx.compose.foundation.text.BasicText
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.PlatformTextStyle
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.TextUnit
import androidx.compose.ui.unit.sp

/** A `TextView`-like style: no line height or letter spacing, font padding included. */
@Suppress("DEPRECATION")
internal fun viewTextStyle(
    size: TextUnit,
    color: Int,
    weight: FontWeight? = null,
    family: FontFamily? = null,
    align: TextAlign = TextAlign.Unspecified,
    tracking: TextUnit = 0.sp,
) = TextStyle(
    color = Color(color),
    fontSize = size,
    fontWeight = weight,
    fontFamily = family,
    textAlign = align,
    letterSpacing = tracking,
    platformStyle = PlatformTextStyle(includeFontPadding = true),
)

/**
 * Upstream's plain `TextView`, at the size it really draws: TextView reads
 * `android:textSize` with `getDimensionPixelSize`, so 14 sp is drawn at
 * 37 px rather than 36.75 at 420 dpi, which widens the text 1–4% and its
 * line by 2 px (T5 D11, D15).
 */
@Composable
internal fun ViewText(
    text: String,
    size: TextUnit,
    color: Int,
    modifier: Modifier = Modifier,
    weight: FontWeight? = null,
    family: FontFamily? = null,
    align: TextAlign = TextAlign.Unspecified,
    maxLines: Int = Int.MAX_VALUE,
    overflow: TextOverflow = TextOverflow.Clip,
    tracking: TextUnit = 0.sp,
) {
    BasicText(
        text = text,
        modifier = modifier,
        style =
            viewTextStyle(
                with(LocalDensity.current) { (size.toPx() + 0.5f).toInt().toSp() },
                color,
                weight,
                family,
                align,
                tracking,
            ),
        maxLines = maxLines,
        overflow = overflow,
    )
}
