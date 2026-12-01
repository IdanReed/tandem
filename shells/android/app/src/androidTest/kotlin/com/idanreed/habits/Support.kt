package com.idanreed.habits

import android.content.Context
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.semantics.SemanticsNode
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.SemanticsNodeInteraction
import androidx.compose.ui.test.hasContentDescription
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.junit4.ComposeTestRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTextReplacement
import androidx.compose.ui.test.click
import androidx.compose.ui.test.longClick
import androidx.compose.ui.test.performScrollToNode
import androidx.compose.ui.test.performTouchInput
import androidx.test.platform.app.InstrumentationRegistry
import com.idanreed.habits.shared.ListRowVm
import com.idanreed.habits.shared.ViewModel

/** The app under test and its single core. */
val app: HabitsApp
    get() = InstrumentationRegistry.getInstrumentation().targetContext.applicationContext as HabitsApp

val targetContext: Context
    get() = InstrumentationRegistry.getInstrumentation().targetContext

fun onMain(block: () -> Unit) = InstrumentationRegistry.getInstrumentation().runOnMainSync(block)

/**
 * A fresh install: a new Rust core on an empty database (preferences live
 * there too, so the intro shows again), no session, no alarms.
 */
fun resetApp() {
    onMain {
        app.restartCore(deleteDatabase = true)
        targetContext.getSharedPreferences("auth_session", Context.MODE_PRIVATE).edit().clear().commit()
    }
}

val vm: ViewModel get() = app.core.view.value

fun uuidOf(name: String): String =
    vm.list.rows.filterIsInstance<ListRowVm.Habit>().first { it.value.name == name }.value.uuid

const val TIMEOUT = 15_000L

/**
 * The nodes matching [matcher], or null while no Compose activity is resumed
 * (another activity, such as the sign-in browser, is on top).
 */
fun ComposeTestRule.nodes(matcher: SemanticsMatcher): List<SemanticsNode>? =
    try {
        onAllNodes(matcher).fetchSemanticsNodes()
    } catch (e: IllegalStateException) {
        null
    }

fun ComposeTestRule.awaitTag(tag: String, timeout: Long = TIMEOUT) {
    waitUntil(timeout) { nodes(hasTestTag(tag))?.isNotEmpty() == true }
}

fun ComposeTestRule.awaitNoTag(tag: String, timeout: Long = TIMEOUT) {
    waitUntil(timeout) { nodes(hasTestTag(tag))?.isEmpty() == true }
}

fun ComposeTestRule.awaitCondition(timeout: Long = TIMEOUT, condition: () -> Boolean) = waitUntil(timeout, condition)

/** Waits for a node with [tag] and clicks it. */
fun ComposeTestRule.tap(tag: String): SemanticsNodeInteraction {
    awaitTag(tag)
    return onNodeWithTag(tag).performClick()
}

fun ComposeTestRule.longPress(tag: String) {
    awaitTag(tag)
    onNodeWithTag(tag).performTouchInput { longClick() }
}

/** A long press on a habit card's name (its centre is on the buttons). */
fun ComposeTestRule.longPressHabit(name: String) {
    awaitTag("habit:$name")
    onNodeWithTag("habit:$name").performTouchInput { longClick(Offset(width * 0.15f, centerY)) }
}

/** A tap on a habit card's name (its centre is on the buttons). */
fun ComposeTestRule.tapHabit(name: String) {
    awaitTag("habit:$name")
    onNodeWithTag("habit:$name").performTouchInput { click(Offset(width * 0.15f, centerY)) }
}

/** Settings rows are in a lazy list: scroll to the row, then tap it. */
fun ComposeTestRule.tapSetting(key: String) {
    awaitTag("settings-list")
    onNodeWithTag("settings-list").performScrollToNode(hasTestTag("setting:$key"))
    tap("setting:$key")
}

fun ComposeTestRule.type(tag: String, text: String) {
    awaitTag(tag)
    onNodeWithTag(tag).performTextReplacement(text)
}

/** The cell of [habit] for [daysAgo] (0 = today) shows [description] ("check", "12.5 km", …). */
fun ComposeTestRule.awaitCell(habit: String, daysAgo: Int, description: String) {
    val tag = "cell:$habit:$daysAgo"
    waitUntil(TIMEOUT) {
        nodes(hasTestTag(tag) and hasContentDescription(description, substring = false))?.isNotEmpty() == true
    }
}

/** First run: the intro, then the list. */
fun ComposeTestRule.passIntro() {
    tap("intro-done")
    awaitTag("add")
}

/** Creates a habit through the UI: + → type → the form → Save. */
fun ComposeTestRule.createHabit(name: String, numerical: Boolean = false, unit: String = "", target: String = "") {
    tap("add")
    tap(if (numerical) "type-measurable" else "type-yes-no")
    type("name", name)
    if (numerical) {
        type("unit", unit)
        type("target", target)
    }
    tap("save")
    awaitTag("habit:$name")
}
