package com.idanreed.habits

import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.junit4.v2.createEmptyComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTextInput
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import com.idanreed.habits.core.Core
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/**
 * End to end on a device: Compose → Kotlin bridge → BoltFFI/JNI → Crux core
 * → EffectRouter → Rust `DeviceStore` (SQLite), and back. A habit created in
 * the UI is still listed after a configuration change and after a relaunch,
 * where a new Rust core can only have it from the database.
 */
@RunWith(AndroidJUnit4::class)
class PersistenceTest {
    @get:Rule val compose = createEmptyComposeRule()

    @Before
    fun freshDatabase() {
        val context = InstrumentationRegistry.getInstrumentation().targetContext
        context.deleteDatabase(Core.DB_NAME) // also removes -wal / -shm
    }

    @Test
    fun createdHabitSurvivesRecreationAndRelaunch() {
        ActivityScenario.launch(MainActivity::class.java).use { scenario ->
            // First run: the intro, then the empty list.
            awaitTag("intro-done")
            compose.onNodeWithTag("intro-done").performClick()
            awaitTag("empty")

            compose.onNodeWithTag("add").performClick()
            awaitTag("type-yes-no")
            compose.onNodeWithTag("type-yes-no").performClick()
            awaitTag("name")
            compose.onNodeWithTag("name").performTextInput("Meditate")
            compose.onNodeWithTag("save").performClick()
            awaitTag("habit:Meditate")

            // Configuration change: same Rust core, re-rendered.
            scenario.recreate()
            awaitTag("habit:Meditate")
        }

        // The activity finished, so its ViewModel was cleared and the Rust
        // core closed. A new launch builds a new core whose only source for
        // the habit (and for "not the first run") is the SQLite file.
        ActivityScenario.launch(MainActivity::class.java).use {
            awaitTag("habit:Meditate")
            compose.onNodeWithTag("add").performClick()
            awaitTag("type-yes-no")
            compose.onNodeWithTag("type-yes-no").performClick()
            awaitTag("name")
            compose.onNodeWithTag("name").performTextInput("Read")
            compose.onNodeWithTag("save").performClick()
            awaitTag("habit:Read")
        }

        ActivityScenario.launch(MainActivity::class.java).use {
            awaitTag("habit:Meditate")
            awaitTag("habit:Read")
        }
    }

    private fun awaitTag(tag: String) {
        compose.waitUntil(timeoutMillis = 15_000) {
            compose.onAllNodes(hasTestTag(tag)).fetchSemanticsNodes().isNotEmpty()
        }
    }
}
