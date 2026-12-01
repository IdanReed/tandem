package com.idanreed.habits

import android.app.Activity
import android.app.Instrumentation
import android.content.Intent
import androidx.compose.ui.test.junit4.v2.createEmptyComposeRule
import androidx.core.content.FileProvider
import androidx.test.core.app.ActivityScenario
import androidx.test.espresso.intent.Intents
import androidx.test.espresso.intent.Intents.intended
import androidx.test.espresso.intent.Intents.intending
import androidx.test.espresso.intent.matcher.IntentMatchers.hasAction
import androidx.test.espresso.intent.matcher.IntentMatchers.hasExtraWithKey
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import java.io.File
import org.hamcrest.Matchers.allOf
import org.junit.After
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/**
 * Settings → Export full backup writes a Loop `.db` and offers it to other
 * apps (the share sheet, stubbed here); Import data takes a document from the
 * system picker (SAF, stubbed with upstream's `loop.db` fixture, which the
 * build copies into the test APK's assets) and merges its habits.
 */
@RunWith(AndroidJUnit4::class)
class ImportExportTest {
    @get:Rule val compose = createEmptyComposeRule()

    private lateinit var scenario: ActivityScenario<MainActivity>

    @Before
    fun launch() {
        resetApp()
        Intents.init()
        scenario = ActivityScenario.launch(MainActivity::class.java)
        compose.passIntro()
    }

    @After
    fun close() {
        scenario.close()
        Intents.release()
    }

    @Test
    fun exportsALoopBackup() {
        intending(hasAction(Intent.ACTION_CHOOSER)).respondWith(Instrumentation.ActivityResult(Activity.RESULT_OK, null))
        compose.createHabit("Meditate")
        compose.tap("overflow")
        compose.tap("menu:settings")
        val before = app.effects.platform.lastShared.value
        compose.tapSetting("EXPORTDB")
        compose.awaitCondition { app.effects.platform.lastShared.value.let { it != null && it != before } }
        val file = File(app.effects.platform.lastShared.value!!)
        assertTrue("$file", file.name.startsWith("Loop Habits Backup ") && file.name.endsWith(".db"))
        assertTrue("$file under files/Backups", file.parentFile!!.name == "Backups" && file.isFile)
        // A SQLite database (upstream's backup format).
        assertArrayEquals("SQLite format 3\u0000".toByteArray(), file.readBytes().copyOf(16))
        intended(allOf(hasAction(Intent.ACTION_CHOOSER), hasExtraWithKey(Intent.EXTRA_INTENT)))
    }

    @Test
    fun importsAnUpstreamBackup() {
        // The picked document: upstream's loop.db fixture, served by our FileProvider.
        val copy = File(targetContext.filesDir, "Backups/picked-loop.db")
        copy.parentFile!!.mkdirs()
        InstrumentationRegistry.getInstrumentation().context.assets.open("loop.db").use { input ->
            copy.outputStream().use { input.copyTo(it) }
        }
        val uri = FileProvider.getUriForFile(targetContext, "${targetContext.packageName}.fileprovider", copy)
        intending(hasAction(Intent.ACTION_OPEN_DOCUMENT))
            .respondWith(Instrumentation.ActivityResult(Activity.RESULT_OK, Intent().setData(uri).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)))

        compose.tap("overflow")
        compose.tap("menu:settings")
        compose.tapSetting("IMPORTDATA")
        intended(hasAction(Intent.ACTION_OPEN_DOCUMENT))
        compose.tap("settings-back")
        compose.awaitTag("habit:brush teeth")
        compose.awaitTag("habit:Wake up early")
        compose.awaitTag("habit:Sleep early")
    }
}
