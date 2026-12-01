package com.idanreed.habits.core

import android.app.Application
import android.os.Handler
import android.os.Looper
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.lifecycle.AndroidViewModel
import com.idanreed.habits.shared.CoreFfi
import com.idanreed.habits.shared.CruxShell
import com.idanreed.habits.shared.Effect
import com.idanreed.habits.shared.Event
import com.idanreed.habits.shared.Requests
import com.idanreed.habits.shared.ViewModel

/**
 * The shell's side of the Crux bridge: sends events, performs the effects the
 * core hands back, and exposes the current [ViewModel] as Compose state.
 *
 * No behaviour lives here. `Store` never shows up: Rust handles it (SQLite).
 * Crux 0.20 generates no shell-side Core class, so this is hand-written, as in
 * the upstream `counter-routing` example.
 */
class Core(app: Application) : AndroidViewModel(app) {
    private val main = Handler(Looper.getMainLooper())
    private var closed = false

    private val ffi =
        CoreFfi(
            object : CruxShell {
                // Any thread (the store worker resolves off the UI thread).
                override fun processEffects(bytes: ByteArray) {
                    main.post { handle(bytes) }
                }
            },
            app.getDatabasePath(DB_NAME).absolutePath,
        )

    var view: ViewModel by mutableStateOf(ViewModel.bincodeDeserialize(ffi.view()))
        private set

    init {
        update(Event.START)
    }

    fun update(event: Event) {
        check(!closed) { "core is closed" }
        ffi.update(event.bincodeSerialize())
    }

    private fun handle(bytes: ByteArray) {
        if (closed) return
        for (request in Requests.bincodeDeserialize(bytes).value) {
            when (request.effect) {
                is Effect.Render -> view = ViewModel.bincodeDeserialize(ffi.view())
            }
        }
    }

    /** Frees the Rust core; that flushes pending writes before returning. */
    override fun onCleared() {
        closed = true
        ffi.close()
    }

    companion object {
        const val DB_NAME = "habits.db"
    }
}
