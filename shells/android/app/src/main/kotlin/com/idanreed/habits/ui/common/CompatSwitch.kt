package com.idanreed.habits.ui.common

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.selection.toggleable
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.dp
import com.idanreed.habits.ui.theme.LocalHabitsColors

/**
 * Upstream's preference switch (`SwitchCompat` in a
 * `SwitchPreferenceCompat`, 48 dp wide): a short track and a 20 dp thumb
 * with a soft shadow; on, both take the accent colour (the track at 50%).
 */
@Composable
fun CompatSwitch(checked: Boolean, onChange: () -> Unit, modifier: Modifier = Modifier, enabled: Boolean = true) {
    val colors = LocalHabitsColors.current
    // Off: the thumb and track colours measured on upstream (T5).
    val thumb = if (checked) colors.accent else if (colors.dark) Color(0xFFB9B9B9) else Color(0xFFECECEC)
    val track =
        if (checked) {
            colors.accent.copy(alpha = 0.5f)
        } else if (colors.dark) {
            Color.White.copy(alpha = 0.3f)
        } else {
            Color.Black.copy(alpha = 0.3f)
        }
    Canvas(
        modifier
            .size(48.dp)
            .toggleable(value = checked, enabled = enabled, role = Role.Switch) { onChange() },
    ) {
        // Measured on upstream's settings (T5): the 34×14 dp track ends
        // 11.6 dp before the widget's end, and the 20 dp thumb's centre sits
        // 12.2 dp in from the track's end it rests on.
        val trackW = 34.dp.toPx()
        val trackH = 14.dp.toPx()
        val left = size.width - 11.6.dp.toPx() - trackW
        val top = (size.height - trackH) / 2
        drawRoundRect(track, Offset(left, top), Size(trackW, trackH), CornerRadius(trackH / 2))
        val r = 10.dp.toPx()
        val inset = 12.2.dp.toPx()
        val cx = if (checked) left + trackW - inset else left + inset
        val cy = size.height / 2
        // The elevation shadow, approximated by two soft rings.
        drawCircle(Color.Black.copy(alpha = 0.10f), r + 1.5.dp.toPx(), Offset(cx, cy + 1.dp.toPx()))
        drawCircle(Color.Black.copy(alpha = 0.08f), r + 0.5.dp.toPx(), Offset(cx, cy + 0.5.dp.toPx()))
        drawCircle(thumb, r, Offset(cx, cy))
    }
}
