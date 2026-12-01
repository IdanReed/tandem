package com.idanreed.habits

import androidx.compose.ui.test.junit4.v2.createEmptyComposeRule
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/**
 * End to end on a device: Compose → Kotlin bridge → BoltFFI/JNI → Crux core
 * → EffectRouter → Rust `DeviceStore` (SQLite), and back. A habit created in
 * the UI is still listed after a configuration change and after a relaunch,
 * where a new Rust core can only have it from the database.
 *
 * The core is application-scoped (one per process), so a "relaunch" closes
 * it (flushing its writes) and starts a new one on the same file, as a new
 * process would.
 */
@RunWith(AndroidJUnit4::class)
class PersistenceTest {
    @get:Rule val compose = createEmptyComposeRule()

    @Before
    fun freshDatabase() = resetApp()

    @Test
    fun createdHabitSurvivesRecreationAndRelaunch() {
        ActivityScenario.launch(MainActivity::class.java).use { scenario ->
            // First run: the intro, then the empty list.
            compose.tap("intro-done")
            compose.awaitTag("empty")

            compose.createHabit("Meditate")

            // Configuration change: same Rust core, re-rendered.
            scenario.recreate()
            compose.awaitTag("habit:Meditate")
        }

        // A new core whose only source for the habit (and for "not the
        // first run") is the SQLite file.
        onMain { app.restartCore() }
        ActivityScenario.launch(MainActivity::class.java).use {
            compose.awaitTag("habit:Meditate")
            compose.createHabit("Read")
        }

        onMain { app.restartCore() }
        ActivityScenario.launch(MainActivity::class.java).use {
            compose.awaitTag("habit:Meditate")
            compose.awaitTag("habit:Read")
        }
    }
}
