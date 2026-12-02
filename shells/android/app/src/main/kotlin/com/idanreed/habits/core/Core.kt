package com.idanreed.habits.core

import android.content.Context
import android.content.res.Configuration
import android.os.Handler
import android.os.Looper
import android.text.format.DateFormat
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import com.idanreed.habits.BuildConfig
import com.idanreed.habits.shared.AppEvent
import com.idanreed.habits.shared.CoreFfi
import com.idanreed.habits.shared.CruxShell
import com.idanreed.habits.shared.Effect
import com.idanreed.habits.shared.Event
import com.idanreed.habits.shared.PlatformInfo
import com.idanreed.habits.shared.PlatformKind
import com.idanreed.habits.shared.Requests
import com.idanreed.habits.shared.ViewModel
import java.util.Calendar
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow

/**
 * The shell's side of the Crux bridge (docs/core.md, "The bridge"): it sends
 * events, hands every effect to [Effects], and exposes the current
 * [ViewModel] as a [StateFlow].
 *
 * One instance per process, owned by [com.idanreed.habits.HabitsApp]. No
 * behaviour lives here. `Store` and `Io` never show up: Rust handles them.
 * Crux 0.20 generates no shell-side Core class, so this is hand-written.
 *
 * Threading: effects may arrive on Rust worker threads, so everything is
 * marshalled onto the main thread; [update] and the resolve callbacks may be
 * called from any thread.
 */
class Core(context: Context, dbPath: String, private val effects: Effects) {
    private val main = Handler(Looper.getMainLooper())

    @Volatile
    private var closed = false

    private val ffi =
        CoreFfi(
            object : CruxShell {
                override fun processEffects(bytes: ByteArray) {
                    onMain { handle(bytes) }
                }
            },
            dbPath,
        )

    private val _view = MutableStateFlow(ViewModel.bincodeDeserialize(ffi.view()))

    /** The latest view model; re-read from Rust on every `Render`. */
    val view: StateFlow<ViewModel> = _view.asStateFlow()

    /** The same, as Compose snapshot state (for `:widgets`' configure activity). */
    var viewState: ViewModel by mutableStateOf(_view.value)
        private set

    init {
        update(Event.App(AppEvent.Start(platformInfo(context))))
    }

    /** Sends an event to the core (any thread). */
    fun update(event: Event) {
        onMain {
            if (!closed) ffi.update(event.bincodeSerialize())
        }
    }

    private fun handle(bytes: ByteArray) {
        if (closed) return
        for (request in Requests.bincodeDeserialize(bytes).value) {
            val id = request.id
            val resolve: (ByteArray) -> Unit = { output -> onMain { if (!closed) ffi.resolve(id, output) } }
            when (val effect = request.effect) {
                is Effect.Render -> {
                    val vm = ViewModel.bincodeDeserialize(ffi.view())
                    _view.value = vm
                    viewState = vm
                }
                is Effect.Time -> effects.time.handle(effect.value, resolve)
                is Effect.Http -> effects.http.handle(effect.value, resolve)
                is Effect.Auth -> effects.auth.handle(effect.value, resolve)
                is Effect.Notify -> effects.notify.handle(effect.value)
                is Effect.Platform -> effects.platform.handle(effect.value, resolve)
                is Effect.Widgets -> effects.widgets.handle(effect.value)
            }
        }
    }

    private fun onMain(block: () -> Unit) {
        if (Looper.myLooper() == Looper.getMainLooper()) block() else main.post(block)
    }

    /**
     * Frees the Rust core; that finishes pending writes before returning.
     * Only tests (a "relaunch" with a fresh core) and process death end it.
     */
    fun close() {
        check(Looper.myLooper() == Looper.getMainLooper()) { "close the core on the main thread" }
        if (closed) return
        closed = true
        ffi.close()
    }

    companion object {
        const val DB_NAME = "habits.db"

        fun platformInfo(context: Context): PlatformInfo {
            val night =
                context.resources.configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK ==
                    Configuration.UI_MODE_NIGHT_YES
            return PlatformInfo(
                kind = PlatformKind.ANDROID,
                filesDir = context.filesDir.absolutePath,
                cacheDir = context.cacheDir.absolutePath,
                systemDark = night,
                is24Hour = DateFormat.is24HourFormat(context),
                localeFirstWeekday = Calendar.getInstance().firstDayOfWeek,
                appVersion = BuildConfig.VERSION_NAME,
                debugBuild = BuildConfig.DEBUG,
            )
        }
    }
}
