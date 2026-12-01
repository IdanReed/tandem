package com.idanreed.habits.widgets

import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.test.onNodeWithTag
import com.github.takahirom.roborazzi.captureRoboImage
import com.idanreed.habits.shared.ThemeVm
import com.idanreed.habits.shared.WidgetPickerViewModel
import com.idanreed.habits.testing.Fixtures
import com.idanreed.habits.testing.Screenshots
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.ParameterizedRobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** The `widget__picker__*` fixtures: the configuration dialog's habit list. */
@RunWith(ParameterizedRobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [36], qualifiers = "w411dp-h891dp-420dpi")
class WidgetPickerScreenshotTest(private val name: String) {
    @get:Rule val compose = createComposeRule()

    @Test
    fun render() {
        val picker = Fixtures.load<WidgetPickerViewModel>(name)
        compose.setContent { WidgetPickerScreen(picker, ThemeVm(dark = false, pureBlack = false)) {} }
        compose.onNodeWithTag("widget-picker").captureRoboImage(Screenshots.path(name), Screenshots.options)
    }

    companion object {
        @JvmStatic
        @ParameterizedRobolectricTestRunner.Parameters(name = "{0}")
        fun fixtures(): List<Array<Any>> = Fixtures.names("widget__picker").map { arrayOf(it) }
    }
}
