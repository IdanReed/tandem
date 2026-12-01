package com.idanreed.habits.widgets

import android.view.View
import android.view.ViewGroup
import android.widget.BaseAdapter
import android.widget.FrameLayout
import android.widget.StackView
import androidx.activity.ComponentActivity
import androidx.compose.ui.unit.DpSize
import androidx.compose.ui.unit.dp
import androidx.glance.appwidget.ExperimentalGlanceRemoteViewsApi
import androidx.glance.appwidget.GlanceRemoteViews
import com.github.takahirom.roborazzi.captureRoboImage
import com.idanreed.habits.shared.WidgetViewModel
import com.idanreed.habits.testing.Fixtures
import com.idanreed.habits.testing.Screenshots
import kotlin.math.roundToInt
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertNull
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.ParameterizedRobolectricTestRunner
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/**
 * Every `widget__*` view model fixture, through the real Glance pipeline:
 * the widget's composition → `RemoteViews` (`GlanceRemoteViews`) → inflated
 * by `RemoteViews.apply` as a launcher would, on a wallpaper-coloured host,
 * at a typical launcher size for its type.
 */
@OptIn(ExperimentalGlanceRemoteViewsApi::class)
@RunWith(ParameterizedRobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [36], qualifiers = "w411dp-h891dp-420dpi")
class WidgetScreenshotTest(private val name: String) {
    @Test
    fun render() = renderWidget(name, Fixtures.load<WidgetViewModel>(name), sizeOf(name))

    companion object {
        /** Launcher sizes like upstream's screenshot: 1×1 checkmark, 2×2 streaks, 3×2 graphs, 5×2 history. */
        fun sizeOf(name: String): DpSize =
            when {
                name.startsWith("widget__checkmark") -> DpSize(72.dp, 90.dp)
                name.startsWith("widget__history") -> DpSize(370.dp, 180.dp)
                name.startsWith("widget__streaks") -> DpSize(145.dp, 180.dp)
                name.startsWith("widget__error") -> DpSize(145.dp, 90.dp)
                else -> DpSize(220.dp, 180.dp)
            }

        @JvmStatic
        @ParameterizedRobolectricTestRunner.Parameters(name = "{0}")
        fun fixtures(): List<Array<Any>> =
            Fixtures.names("widget__").filterNot { it.startsWith("widget__picker") }.map { arrayOf(it) }
    }
}

/** A checkmark widget whose name wraps: two balanced lines, as `widget_checkmark.xml`. */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [36], qualifiers = "w411dp-h891dp-420dpi")
class CheckmarkLabelScreenshotTest {
    @Test
    fun long_names_wrap_to_two_lines() {
        val single = Fixtures.load<WidgetViewModel>("widget__checkmark__yes_no_checked") as WidgetViewModel.Single
        val view = WidgetViewModel.Single(single.value.copy(title = "Wake up early"))
        renderWidget("widget__checkmark__yes_no_checked__long_name", view, DpSize(72.dp, 90.dp))
    }
}

/**
 * Composes `view` as widget [WIDGET_ID] at `size`, applies the `RemoteViews`
 * on a wallpaper-coloured host, and compares it with the golden `golden`.
 */
@OptIn(ExperimentalGlanceRemoteViewsApi::class)
internal fun renderWidget(golden: String, view: WidgetViewModel, size: DpSize) {
    val activity = Robolectric.buildActivity(ComponentActivity::class.java).setup().get()
    val result = runBlocking { GlanceRemoteViews().compose(activity, size) { WidgetBody(WIDGET_ID, view) } }
    val density = activity.resources.displayMetrics.density
    val margin = (8 * density).roundToInt()
    val host = FrameLayout(activity).apply { setBackgroundColor(WALLPAPER) }
    val widget = result.remoteViews.apply(activity, host)
    host.addView(
        widget,
        FrameLayout.LayoutParams(widthPx(size, density), heightPx(size, density))
            .apply { setMargins(margin, margin, margin, margin) },
    )
    if (view is WidgetViewModel.Stack) {
        // Robolectric doesn't run RemoteViews' in-memory collection adapter
        // (the launcher does), so hand the StackView the same item views.
        val items = stackItems(activity, WIDGET_ID, view.value, widthPx(size, density), heightPx(size, density))
        val stack = widget.findViewById<StackView>(R.id.widgets_stack)
        assertNull(stack.adapter)
        stack.adapter =
            object : BaseAdapter() {
                override fun getCount() = items.size

                override fun getItem(position: Int) = position

                override fun getItemId(position: Int) = position.toLong()

                override fun getView(position: Int, convertView: View?, parent: ViewGroup): View =
                    items[position].apply(activity, parent)
            }
    }
    activity.setContentView(host, FrameLayout.LayoutParams(FrameLayout.LayoutParams.WRAP_CONTENT, FrameLayout.LayoutParams.WRAP_CONTENT))
    host.measure(View.MeasureSpec.UNSPECIFIED, View.MeasureSpec.UNSPECIFIED)
    host.layout(0, 0, host.measuredWidth, host.measuredHeight)
    host.captureRoboImage(Screenshots.path(golden), Screenshots.options)
}

internal const val WIDGET_ID = 42

private fun widthPx(size: DpSize, density: Float) = (size.width.value * density).roundToInt()

private fun heightPx(size: DpSize, density: Float) = (size.height.value * density).roundToInt()

/** A blue-grey home screen, so translucent cards show. */
private const val WALLPAPER = 0xFF37474F.toInt()
