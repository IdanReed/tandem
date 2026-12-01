package com.idanreed.habits.notify

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import com.idanreed.habits.HabitsApp
import com.idanreed.habits.shared.AppEvent
import com.idanreed.habits.shared.Event

/**
 * Alarms don't survive a reboot or an app update. Starting the process
 * starts the core, whose startup sends a fresh `Notify::Schedule`; this
 * receiver only keeps the process alive until that schedule is applied. A
 * clock or time-zone change replans through `Foreground` (a new clock
 * reading and `schedule_all`).
 */
class BootReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        val app = context.applicationContext as HabitsApp
        val pending = goAsync()
        when (intent.action) {
            Intent.ACTION_BOOT_COMPLETED, Intent.ACTION_MY_PACKAGE_REPLACED -> app.awaitSchedule(pending, null)
            Intent.ACTION_TIMEZONE_CHANGED,
            Intent.ACTION_TIME_CHANGED,
            "android.app.action.SCHEDULE_EXACT_ALARM_PERMISSION_STATE_CHANGED",
            -> app.awaitSchedule(pending, Event.App(AppEvent.Foreground))
            else -> pending.finish()
        }
    }
}
