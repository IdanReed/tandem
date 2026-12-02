package com.idanreed.habits.platform

import android.app.PendingIntent
import android.content.ClipData
import android.content.Context
import android.content.Intent
import android.graphics.drawable.Icon
import android.net.Uri
import android.os.Build
import android.provider.Settings
import android.service.chooser.ChooserAction
import android.util.Log
import androidx.core.content.FileProvider
import com.idanreed.habits.BuildConfig
import com.idanreed.habits.R
import com.idanreed.habits.core.UiRequest
import com.idanreed.habits.core.UiRequests
import com.idanreed.habits.notify.NotifyEffects
import com.idanreed.habits.shared.PickedFolder
import com.idanreed.habits.shared.PlatformOperation
import com.idanreed.habits.shared.PlatformResult
import java.io.File
import java.util.concurrent.Executors
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow

/**
 * The core's `Platform` effect. Most operations are fire-and-forget; the
 * public backup folder's four are requests, answered through `resolve`.
 * Anything that needs the foreground activity is queued on [UiRequests]; the
 * file picker's result comes back as `ImportEvent.FilePicked`, the folder
 * picker's through [onFolderPicked] (see [com.idanreed.habits.MainActivity]).
 */
class PlatformEffects(private val context: Context, private val ui: UiRequests) {
    private val folders = BackupFolders(context)

    /** Folder I/O, off the main thread and in arrival order. */
    private val folderIo = Executors.newSingleThreadExecutor { r -> Thread(r, "backup-folder") }

    /** The folder pick waiting for the picker to come back. */
    private var pendingPick: ((ByteArray) -> Unit)? = null

    /**
     * Tests: where the folder picker opens (`DocumentsContract.EXTRA_INITIAL_URI`).
     * Debug builds only.
     */
    @Volatile
    var testInitialFolder: android.net.Uri? = null
        set(value) {
            check(BuildConfig.DEBUG) { "the picker's initial folder is a test hook" }
            field = value
        }

    /** The last file offered to other apps (a test hook). */
    private val _lastShared = MutableStateFlow<String?>(null)
    val lastShared: StateFlow<String?> = _lastShared.asStateFlow()

    /** Every message shown so far, newest last (a test hook: import and export results). */
    private val _messages = MutableStateFlow<List<String>>(emptyList())
    val messages: StateFlow<List<String>> = _messages.asStateFlow()

    fun handle(op: PlatformOperation, resolve: (ByteArray) -> Unit) {
        when (op) {
            is PlatformOperation.PickFile -> ui.send(UiRequest.PickFile(op.mimeTypes))
            is PlatformOperation.ShareFile -> share(op.path, op.mimeType)
            is PlatformOperation.OpenUrl -> ui.send(UiRequest.Start(Intent(Intent.ACTION_VIEW, Uri.parse(op.url))))
            is PlatformOperation.ShowMessage -> {
                _messages.value = _messages.value + op.text
                ui.send(UiRequest.Message(op.text))
            }
            is PlatformOperation.Confetti ->
                // Upstream showConfetti: nothing when the system animator scale is 0.
                if (animatorScale() != 0f) ui.send(UiRequest.Confetti(op.color, op.x, op.y))
            is PlatformOperation.Haptic -> ui.send(UiRequest.Haptic())
            is PlatformOperation.OpenNotificationSettings -> {
                NotifyEffects.createChannel(context)
                ui.send(
                    UiRequest.Start(
                        Intent(Settings.ACTION_CHANNEL_NOTIFICATION_SETTINGS)
                            .putExtra(Settings.EXTRA_APP_PACKAGE, context.packageName)
                            .putExtra(Settings.EXTRA_CHANNEL_ID, NotifyEffects.CHANNEL_ID),
                    ),
                )
            }
            is PlatformOperation.PickFolder -> {
                // A newer pick supersedes one whose picker never came back.
                pendingPick?.invoke(PlatformResult.Picked(null).bincodeSerialize())
                pendingPick = resolve
                ui.send(UiRequest.PickFolder(if (BuildConfig.DEBUG) testInitialFolder else null))
            }
            is PlatformOperation.ListFolder -> io(resolve) { folders.list(op.folder) }
            is PlatformOperation.WriteToFolder ->
                io(resolve) { folders.write(op.folder, op.sourcePath, op.name, op.mimeType) }
            is PlatformOperation.DeleteFromFolder -> io(resolve) { folders.delete(op.folder, op.names) }
        }
    }

    /**
     * The folder picker's result (`ACTION_OPEN_DOCUMENT_TREE`), on the main
     * thread: the tree URI, or null when cancelled or unavailable.
     */
    fun onFolderPicked(uri: android.net.Uri?) {
        val resolve = pendingPick ?: return
        pendingPick = null
        val folder: PickedFolder? =
            uri?.let {
                try {
                    folders.picked(it)
                } catch (e: SecurityException) {
                    Log.w("PlatformEffects", "no lasting access to $it", e)
                    null
                }
            }
        resolve(PlatformResult.Picked(folder).bincodeSerialize())
    }

    private fun io(resolve: (ByteArray) -> Unit, work: () -> PlatformResult) {
        folderIo.execute { resolve(work().bincodeSerialize()) }
    }

    /**
     * Upstream `showSendFileScreen`: the share sheet. On Android 14+ it also
     * offers "Save to device" (SAF create document, [SaveFileActivity]).
     */
    private fun share(path: String, mimeType: String) {
        _lastShared.value = path
        val file = File(path)
        val uri = FileProvider.getUriForFile(context, "${context.packageName}.fileprovider", file)
        val send =
            Intent(Intent.ACTION_SEND)
                .setType(mimeType)
                .putExtra(Intent.EXTRA_STREAM, uri)
                .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
        send.clipData = ClipData.newRawUri(file.name, uri)
        val chooser = Intent.createChooser(send, null)
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE) {
            val save =
                PendingIntent.getActivity(
                    context,
                    0,
                    SaveFileActivity.intent(context, path, mimeType),
                    PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
                )
            val action =
                ChooserAction.Builder(
                    Icon.createWithResource(context, R.drawable.ic_action_check),
                    context.getString(R.string.save_to_device),
                    save,
                ).build()
            chooser.putExtra(Intent.EXTRA_CHOOSER_CUSTOM_ACTIONS, arrayOf(action))
        }
        ui.send(UiRequest.Start(chooser))
    }

    private fun animatorScale(): Float =
        Settings.Global.getFloat(context.contentResolver, Settings.Global.ANIMATOR_DURATION_SCALE, 1f)
}
