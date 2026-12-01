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
import com.idanreed.habits.ui.theme.Material

/**
 * Upstream's preference switch (AppCompat `SwitchCompat` in a
 * `SwitchPreferenceCompat`): a 34×14 dp track and a 20 dp thumb with a soft
 * shadow; on, both take the accent colour (the track at 50%).
 */
@Composable
fun CompatSwitch(checked: Boolean, onChange: () -> Unit, modifier: Modifier = Modifier, enabled: Boolean = true) {
    val colors = LocalHabitsColors.current
    val thumb = if (checked) colors.accent else if (colors.dark) Material.grey400 else Material.grey50
    val track =
        if (checked) {
            colors.accent.copy(alpha = 0.5f)
        } else if (colors.dark) {
            Color.White.copy(alpha = 0.3f)
        } else {
            Color.Black.copy(alpha = 0.38f)
        }
    Canvas(
        modifier
            .size(width = 52.dp, height = 48.dp)
            .toggleable(value = checked, enabled = enabled, role = Role.Switch) { onChange() },
    ) {
        val trackW = 34.dp.toPx()
        val trackH = 14.dp.toPx()
        val left = (size.width - trackW) / 2
        val top = (size.height - trackH) / 2
        drawRoundRect(track, Offset(left, top), Size(trackW, trackH), CornerRadius(trackH / 2))
        val r = 10.dp.toPx()
        val cx = if (checked) left + trackW - r + 3.dp.toPx() else left + r - 3.dp.toPx()
        val cy = size.height / 2
        // The elevation shadow, approximated by two soft rings.
        drawCircle(Color.Black.copy(alpha = 0.10f), r + 1.5.dp.toPx(), Offset(cx, cy + 1.dp.toPx()))
        drawCircle(Color.Black.copy(alpha = 0.08f), r + 0.5.dp.toPx(), Offset(cx, cy + 0.5.dp.toPx()))
        drawCircle(thumb, r, Offset(cx, cy))
    }
}
