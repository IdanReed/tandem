package com.idanreed.habits

import android.app.Activity
import android.app.Instrumentation
import android.content.Intent
import android.os.ParcelFileDescriptor
import android.provider.DocumentsContract
import androidx.compose.ui.test.junit4.v2.createEmptyComposeRule
import androidx.documentfile.provider.DocumentFile
import androidx.test.core.app.ActivityScenario
import androidx.test.espresso.intent.Intents
import androidx.test.espresso.intent.Intents.intending
import androidx.test.espresso.intent.matcher.IntentMatchers.hasAction
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.uiautomator.By
import androidx.test.uiautomator.UiDevice
import androidx.test.uiautomator.Until
import com.idanreed.habits.shared.AppEvent
import com.idanreed.habits.shared.Event
import com.idanreed.habits.shared.SettingKey
import java.io.File
import java.util.regex.Pattern
import org.junit.After
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/**
 * Settings → "Select public backup folder" through the system's folder picker
 * (`ACTION_OPEN_DOCUMENT_TREE`, DocumentsUI driven with UI Automator), then
 * upstream's `AutoBackup.runInPublicDir` and `BackupTest.shouldExportBackupToPublicFolder`:
 * backups are written there through `DocumentFile`, the newest five are kept,
 * and "Export full backup" lands there too.
 */
@RunWith(AndroidJUnit4::class)
class BackupFolderTest {
    @get:Rule val compose = createEmptyComposeRule()

    private val device = UiDevice.getInstance(InstrumentationRegistry.getInstrumentation())
    private val name = "TandemBackupTest"
    private val path = "/sdcard/Download/$name"
    private val documentId = "primary:Download/$name"
    private val authority = "com.android.externalstorage.documents"
    private val tree = DocumentsContract.buildTreeDocumentUri(authority, documentId)
    private var scenario: ActivityScenario<MainActivity>? = null

    /** Runs [script] in the device's shell (as the shell user, which owns /sdcard). */
    private fun sh(script: String): String {
        val (out, input) = InstrumentationRegistry.getInstrumentation().uiAutomation.executeShellCommandRw("sh")
        ParcelFileDescriptor.AutoCloseOutputStream(input).use { it.write(script.toByteArray()) }
        return ParcelFileDescriptor.AutoCloseInputStream(out).use { it.readBytes().decodeToString() }
    }

    private fun releaseGrants() {
        val resolver = targetContext.contentResolver
        val flags = Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_GRANT_WRITE_URI_PERMISSION
        for (grant in resolver.persistedUriPermissions) resolver.releasePersistableUriPermission(grant.uri, flags)
    }

    @Before
    fun launch() {
        sh("rm -rf '$path'; mkdir -p '$path'\n")
        releaseGrants()
        resetApp()
        onMain { app.effects.platform.testInitialFolder = DocumentsContract.buildDocumentUri(authority, documentId) }
        Intents.init()
        scenario = ActivityScenario.launch(MainActivity::class.java)
        compose.passIntro()
    }

    @After
    fun close() {
        scenario?.close()
        Intents.release()
        onMain { app.effects.platform.testInitialFolder = null }
        releaseGrants()
        sh("rm -rf '$path'\n")
    }

    /** A DocumentsUI button, by its label. */
    private fun clickSystem(label: String) {
        val button = device.wait(Until.findObject(By.text(Pattern.compile("(?i)$label"))), TIMEOUT)
        assertNotNull("the folder picker's \"$label\" button", button)
        button.click()
    }

    private fun backups(): List<String> =
        DocumentFile.fromTreeUri(targetContext, tree)!!.listFiles().mapNotNull { it.name }.sorted()

    private fun summary(): String? =
        vm.settings?.sections?.flatMap { it.items }?.firstOrNull { it.key == SettingKey.PUBLICBACKUPFOLDER }?.summary

    @Test
    fun backupsGoToThePickedFolder() {
        intending(hasAction(Intent.ACTION_CHOOSER)).respondWith(Instrumentation.ActivityResult(Activity.RESULT_OK, null))
        compose.createHabit("Meditate")
        compose.tap("overflow")
        compose.tap("menu:settings")
        assertEquals("No folder selected", summary())

        compose.tapSetting("PUBLICBACKUPFOLDER")
        clickSystem("use this folder")
        clickSystem("allow")
        compose.awaitCondition(30_000) { summary() == "/storage/emulated/0/Download/$name" }
        val grant = targetContext.contentResolver.persistedUriPermissions.single()
        assertEquals(tree, grant.uri)
        assertTrue("read and write, kept across restarts", grant.isReadPermission && grant.isWritePermission)

        // Coming back from the picker may already have run a backup. Let it
        // finish, then start from seven old backups and an unrelated file.
        Thread.sleep(3_000)
        val seed =
            (1..7).joinToString("") { d ->
                "touch -t \"\$(date -d @\$((\$(date +%s) - $d * 86400 - 60)) +%Y%m%d%H%M.%S)\" " +
                    "'$path/Loop Habits Backup old-$d.db'\n"
            }
        sh("rm -f '$path'/*; echo keep > '$path/notes.txt'\n$seed")
        assertEquals(8, backups().size)

        // A resume (upstream onResume → AutoBackup.run): the two oldest go
        // and today's backup is written; notes.txt is left alone.
        app.core.update(Event.App(AppEvent.Foreground))
        compose.awaitCondition { backups().size == 7 && backups().none { it.endsWith("old-6.db") } }
        val names = backups()
        assertEquals(
            listOf(
                "Loop Habits Backup old-1.db",
                "Loop Habits Backup old-2.db",
                "Loop Habits Backup old-3.db",
                "Loop Habits Backup old-4.db",
                "Loop Habits Backup old-5.db",
                "notes.txt",
            ),
            names.filter { it.contains("old-") || it == "notes.txt" },
        )
        val today = names.single { it.startsWith("Loop Habits Backup ") && !it.contains("old-") }
        val written = DocumentFile.fromTreeUri(targetContext, tree)!!.findFile(today)!!
        val header = targetContext.contentResolver.openInputStream(written.uri)!!.use { it.readBytes().copyOf(16) }
        assertArrayEquals("SQLite format 3\u0000".toByteArray(), header)

        // "Export full backup" writes there too and shares the copy.
        val before = app.effects.platform.lastShared.value
        compose.tapSetting("EXPORTDB")
        compose.awaitCondition { app.effects.platform.lastShared.value.let { it != null && it != before } }
        val shared = File(app.effects.platform.lastShared.value!!)
        assertEquals(File(targetContext.cacheDir, "Backups"), shared.parentFile)
        assertTrue("${shared.name} in the folder", shared.name in backups())
    }
}
