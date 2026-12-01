package com.idanreed.habits.charts

import androidx.compose.foundation.text.BasicText
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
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
) = TextStyle(
    color = Color(color),
    fontSize = size,
    fontWeight = weight,
    fontFamily = family,
    textAlign = align,
    letterSpacing = 0.sp,
    platformStyle = PlatformTextStyle(includeFontPadding = true),
)

/** Upstream's plain `TextView`. */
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
) {
    BasicText(
        text = text,
        modifier = modifier,
        style = viewTextStyle(size, color, weight, family, align),
        maxLines = maxLines,
        overflow = overflow,
    )
}
