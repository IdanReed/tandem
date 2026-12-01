package com.idanreed.habits.charts

import android.content.Context
import android.graphics.Typeface
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import com.idanreed.habits.shared.Glyph

/**
 * FontAwesome 4 (`res/font/fontawesome.ttf`, upstream's
 * `assets/fontawesome-webfont.ttf`, SIL OFL 1.1), which upstream draws its
 * check marks and card icons with.
 */
object FontAwesome {
    /** `res/values/fontawesome.xml`. */
    const val CHECK = ""
    const val TIMES = ""
    const val SKIPPED = ""
    const val QUESTION = ""
    const val ARROW_CIRCLE_UP = ""
    const val ARROW_CIRCLE_DOWN = ""
    const val CALENDAR = ""
    const val BELL_O = ""
    const val TAG = ""

    val family: FontFamily = FontFamily(Font(R.font.fontawesome))

    @Volatile private var typeface: Typeface? = null

    fun typeface(context: Context): Typeface =
        typeface ?: context.resources.getFont(R.font.fontawesome).also { typeface = it }
}

/** The FontAwesome character upstream draws for a core [Glyph]. */
val Glyph.text: String
    get() =
        when (this) {
            Glyph.CHECK -> FontAwesome.CHECK
            Glyph.TIMES -> FontAwesome.TIMES
            Glyph.SKIPPED -> FontAwesome.SKIPPED
            Glyph.QUESTION -> FontAwesome.QUESTION
            Glyph.ARROWCIRCLEUP -> FontAwesome.ARROW_CIRCLE_UP
            Glyph.ARROWCIRCLEDOWN -> FontAwesome.ARROW_CIRCLE_DOWN
        }
