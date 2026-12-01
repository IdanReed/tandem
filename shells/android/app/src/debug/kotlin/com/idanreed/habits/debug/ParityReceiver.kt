package com.idanreed.habits.debug

import android.app.Activity
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.database.sqlite.SQLiteDatabase
import com.idanreed.habits.HabitsApp
import com.idanreed.habits.core.Core
import com.idanreed.habits.shared.DialogEvent
import com.idanreed.habits.shared.Event
import com.idanreed.habits.shared.ImportEvent
import com.idanreed.habits.shared.ListEvent
import com.idanreed.habits.shared.RouteVm
import java.io.File
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import kotlinx.coroutines.withTimeoutOrNull

/**
 * Debug builds only: the T5 parity harness's hook (tools/parity/parity.py,
 * the `Ours` adapter). Not exported; the harness runs adb as root.
 *
 * - `IMPORT --es path F`: imports a Loop `.db` through the app's own import
 *   (`ImportEvent::FilePicked`, as the file picker does) and answers with
 *   the import's message.
 * - `PREFS --es prefs k=v;k=v`: closes the core, writes those preferences
 *   into its store (the `prefs` table, upstream's key names and string
 *   values), and starts a fresh core on them, as a relaunch would.
 * - `OPEN --es route list|detail|edit|edit_new|settings|about [--es habit UUID]
 *   [--ez numerical B]`: navigates with the core's own events (open a habit,
 *   select and edit it, create one, open settings or about).
 *
 * Each answers `am broadcast` with result -1 and "ok …", or 0 and an error.
 */
class ParityReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        val app = context.applicationContext as HabitsApp
        val pending = goAsync()
        app.scope.launch {
            val result =
                runCatching {
                    when (intent.action) {
                        ACTION_IMPORT -> import(app, intent.getStringExtra("path") ?: error("no path"))
                        ACTION_PREFS -> prefs(app, intent.getStringExtra("prefs") ?: error("no prefs"))
                        ACTION_OPEN -> open(app, intent)
                        else -> error("unknown action ${intent.action}")
                    }
                }
            pending.setResult(
                if (result.isSuccess) Activity.RESULT_OK else 0,
                result.fold({ "ok $it" }, { "error ${it.message}" }),
                null,
            )
            pending.finish()
        }
    }

    private suspend fun loaded(app: HabitsApp) =
        withTimeoutOrNull(20_000) { app.core.view.first { !it.loading } } ?: error("the core didn't load")

    private suspend fun import(app: HabitsApp, path: String): String {
        loaded(app)
        // The core deletes the picked file once imported: hand it a copy.
        val copy = File(app.cacheDir, "parity-import-${System.nanoTime()}.db")
        File(path).copyTo(copy, overwrite = true)
        val before = app.effects.platform.messages.value.size
        app.core.update(Event.ImportData(ImportEvent.FilePicked(copy.absolutePath)))
        val messages = withTimeoutOrNull(30_000) { app.effects.platform.messages.first { it.size > before } }
            ?: error("no import result")
        return messages.last()
    }

    private suspend fun prefs(app: HabitsApp, spec: String): String {
        val values =
            spec.split(';').filter { it.isNotBlank() }.associate {
                val (k, v) = it.split('=', limit = 2)
                k.trim() to v.trim()
            }
        app.restartCore {
            val db = SQLiteDatabase.openDatabase(app.getDatabasePath(Core.DB_NAME).path, null, SQLiteDatabase.OPEN_READWRITE)
            db.use {
                it.beginTransaction()
                try {
                    for ((k, v) in values) {
                        it.execSQL(
                            "INSERT INTO prefs (key, value) VALUES (?, ?) ON CONFLICT DO UPDATE SET value = excluded.value",
                            arrayOf(k, v),
                        )
                    }
                    it.setTransactionSuccessful()
                } finally {
                    it.endTransaction()
                }
            }
        }
        loaded(app)
        return "${values.size} prefs"
    }

    private suspend fun open(app: HabitsApp, intent: Intent): String {
        loaded(app)
        val core = app.core
        val habit = intent.getStringExtra("habit")
        fun send(e: ListEvent) = core.update(Event.List(e))
        suspend fun route(r: RouteVm) =
            withTimeoutOrNull(10_000) { core.view.first { it.stack.lastOrNull() == r } } ?: error("never reached $r")
        when (val route = intent.getStringExtra("route")) {
            "list" -> Unit
            "detail" -> {
                send(ListEvent.HabitClicked(habit ?: error("no habit")))
                route(RouteVm.DETAIL)
            }
            "edit" -> {
                // Upstream opens EditHabitActivity directly; here: select, then edit.
                send(ListEvent.HabitLongPressed(habit ?: error("no habit")))
                send(ListEvent.EditSelected)
                route(RouteVm.EDIT)
            }
            "edit_new" -> {
                send(ListEvent.CreateHabit)
                core.update(Event.Dialog(DialogEvent.HabitTypePicked(intent.getBooleanExtra("numerical", false))))
                route(RouteVm.EDIT)
            }
            "settings" -> {
                send(ListEvent.OpenSettings)
                route(RouteVm.SETTINGS)
            }
            "about" -> {
                send(ListEvent.OpenAbout)
                route(RouteVm.ABOUT)
            }
            else -> error("unknown route $route")
        }
        return core.view.value.stack.joinToString(">")
    }

    companion object {
        const val ACTION_IMPORT = "com.idanreed.habits.debug.IMPORT"
        const val ACTION_PREFS = "com.idanreed.habits.debug.PREFS"
        const val ACTION_OPEN = "com.idanreed.habits.debug.OPEN"
    }
}
