package com.idanreed.habits.charts

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.graphics.vector.addPathNodes
import androidx.compose.ui.unit.dp

/**
 * The few toolbar icons, as vectors (Material icons, Apache 2.0; the pencil
 * is upstream's `ic_action_edit_dark`), so the module needs no icon library.
 */
internal object Icons {
    private fun icon(name: String, size: Float, viewport: Float, pathData: String, dx: Float = 0f) =
        ImageVector.Builder(name, size.dp, size.dp, viewport, viewport)
            .addGroup(translationX = dx, translationY = dx)
            .addPath(addPathNodes(pathData), fill = SolidColor(Color.White))
            .clearGroup()
            .build()

    /** `abc_ic_ab_back_material`. */
    val ArrowBack = icon("back", 24f, 24f, "M20,11H7.83l5.59,-5.59L12,4l-8,8 8,8 1.41,-1.41L7.83,13H20v-2z")

    /** `abc_ic_menu_overflow_material`. */
    val MoreVert =
        icon(
            "overflow", 24f, 24f,
            "M12,8c1.1,0 2,-0.9 2,-2s-0.9,-2 -2,-2 -2,0.9 -2,2 0.9,2 2,2zM12,10c-1.1,0 -2,0.9 -2,2s0.9,2 " +
                "2,2 2,-0.9 2,-2 -0.9,-2 -2,-2zM12,16c-1.1,0 -2,0.9 -2,2s0.9,2 2,2 2,-0.9 2,-2 -0.9,-2 -2,-2z",
        )

    /** `ic_action_edit_dark` (32dp, drawn tinted `#D8D9D9`). */
    val Edit =
        icon(
            "edit", 32f, 32f,
            "M3,17.25V21h3.75L17.81,9.94l-3.75,-3.75L3,17.25zM20.71,7.04c0.39,-0.39 0.39,-1.02 0,-1.41" +
                "l-2.34,-2.34c-0.39,-0.39 -1.02,-0.39 -1.41,0l-1.83,1.83 3.75,3.75 1.83,-1.83z",
            dx = 4f,
        )

    /** `ic_arrow_drop_down`: the spinners' arrow. */
    val ArrowDropDown = icon("dropdown", 24f, 24f, "M7,10l5,5 5,-5z")
}
