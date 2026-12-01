package com.idanreed.habits.platform

import android.content.Context
import android.content.Intent
import android.os.Bundle
import android.widget.Toast
import androidx.activity.ComponentActivity
import androidx.activity.result.contract.ActivityResultContracts
import androidx.lifecycle.lifecycleScope
import com.idanreed.habits.R
import java.io.File
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/**
 * "Save to device" from the export share sheet: SAF create document, then a
 * copy of the exported file. Only files under the app's own export folders
 * are accepted.
 */
class SaveFileActivity : ComponentActivity() {
    private val create =
        registerForActivityResult(ActivityResultContracts.CreateDocument("*/*")) { uri ->
            val source = source()
            if (uri == null || source == null) {
                finish()
                return@registerForActivityResult
            }
            lifecycleScope.launch {
                val ok =
                    withContext(Dispatchers.IO) {
                        runCatching {
                            contentResolver.openOutputStream(uri)!!.use { out -> source.inputStream().use { it.copyTo(out) } }
                        }.isSuccess
                    }
                if (!ok) Toast.makeText(this@SaveFileActivity, R.string.activity_not_found, Toast.LENGTH_SHORT).show()
                finish()
            }
        }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val source = source()
        if (source == null) {
            finish()
            return
        }
        if (savedInstanceState == null) create.launch(source.name)
    }

    private fun source(): File? {
        val path = intent.getStringExtra(EXTRA_PATH) ?: return null
        val file = File(path).canonicalFile
        val root = filesDir.canonicalFile
        val allowed = listOf(File(root, "Backups"), File(root, "CSV"))
        return file.takeIf { f -> f.isFile && allowed.any { f.toPath().startsWith(it.toPath()) } }
    }

    companion object {
        private const val EXTRA_PATH = "path"
        private const val EXTRA_MIME = "mime"

        fun intent(context: Context, path: String, mimeType: String): Intent =
            Intent(context, SaveFileActivity::class.java).putExtra(EXTRA_PATH, path).putExtra(EXTRA_MIME, mimeType)
    }
}
