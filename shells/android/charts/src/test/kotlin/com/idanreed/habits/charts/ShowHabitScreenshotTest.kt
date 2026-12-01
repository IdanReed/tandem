package com.idanreed.habits.charts

import androidx.compose.foundation.layout.Box
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onRoot
import com.github.takahirom.roborazzi.captureRoboImage
import com.idanreed.habits.shared.HistoryEditorViewModel
import com.idanreed.habits.shared.ShowHabitViewModel
import com.idanreed.habits.shared.ThemeVm
import com.idanreed.habits.testing.Fixtures
import com.idanreed.habits.testing.Screenshots
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.ParameterizedRobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/**
 * Every `show__*` fixture, as the habit screen (or the history editor) at
 * the emulator's 411dp × 420dpi, tall enough to show every card.
 */
@RunWith(ParameterizedRobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [36], qualifiers = "w411dp-h1720dp-420dpi")
class ShowHabitScreenshotTest(private val name: String) {
    @get:Rule val compose = createComposeRule()

    @Test
    fun render() {
        if (name.startsWith("show__history_editor")) {
            val vm = Fixtures.load<HistoryEditorViewModel>(name)
            compose.setContent {
                Box(Modifier.testTag("editor")) { HistoryEditorContent(vm, onEvent = {}) }
            }
            compose.onNodeWithTag("editor").captureRoboImage(Screenshots.path(name), Screenshots.options)
        } else {
            val vm = Fixtures.load<ShowHabitViewModel>(name)
            compose.setContent { ShowHabitScreen(vm, onEvent = {}) }
            compose.onRoot().captureRoboImage(Screenshots.path(name), Screenshots.options)
        }
    }

    companion object {
        @JvmStatic
        @ParameterizedRobolectricTestRunner.Parameters(name = "{0}")
        fun fixtures(): List<Array<Any>> = Fixtures.names("show__").map { arrayOf(it) }
    }
}

/** The habit screen in the dark and pure-black themes. */
@RunWith(ParameterizedRobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [36], qualifiers = "w411dp-h1720dp-420dpi")
class ShowHabitThemeScreenshotTest(private val name: String, private val theme: String) {
    @get:Rule val compose = createComposeRule()

    @Test
    fun render() {
        val vm = Fixtures.load<ShowHabitViewModel>(name)
        val themeVm = ThemeVm(dark = true, pureBlack = theme == "pure_black")
        compose.setContent { ShowHabitScreen(vm, onEvent = {}, theme = themeVm) }
        compose.onRoot().captureRoboImage(Screenshots.path("${name}__$theme"), Screenshots.options)
    }

    companion object {
        @JvmStatic
        @ParameterizedRobolectricTestRunner.Parameters(name = "{0}__{1}")
        fun cases(): List<Array<Any>> =
            listOf(
                arrayOf("show__yes_no_daily", "dark"),
                arrayOf("show__numerical_at_least_weekly", "dark"),
                arrayOf("show__yes_no_daily", "pure_black"),
            )
    }
}
