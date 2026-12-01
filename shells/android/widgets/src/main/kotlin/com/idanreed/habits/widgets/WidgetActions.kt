package com.idanreed.habits.widgets

import android.app.Activity
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.os.Bundle

/**
 * Widget toggles (`WidgetTap::ToggleToday`): the event in the intent goes
 * to the core; the core writes the entry and sends fresh widget data.
 */
class WidgetActionReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        WidgetIntents.eventOf(intent)?.let(HabitWidgets::send)
    }
}

/**
 * Widget taps that open the app (`OpenHabit`, `EditToday`): sends the event,
 * so the core navigates (the habit screen, or the value popup over the list),
 * then brings the app's task forward. It never shows a window.
 */
class WidgetActionActivity : Activity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        WidgetIntents.eventOf(intent)?.let(HabitWidgets::send)
        packageManager.getLaunchIntentForPackage(packageName)?.let {
            it.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_RESET_TASK_IF_NEEDED)
            startActivity(it)
        }
        finish()
        @Suppress("DEPRECATION")
        overridePendingTransition(0, 0)
    }
}
