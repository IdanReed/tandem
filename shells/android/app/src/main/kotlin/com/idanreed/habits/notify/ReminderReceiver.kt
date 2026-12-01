package com.idanreed.habits.notify

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import com.idanreed.habits.HabitsApp
import com.idanreed.habits.shared.Event
import com.idanreed.habits.shared.NotificationEvent

/**
 * Alarms ([NotifyEffects] `Schedule`) and the notification buttons that need
 * no UI. Each becomes a `NotificationEvent`; the core decides what happens
 * (upstream `ReminderReceiver` → `ReminderController`).
 */
class ReminderReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        val habit = intent.getStringExtra(NotifyEffects.EXTRA_HABIT) ?: return
        val date = intent.getIntExtra(NotifyEffects.EXTRA_DATE, 0)
        val event =
            when (intent.action) {
                ACTION_DUE -> NotificationEvent.ReminderDue(habit, date)
                ACTION_YES -> NotificationEvent.Yes(habit, date)
                ACTION_NO -> NotificationEvent.No(habit, date)
                ACTION_DISMISSED -> NotificationEvent.Dismissed(habit)
                else -> return
            }
        val app = context.applicationContext as HabitsApp
        // The process may have started for this broadcast: keep it alive
        // until the core has loaded and acted on the event.
        app.deliverInBackground(goAsync(), Event.Notification(event))
    }

    companion object {
        const val ACTION_DUE = "com.idanreed.habits.REMINDER_DUE"
        const val ACTION_YES = "com.idanreed.habits.REMINDER_YES"
        const val ACTION_NO = "com.idanreed.habits.REMINDER_NO"
        const val ACTION_DISMISSED = "com.idanreed.habits.REMINDER_DISMISSED"
    }
}
