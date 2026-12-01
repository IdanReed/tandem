package com.idanreed.habits

import androidx.compose.ui.test.assertTextEquals
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.v2.createEmptyComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import com.idanreed.habits.core.Core
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/**
 * The S2 walking skeleton end to end: Compose → Kotlin bridge → BoltFFI/JNI →
 * Crux core → EffectRouter → Rust SQLite store, and back.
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
    fun countSurvivesRecreationAndRelaunch() {
        ActivityScenario.launch(MainActivity::class.java).use { scenario ->
            awaitCount("0")
            compose.onNodeWithTag("increment").performClick()
            compose.onNodeWithTag("increment").performClick()
            awaitCount("2")

            // Configuration change: same Rust core, re-rendered.
            scenario.recreate()
            awaitCount("2")
        }

        // The activity finished, so its ViewModel was cleared and the Rust
        // core closed. A new launch builds a new core whose only source for
        // the count is the SQLite file.
        ActivityScenario.launch(MainActivity::class.java).use {
            awaitCount("2")
            compose.onNodeWithTag("decrement").performClick()
            awaitCount("1")
            compose.onNodeWithTag("reset").performClick()
            awaitCount("0")
        }

        ActivityScenario.launch(MainActivity::class.java).use { awaitCount("0") }
    }

    private fun awaitCount(expected: String) {
        compose.waitUntil(timeoutMillis = 15_000) {
            compose
                .onAllNodes(hasTestTag("count") and hasText(expected))
                .fetchSemanticsNodes()
                .isNotEmpty()
        }
        compose.onNodeWithTag("count").assertTextEquals(expected)
    }
}
