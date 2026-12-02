package com.idanreed.habits.core

import android.content.Intent
import android.os.SystemClock
import com.idanreed.habits.auth.AuthEffects
import com.idanreed.habits.effects.HttpEffects
import com.idanreed.habits.effects.TimeEffects
import com.idanreed.habits.effects.WidgetEffects
import com.idanreed.habits.notify.NotifyEffects
import com.idanreed.habits.platform.PlatformEffects
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.receiveAsFlow

/** Every shell-performed effect (ADR 0005, docs/core.md "Effects the shell performs"). */
class Effects(
    val time: TimeEffects,
    val http: HttpEffects,
    val auth: AuthEffects,
    val notify: NotifyEffects,
    val platform: PlatformEffects,
    val widgets: WidgetEffects,
)

/**
 * Effects that need the foreground activity (a picker, a browser sign-in, a
 * snackbar, confetti). They queue until an activity collects them, so a
 * request made while the activity is being recreated isn't lost.
 */
sealed interface UiRequest {
    /** SAF "open document"; the result comes back as `ImportEvent.FilePicked`. */
    data class PickFile(val mimeTypes: List<String>) : UiRequest

    /**
     * SAF "open document tree" for the public backup folder; the result goes
     * to `PlatformEffects.onFolderPicked`. [initial] is where it opens (tests).
     */
    data class PickFolder(val initial: android.net.Uri?) : UiRequest

    /** AppAuth's authorization intent; the result goes to `AuthEffects.onAuthorizationResult`. */
    data class SignIn(val intent: Intent) : UiRequest

    data class Message(val text: String) : UiRequest

    data class Confetti(val color: Int, val x: Float, val y: Float, val at: Long = SystemClock.uptimeMillis()) :
        UiRequest

    data class Haptic(val at: Long = SystemClock.uptimeMillis()) : UiRequest

    /** An activity to start from the foreground activity (share sheet, links, settings). */
    data class Start(val intent: Intent) : UiRequest

    /** Exact alarms are off (API 31-32 without the grant): offer the settings screen. */
    data object ExactAlarmPermission : UiRequest
}

class UiRequests {
    private val channel = Channel<UiRequest>(Channel.UNLIMITED)

    val requests: Flow<UiRequest> = channel.receiveAsFlow()

    fun send(request: UiRequest) {
        channel.trySend(request)
    }
}
