package com.idanreed.habits.core

import android.app.Application
import android.content.res.Configuration
import android.os.Handler
import android.os.Looper
import android.text.format.DateFormat
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.lifecycle.AndroidViewModel
import com.idanreed.habits.shared.AppEvent
import com.idanreed.habits.shared.AuthOperation
import com.idanreed.habits.shared.AuthResult
import com.idanreed.habits.shared.CoreFfi
import com.idanreed.habits.shared.CruxShell
import com.idanreed.habits.shared.Effect
import com.idanreed.habits.shared.Event
import com.idanreed.habits.shared.HttpError
import com.idanreed.habits.shared.HttpResult
import com.idanreed.habits.shared.PlatformInfo
import com.idanreed.habits.shared.PlatformKind
import com.idanreed.habits.shared.Requests
import com.idanreed.habits.shared.TimeOperation
import com.idanreed.habits.shared.TimeResult
import com.idanreed.habits.shared.ViewModel
import java.util.Calendar
import java.util.TimeZone

/**
 * The shell's side of the Crux bridge: sends events, performs the effects the
 * core hands back, and exposes the current [ViewModel] as Compose state.
 *
 * No behaviour lives here. `Store` and `Io` never show up: Rust handles them.
 * Crux 0.20 generates no shell-side Core class, so this is hand-written.
 *
 * M2 skeleton: Render and Time are real; Auth answers "signed out", and Http,
 * Notify, Platform and Widgets arrive with the M3 shell.
 */
class Core(app: Application) : AndroidViewModel(app) {
    private val main = Handler(Looper.getMainLooper())
    private var closed = false

    private val ffi =
        CoreFfi(
            object : CruxShell {
                // Any thread (Rust workers resolve off the UI thread).
                override fun processEffects(bytes: ByteArray) {
                    main.post { handle(bytes) }
                }
            },
            app.getDatabasePath(DB_NAME).absolutePath,
        )

    var view: ViewModel by mutableStateOf(ViewModel.bincodeDeserialize(ffi.view()))
        private set

    init {
        val night =
            app.resources.configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK ==
                Configuration.UI_MODE_NIGHT_YES
        update(
            Event.App(
                AppEvent.Start(
                    PlatformInfo(
                        kind = PlatformKind.ANDROID,
                        filesDir = app.filesDir.absolutePath,
                        cacheDir = app.cacheDir.absolutePath,
                        systemDark = night,
                        is24Hour = DateFormat.is24HourFormat(app),
                        localeFirstWeekday = Calendar.getInstance().firstDayOfWeek,
                        appVersion = APP_VERSION,
                    ),
                ),
            ),
        )
    }

    fun update(event: Event) {
        check(!closed) { "core is closed" }
        ffi.update(event.bincodeSerialize())
    }

    private fun handle(bytes: ByteArray) {
        if (closed) return
        for (request in Requests.bincodeDeserialize(bytes).value) {
            when (val effect = request.effect) {
                is Effect.Render -> view = ViewModel.bincodeDeserialize(ffi.view())
                is Effect.Time -> time(request.id, effect.value)
                is Effect.Auth -> auth(request.id, effect.value)
                is Effect.Http ->
                    resolve(
                        request.id,
                        HttpResult.Err(HttpError.Io("not available before M3")).bincodeSerialize(),
                    )
                is Effect.Notify, is Effect.Platform, is Effect.Widgets -> Unit
            }
        }
    }

    private fun time(id: UInt, op: TimeOperation) {
        when (op) {
            is TimeOperation.Now -> {
                val now = System.currentTimeMillis()
                val offset = TimeZone.getDefault().getOffset(now)
                resolve(id, TimeResult.Now(now, offset).bincodeSerialize())
            }
            is TimeOperation.After ->
                main.postDelayed(
                    { resolve(id, TimeResult.Elapsed.bincodeSerialize()) },
                    op.millis.toLong(),
                )
        }
    }

    private fun auth(id: UInt, op: AuthOperation) {
        val result =
            when (op) {
                is AuthOperation.Load -> AuthResult.Session(null)
                is AuthOperation.SignIn -> AuthResult.Failed("not available before M3")
                is AuthOperation.Store, is AuthOperation.SignOut -> AuthResult.Done
            }
        resolve(id, result.bincodeSerialize())
    }

    private fun resolve(id: UInt, output: ByteArray) {
        if (!closed) ffi.resolve(id, output)
    }

    /** Frees the Rust core; that finishes pending writes before returning. */
    override fun onCleared() {
        closed = true
        ffi.close()
    }

    companion object {
        const val DB_NAME = "habits.db"
        const val APP_VERSION = "0.1.0"
    }
}
