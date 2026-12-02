package com.idanreed.habits.ui.common

import androidx.annotation.DrawableRes
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.ReadOnlyComposable
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.em
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import androidx.compose.ui.zIndex
import com.idanreed.habits.R
import com.idanreed.habits.shared.Glyph
import com.idanreed.habits.ui.theme.Fa
import com.idanreed.habits.ui.theme.GravityCenter
import com.idanreed.habits.ui.theme.GravityCenterVertically
import com.idanreed.habits.ui.theme.HabitsColors
import com.idanreed.habits.ui.theme.LocalHabitsColors
import com.idanreed.habits.ui.theme.Material
import com.idanreed.habits.ui.theme.wholePx
import kotlin.math.roundToLong

/** Upstream `R.dimen.checkmarkWidth` / `checkmarkHeight`. */
val CheckmarkSize = 48.dp

/** Upstream `R.dimen.habitNameWidth`. */
val HabitNameWidth = 160.dp

/**
 * Upstream's `dp(x).toInt()`: the list views size themselves in code and
 * truncate to whole pixels, where a resource dimension rounds (3 dp is 7 px
 * at 420 dpi, not 8; T5 D9).
 */
val Dp.truncated: Dp
    @Composable
    @ReadOnlyComposable
    get() = with(LocalDensity.current) { toPx().toInt().toDp() }

/** The FontAwesome text for a core [Glyph]. */
fun Glyph.text(): String =
    when (this) {
        Glyph.CHECK -> Fa.CHECK
        Glyph.TIMES -> Fa.TIMES
        Glyph.SKIPPED -> Fa.SKIPPED
        Glyph.QUESTION -> Fa.QUESTION
        Glyph.ARROWCIRCLEUP -> Fa.ARROW_CIRCLE_UP
        Glyph.ARROWCIRCLEDOWN -> Fa.ARROW_CIRCLE_DOWN
    }

/**
 * Upstream's toolbar (`res/layout/toolbar.xml`, `setupToolbar`): 56dp under
 * the status bar, painted in [background] behind it too (the status bar
 * takes the toolbar colour), white title and icons, 2dp elevation.
 *
 * AppCompat's geometry: the navigation button is 56 dp wide and the title
 * starts at 72 dp (`contentInsetStartWithNavigation`), or at 16 dp without
 * one; children are centred with `Gravity`'s integer division. The bar is
 * drawn above what follows it, so its shadow falls over the content (T5 D7,
 * D13).
 */
@Composable
fun Toolbar(
    title: String,
    background: Color,
    modifier: Modifier = Modifier,
    onBack: (() -> Unit)? = null,
    backTag: String = "back",
    actions: @Composable RowScope.() -> Unit = {},
) {
    Box(modifier.zIndex(1f).fillMaxWidth().shadow(2.dp).background(background).windowInsetsPadding(WindowInsets.statusBars)) {
        Row(Modifier.fillMaxWidth().height(56.dp), verticalAlignment = GravityCenterVertically) {
            if (onBack != null) {
                Box(
                    Modifier.width(56.dp).fillMaxHeight().clickable(onClick = onBack).testTag(backTag),
                    contentAlignment = Alignment.Center,
                ) {
                    Icon(painterResource(R.drawable.ic_arrow_back), contentDescription = "Navigate up", tint = Color.White)
                }
            }
            Spacer(Modifier.width(16.dp))
            // An empty title leaves the row to the actions (the search field).
            if (title.isNotEmpty()) {
                Text(
                    title,
                    color = Color.White,
                    fontSize = 20.sp.wholePx,
                    fontWeight = FontWeight.Medium,
                    // MDC's toolbar title appearance (Headline6) tracks 0.0125 em.
                    letterSpacing = 0.0125.em,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.weight(1f).testTag("toolbar-title"),
                )
            }
            actions()
        }
    }
}

/**
 * An action item (AppCompat `ActionMenuItemView`): the drawable at its own
 * size and tint (`ic_action_add_dark` is 32 dp in #D8D9D9), 12 dp either
 * side, at least 48 dp wide and 48 dp tall.
 */
@Composable
fun ToolbarIcon(
    @DrawableRes icon: Int,
    description: String,
    tag: String,
    onClick: () -> Unit,
) {
    Box(
        Modifier.height(48.dp).widthIn(min = 48.dp).clickable(onClick = onClick).padding(horizontal = 12.dp).testTag(tag),
        contentAlignment = GravityCenter,
    ) {
        Icon(painterResource(icon), contentDescription = description, tint = Color.Unspecified)
    }
}

/**
 * The overflow button (`Widget.AppCompat.ActionButton.Overflow`): a 24 dp
 * icon with 6 dp before it and 10 dp after, 40 dp in all.
 */
@Composable
fun ToolbarOverflow(description: String, tag: String, onClick: () -> Unit) {
    Box(
        Modifier.height(48.dp).clickable(onClick = onClick).padding(start = 6.dp, end = 10.dp).testTag(tag),
        contentAlignment = Alignment.Center,
    ) {
        Icon(painterResource(R.drawable.ic_more_vert), contentDescription = description, tint = Color.White)
    }
}

/**
 * A validation error under a text field, as the edit form and the text
 * dialogs show upstream's `EditText.setError` messages: the error icon and
 * the message in red at 12 sp, 4 dp below the field.
 */
@Composable
fun FieldError(error: String, tag: String, modifier: Modifier = Modifier) {
    Row(modifier.padding(top = 4.dp), verticalAlignment = Alignment.CenterVertically) {
        Icon(painterResource(R.drawable.ic_error), null, tint = Material.errorRed, modifier = Modifier.size(16.dp))
        Text(error, color = Material.errorRed, fontSize = 12.sp.wholePx, modifier = Modifier.padding(start = 4.dp).testTag(tag))
    }
}

/**
 * Upstream `RingView`: a pie of [fraction] (rounded to [precision]) over a
 * 15%-alpha contrast100 track, with the centre punched out in [hole].
 */
@Composable
fun Ring(
    fraction: Float,
    color: Color,
    modifier: Modifier = Modifier,
    thickness: Dp = 3.dp,
    precision: Float = 1f / 16,
    hole: Color = LocalHabitsColors.current.cardBg,
) {
    val colors = LocalHabitsColors.current
    val inactive = colors.contrast100.copy(alpha = 0.15f)
    Canvas(modifier) {
        val diameter = minOf(size.width, size.height)
        val angle = 360f * (fraction / precision).roundToLong() * precision
        val arcSize = Size(diameter, diameter)
        drawArc(color, -90f, angle, useCenter = true, topLeft = Offset.Zero, size = arcSize)
        drawArc(inactive, angle - 90f, 360f - angle, useCenter = true, topLeft = Offset.Zero, size = arcSize)
        val t = thickness.toPx()
        if (t > 0) drawCircle(hole, radius = diameter / 2 - t, center = Offset(diameter / 2, diameter / 2))
    }
}

/**
 * Screenshot tests render dialogs inline (one window to capture); the app
 * uses real dialog windows.
 */
val LocalInlineDialogs = staticCompositionLocalOf { false }

@Composable
fun HabitsDialog(
    onDismissRequest: () -> Unit,
    properties: DialogProperties = DialogProperties(),
    scrim: Color = Color(0x99000000),
    content: @Composable () -> Unit,
) {
    if (LocalInlineDialogs.current) {
        Box(Modifier.fillMaxSize().background(scrim), contentAlignment = Alignment.Center) {
            Box(if (properties.usePlatformDefaultWidth) Modifier.padding(horizontal = 24.dp) else Modifier) { content() }
        }
    } else {
        Dialog(onDismissRequest = onDismissRequest, properties = properties) { content() }
    }
}

/** AppCompat's alert dialog background: white, or grey 800 in dark themes. */
val HabitsColors.dialogBg: Color get() = if (dark) Material.grey800 else Color.White

val HabitsColors.dialogText: Color get() = if (dark) Color.White else Color(0xDE000000)

val HabitsColors.dialogSecondaryText: Color get() = if (dark) Color(0xB3FFFFFF) else Color(0x8A000000)

/** A dialog button: AppCompat's borderless, all-caps, accent-coloured. */
data class DialogButton(val label: String, val tag: String, val onClick: () -> Unit)

/**
 * Upstream's `AlertDialog.Builder` look (AppCompat): title, custom content
 * and right-aligned text buttons on a 2dp-corner sheet.
 */
@Composable
fun AlertFrame(
    title: String?,
    buttons: List<DialogButton>,
    modifier: Modifier = Modifier,
    content: @Composable ColumnScope.() -> Unit,
) {
    val colors = LocalHabitsColors.current
    Surface(
        modifier.widthIn(min = 280.dp, max = 560.dp),
        shape = RoundedCornerShape(2.dp),
        color = colors.dialogBg,
        shadowElevation = 24.dp,
    ) {
        Column {
            if (title != null) {
                Text(
                    title,
                    color = colors.dialogText,
                    fontSize = 20.sp.wholePx,
                    fontWeight = FontWeight.Medium,
                    modifier = Modifier.padding(start = 24.dp, end = 24.dp, top = 20.dp, bottom = 4.dp),
                )
            }
            content()
            if (buttons.isNotEmpty()) {
                Row(
                    Modifier.fillMaxWidth().padding(horizontal = 8.dp, vertical = 8.dp),
                    horizontalArrangement = Arrangement.End,
                ) {
                    for (b in buttons) {
                        TextButton(onClick = b.onClick, modifier = Modifier.testTag(b.tag)) {
                            Text(b.label.uppercase(), color = colors.accent, fontSize = 14.sp.wholePx, fontWeight = FontWeight.Medium)
                        }
                    }
                }
            }
        }
    }
}
