package com.idanreed.habits

import android.app.Application
import android.content.BroadcastReceiver
import android.content.res.Configuration
import androidx.lifecycle.DefaultLifecycleObserver
import androidx.lifecycle.LifecycleOwner
import androidx.lifecycle.ProcessLifecycleOwner
import com.idanreed.habits.auth.AuthEffects
import com.idanreed.habits.core.Core
import com.idanreed.habits.core.Effects
import com.idanreed.habits.core.UiRequests
import com.idanreed.habits.effects.HttpEffects
import com.idanreed.habits.effects.TimeEffects
import com.idanreed.habits.notify.NotifyEffects
import com.idanreed.habits.platform.PlatformEffects
import com.idanreed.habits.shared.AppEvent
import com.idanreed.habits.shared.Event
import com.idanreed.habits.sync.SyncWorker
import com.idanreed.habits.effects.WidgetEffects
import com.idanreed.habits.shared.ViewModel
import com.idanreed.habits.widgets.HabitWidgets
import com.idanreed.habits.widgets.WidgetActionSink
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import kotlinx.coroutines.withTimeoutOrNull

/**
 * Owns the process's single [Core] and its effect handlers (one Rust core
 * for activities, receivers, workers and widgets alike).
 */
class HabitsApp : Application() {
    val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
    val ui = UiRequests()

    lateinit var effects: Effects
        private set

    lateinit var core: Core
        private set

    /**
     * Tests: whether the process coming to the foreground sends
     * `AppEvent.Foreground` (debug builds only). A test that needs exactly one
     * resume turns it off and sends the event itself: returning from a system
     * activity (a picker) would otherwise start another, unordered with the
     * test's own steps.
     */
    @Volatile
    var foregroundOnStart = true
        set(value) {
            check(BuildConfig.DEBUG) { "foregroundOnStart is a test hook" }
            field = value
        }

    override fun onCreate() {
        super.onCreate()
        effects =
            Effects(
                time = TimeEffects(),
                http = HttpEffects(),
                auth = AuthEffects(this, ui),
                notify = NotifyEffects(this, ui),
                platform = PlatformEffects(this, ui),
                widgets = WidgetEffects(this),
            )
        NotifyEffects.createChannel(this)
        core = newCore()
        // Widget taps, refreshes and the configure activity (`:widgets`) can
        // run with no activity of ours alive: they go to this process's core.
        HabitWidgets.install(
            object : WidgetActionSink {
                override fun send(event: Event) = core.update(event)

                override val viewModel: ViewModel get() = core.viewState
            },
        )
        ProcessLifecycleOwner.get().lifecycle.addObserver(
            object : DefaultLifecycleObserver {
                // Upstream onResume: refresh, reminders, auto backup, widgets, and a sync.
                override fun onStart(owner: LifecycleOwner) {
                    if (foregroundOnStart) core.update(Event.App(AppEvent.Foreground))
                }
            },
        )
        SyncWorker.schedule(this)
    }

    private fun newCore() = Core(this, getDatabasePath(Core.DB_NAME).absolutePath, effects)

    override fun onConfigurationChanged(newConfig: Configuration) {
        super.onConfigurationChanged(newConfig)
        val dark = newConfig.uiMode and Configuration.UI_MODE_NIGHT_MASK == Configuration.UI_MODE_NIGHT_YES
        core.update(Event.App(AppEvent.SystemThemeChanged(dark)))
    }

    /**
     * A broadcast's event: delivered now, with the receiver kept alive until
     * the core has loaded and had a moment to act (its effects are async).
     */
    fun deliverInBackground(pending: BroadcastReceiver.PendingResult, event: Event) {
        core.update(event)
        scope.launch {
            withTimeoutOrNull(8_000) { core.view.first { !it.loading } }
            delay(1_000)
            pending.finish()
        }
    }

    /** Boot and clock changes: wait for the next reminder schedule. */
    fun awaitSchedule(pending: BroadcastReceiver.PendingResult, event: Event?) {
        val before = effects.notify.schedules.value
        event?.let(core::update)
        scope.launch {
            withTimeoutOrNull(9_000) { effects.notify.schedules.first { it > before } }
            pending.finish()
        }
    }

    /**
     * Tests only: close the Rust core (flushing its writes) and start a new
     * one on the same database, as a relaunched process would. With
     * [deleteDatabase], the new core starts from an empty database.
     */
    fun restartCore(deleteDatabase: Boolean = false, whileClosed: () -> Unit = {}) {
        core.close()
        if (deleteDatabase) deleteDatabase(Core.DB_NAME)
        // Debug hooks may edit the closed store here (the parity harness's prefs).
        whileClosed()
        core = newCore()
    }
}
