package com.idanreed.habits.platform

import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Environment
import android.provider.DocumentsContract
import androidx.documentfile.provider.DocumentFile
import com.idanreed.habits.shared.FolderFile
import com.idanreed.habits.shared.PickedFolder
import com.idanreed.habits.shared.PlatformResult
import java.io.File
import java.io.IOException

/**
 * The public backup folder's file work (the core's `ListFolder`,
 * `WriteToFolder`, `DeleteFromFolder`) over [DocumentFile], as upstream's
 * `AutoBackup.runInPublicDir` and `DatabaseUtils.saveDatabaseCopy` do it. What
 * to keep and when to write is the core's. A token is the folder's URI
 * string: a SAF tree URI from the picker (upstream's `publicBackupFolder`
 * value), or a `file:` URI, which upstream also accepts.
 */
class BackupFolders(private val context: Context) {
    /** The folder the picker returned: keep access across restarts, then name it. */
    fun picked(uri: Uri): PickedFolder {
        if (uri.scheme == "content") {
            val flags = Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_GRANT_WRITE_URI_PERMISSION
            context.contentResolver.takePersistableUriPermission(uri, flags)
            // Only this folder is used: drop the grants of folders picked before.
            for (old in context.contentResolver.persistedUriPermissions) {
                if (old.uri != uri) context.contentResolver.releasePersistableUriPermission(old.uri, flags)
            }
        }
        return PickedFolder(uri.toString(), label(uri, Environment.getExternalStorageDirectory().absolutePath))
    }

    fun list(token: String): PlatformResult =
        attempt {
            val files =
                folder(token).listFiles().filter { it.isFile }.map { FolderFile(it.name.orEmpty(), it.lastModified()) }
            PlatformResult.Files(files)
        }

    /** Copies [sourcePath] into the folder as [name], replacing a file of that name. */
    fun write(token: String, sourcePath: String, name: String, mimeType: String): PlatformResult =
        attempt {
            val dir = folder(token)
            dir.findFile(name)?.delete()
            val file = dir.createFile(mimeType, name) ?: throw IOException("can't create $name in $token")
            val out = context.contentResolver.openOutputStream(file.uri) ?: throw IOException("can't write ${file.uri}")
            out.use { stream -> File(sourcePath).inputStream().use { it.copyTo(stream) } }
            PlatformResult.Done
        }

    /** Deletes the named files; a missing one is not an error. */
    fun delete(token: String, names: List<String>): PlatformResult =
        attempt {
            val dir = folder(token)
            for (name in names) dir.findFile(name)?.delete()
            PlatformResult.Done
        }

    /** Upstream `AutoBackup.run`: `fromTreeUri` for content URIs, `fromFile` otherwise. */
    private fun folder(token: String): DocumentFile {
        val uri = Uri.parse(token)
        val dir =
            if (uri.scheme == "content") {
                DocumentFile.fromTreeUri(context, uri)
            } else {
                uri.path?.let { DocumentFile.fromFile(File(it)) }
            }
        if (dir == null || !dir.isDirectory) throw IOException("$token is not a folder")
        if (!dir.canWrite()) throw IOException("$token is not writable")
        return dir
    }

    /** A revoked grant is a SecurityException, a deleted folder an IOException. */
    private fun attempt(work: () -> PlatformResult): PlatformResult =
        try {
            work()
        } catch (e: Exception) {
            PlatformResult.Failed(e.toString())
        }

    companion object {
        /**
         * Upstream `SettingsFragment.fullPathFor`: the tree's document id
         * (`primary:Download/Backups`) as a path under the external storage
         * directory, or `/storage/<volume>/…`; a `file:` URI's path; the URI
         * itself otherwise.
         */
        fun label(uri: Uri, externalStorage: String): String =
            when (uri.scheme) {
                "content" -> {
                    val docId = DocumentsContract.getTreeDocumentId(uri)
                    val parts = docId.split(":", limit = 2)
                    val type = parts[0]
                    val rel = parts.getOrElse(1) { "" }
                    val base = if (type.equals("primary", ignoreCase = true)) externalStorage else "/storage/$type"
                    if (rel.isEmpty()) base else "$base/$rel"
                }
                "file" -> File(uri.path!!).absolutePath
                else -> uri.toString()
            }
    }
}
