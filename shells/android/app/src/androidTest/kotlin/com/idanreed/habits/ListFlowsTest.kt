package com.idanreed.habits

import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.test.assertIsOn
import androidx.compose.ui.test.getBoundsInRoot
import androidx.compose.ui.test.junit4.v2.createEmptyComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.unit.dp
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import com.idanreed.habits.shared.ListRowVm
import com.idanreed.habits.shared.SettingKey
import com.idanreed.habits.shared.SettingKind
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/**
 * The list, edit and settings screens through the UI, against the real core:
 * creating both habit types, toggles with short and long presses, the
 * number popup, editing, archiving, drag reorder, sorting, filtering,
 * searching and a setting that survives a relaunch.
 */
@RunWith(AndroidJUnit4::class)
class ListFlowsTest {
    @get:Rule val compose = createEmptyComposeRule()

    private lateinit var scenario: ActivityScenario<MainActivity>

    @Before
    fun launch() {
        resetApp()
        scenario = ActivityScenario.launch(MainActivity::class.java)
        compose.passIntro()
    }

    @After
    fun close() = scenario.close()

    private fun switchOn(key: SettingKey): Boolean =
        vm.settings?.sections?.flatMap { it.items }?.first { it.key == key }?.kind.let { it is SettingKind.Toggle && it.checked }

    private fun habitNames(): List<String> = vm.list.rows.filterIsInstance<ListRowVm.Habit>().map { it.value.name }

    @Test
    fun createsYesNoAndMeasurableHabits() {
        compose.createHabit("Meditate")
        compose.createHabit("Run", numerical = true, unit = "km", target = "5")
        assertEquals(listOf("Meditate", "Run"), habitNames())
        val run = vm.list.rows.filterIsInstance<ListRowVm.Habit>().first { it.value.name == "Run" }.value
        assertTrue(run.isNumerical)
        compose.awaitCell("Run", 0, "0 km")
    }

    @Test
    fun opensTheHabitScreenAndComesBack() {
        compose.createHabit("Meditate")
        compose.tapHabit("Meditate")
        // :charts' ShowHabitScreen, with its parity tags.
        compose.awaitTag("detail.scroll")
        compose.awaitTag("card.subtitle")
        scenario.onActivity { it.onBackPressedDispatcher.onBackPressed() }
        compose.awaitTag("habit:Meditate")
    }

    @Test
    fun longPressTogglesAndShortPressOpensThePopup() {
        compose.createHabit("Meditate")
        // Default: a long press toggles (upstream CheckmarkButtonView).
        compose.longPress("cell:Meditate:0")
        compose.awaitCell("Meditate", 0, "check")
        // A short press opens the checkmark popup: "No" and some notes.
        compose.tap("cell:Meditate:1")
        compose.type("popup-notes", "Too tired")
        compose.tap("popup-no")
        compose.awaitCell("Meditate", 1, "times, notes")

        // "Toggle with short press": now a tap toggles and a long press opens the popup.
        compose.tap("overflow")
        compose.tap("menu:settings")
        compose.tapSetting("SHORTTOGGLE")
        compose.awaitCondition { switchOn(SettingKey.SHORTTOGGLE) }
        compose.tap("settings-back")
        compose.tap("cell:Meditate:2")
        compose.awaitCell("Meditate", 2, "check")
        compose.longPress("cell:Meditate:2")
        compose.tap("popup-yes")
        compose.awaitCell("Meditate", 2, "check")
    }

    @Test
    fun entersANumber() {
        compose.createHabit("Run", numerical = true, unit = "km", target = "5")
        compose.tap("cell:Run:0")
        compose.type("number-value", "12.5")
        compose.tap("number-save")
        compose.awaitCell("Run", 0, "12.5 km")
    }

    @Test
    fun editsAndArchivesThroughTheSelection() {
        compose.createHabit("Meditate")
        compose.createHabit("Read")
        // Long press selects; edit the selected habit.
        compose.longPressHabit("Meditate")
        compose.tap("sel:edit")
        compose.type("name", "Meditate daily")
        compose.tap("save")
        compose.awaitTag("habit:Meditate daily")
        // Archive "Read": hidden while "hide archived" is on (the default).
        compose.longPressHabit("Read")
        compose.tap("sel:overflow")
        compose.tap("sel:archive")
        compose.awaitNoTag("habit:Read")
        // Show archived: it's back, archived.
        compose.tap("filter")
        compose.tap("menu:hide-archived")
        compose.awaitTag("habit:Read")
    }

    @Test
    fun dragsToReorder() {
        compose.createHabit("First")
        compose.createHabit("Second")
        compose.createHabit("Third")
        assertEquals(listOf("First", "Second", "Third"), habitNames())
        val row = compose.onNodeWithTag("habit:Third").getBoundsInRoot()
        val rowHeight = (row.bottom - row.top).value + 3f
        compose.onNodeWithTag("habit:Third").performTouchInput {
            down(Offset(width * 0.15f, centerY))
            advanceEventTime(viewConfiguration.longPressTimeoutMillis + 200)
            // Two rows up, in small steps.
            val step = -(rowHeight * 2.2f).dp.toPx() / 20
            repeat(20) {
                moveBy(Offset(0f, step))
                advanceEventTime(16)
            }
            up()
        }
        compose.awaitCondition { habitNames() == listOf("Third", "First", "Second") }
    }

    @Test
    fun sortsFiltersAndSearches() {
        compose.createHabit("Zeta")
        compose.createHabit("Alpha")
        compose.createHabit("Mu")
        // Sort by name (upstream: picking it again reverses it).
        compose.tap("filter")
        compose.tap("menu:sort")
        compose.tap("sort:byname")
        compose.awaitCondition { habitNames() == listOf("Alpha", "Mu", "Zeta") }
        compose.tap("filter")
        compose.tap("menu:sort")
        compose.tap("sort:byname")
        compose.awaitCondition { habitNames() == listOf("Zeta", "Mu", "Alpha") }
        // Hide completed: done today, gone.
        compose.longPress("cell:Mu:0")
        compose.awaitCell("Mu", 0, "check")
        compose.tap("filter")
        compose.tap("menu:hide-completed")
        compose.awaitNoTag("habit:Mu")
        compose.tap("filter")
        compose.tap("menu:hide-completed")
        compose.awaitTag("habit:Mu")
        // Search.
        compose.tap("filter")
        compose.tap("menu:search")
        compose.type("search-field", "alp")
        compose.awaitNoTag("habit:Zeta")
        compose.awaitTag("habit:Alpha")
        compose.tap("search-close")
        compose.awaitTag("habit:Zeta")
    }

    @Test
    fun aSettingSurvivesARelaunch() {
        compose.createHabit("Meditate")
        compose.tap("overflow")
        compose.tap("menu:settings")
        compose.tapSetting("REVERSEDAYS")
        compose.awaitCondition { vm.list.reverseDays }
        compose.onNodeWithTag("switch:REVERSEDAYS").assertIsOn()
        compose.tap("settings-back")
        scenario.close()

        onMain { app.restartCore() }
        scenario = ActivityScenario.launch(MainActivity::class.java)
        compose.awaitTag("habit:Meditate")
        assertTrue(vm.list.reverseDays)
        // Today is now the rightmost button.
        val today = compose.onNodeWithTag("cell:Meditate:0").getBoundsInRoot()
        val yesterday = compose.onNodeWithTag("cell:Meditate:1").getBoundsInRoot()
        assertTrue(today.left > yesterday.left)
    }
}
