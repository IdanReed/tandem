package com.idanreed.habits

import android.net.Uri
import com.idanreed.habits.platform.BackupFolders
import org.junit.Assert.assertEquals
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/**
 * The public backup folder's summary: upstream `SettingsFragment.fullPathFor`
 * of the picked tree URI.
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [36], application = android.app.Application::class)
class BackupFolderLabelTest {
    private val storage = "/storage/emulated/0"

    private fun label(uri: String) = BackupFolders.label(Uri.parse(uri), storage)

    @Test
    fun aFolderOnInternalStorageIsItsPath() {
        assertEquals(
            "/storage/emulated/0/Download/Backups",
            label("content://com.android.externalstorage.documents/tree/primary%3ADownload%2FBackups"),
        )
    }

    @Test
    fun theRootOfAVolume() {
        assertEquals("/storage/emulated/0", label("content://com.android.externalstorage.documents/tree/primary%3A"))
        assertEquals("/storage/1A2B-3C4D", label("content://com.android.externalstorage.documents/tree/1A2B-3C4D%3A"))
    }

    @Test
    fun aFolderOnAnSdCard() {
        assertEquals(
            "/storage/1A2B-3C4D/Backups",
            label("content://com.android.externalstorage.documents/tree/1A2B-3C4D%3ABackups"),
        )
    }

    @Test
    fun aFileUriIsItsPath() {
        assertEquals("/sdcard/Download", label("file:///sdcard/Download"))
    }
}
