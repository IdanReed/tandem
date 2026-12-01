package com.idanreed.habits

import android.Manifest
import android.app.NotificationManager
import android.content.Intent
import android.service.notification.StatusBarNotification
import androidx.compose.ui.test.junit4.v2.createEmptyComposeRule
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.rule.GrantPermissionRule
import com.idanreed.habits.notify.NotifyEffects
import com.idanreed.habits.notify.ReminderReceiver
import java.time.Instant
import java.time.ZoneId
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/**
 * Reminders end to end: a reminder set in the edit screen becomes exact
 * alarms (one per fire of the core's 7-day plan); a firing alarm makes the
 * core post the notification; its "Yes" button marks the day done through
 * the receiver and the core, which then removes the notification.
 */
@RunWith(AndroidJUnit4::class)
class ReminderTest {
    @get:Rule val compose = createEmptyComposeRule()

    @get:Rule val notifications: GrantPermissionRule = GrantPermissionRule.grant(Manifest.permission.POST_NOTIFICATIONS)

    private lateinit var scenario: ActivityScenario<MainActivity>
    private val manager get() = targetContext.getSystemService(NotificationManager::class.java)

    @Before
    fun launch() {
        resetApp()
        manager.cancelAll()
        scenario = ActivityScenario.launch(MainActivity::class.java)
        compose.passIntro()
    }

    @After
    fun close() {
        scenario.close()
        manager.cancelAll()
    }

    private fun notification(habit: String): StatusBarNotification? =
        manager.activeNotifications.firstOrNull { it.id == NotifyEffects.notificationId(habit) }

    @Test
    fun aReminderSchedulesAlarmsAndItsNotificationActsOnTheHabit() {
        // Create a habit with the default reminder: 8:00 AM, every day.
        compose.tap("add")
        compose.tap("type-yes-no")
        compose.type("name", "Stretch")
        compose.tap("reminder-time")
        compose.tap("time-done")
        compose.awaitTag("reminder-days")
        compose.tap("save")
        compose.awaitTag("habit:Stretch")
        val uuid = uuidOf("Stretch")

        // The core planned the coming week; each fire is an exact alarm at 8:00 local.
        compose.awaitCondition { app.effects.notify.scheduled.value.count { it.habit == uuid } >= 6 }
        val alarms = app.effects.notify.scheduled.value.filter { it.habit == uuid }
        for (alarm in alarms) {
            val at = Instant.ofEpochMilli(alarm.triggerAtMillis).atZone(ZoneId.systemDefault())
            assertEquals(8, at.hour)
            assertEquals(0, at.minute)
            assertTrue(alarm.exact)
            assertNotNull("AlarmManager holds $alarm", app.effects.notify.pendingAlarm(alarm))
        }

        // The alarm fires (as AlarmManager would deliver it) for today.
        val today = vm.list.days[0].date
        targetContext.sendBroadcast(
            Intent(targetContext, ReminderReceiver::class.java)
                .setAction(ReminderReceiver.ACTION_DUE)
                .putExtra(NotifyEffects.EXTRA_HABIT, uuid)
                .putExtra(NotifyEffects.EXTRA_DATE, today),
        )
        compose.awaitCondition { notification(uuid) != null }
        val posted = notification(uuid)!!.notification
        assertEquals("Stretch", posted.extras.getString("android.title"))
        val labels = posted.actions.map { it.title.toString() }
        assertEquals(listOf("Yes", "No", "Later"), labels)

        // "Yes": the receiver tells the core, which marks today and clears the notification.
        posted.actions.first { it.title == "Yes" }.actionIntent.send()
        compose.awaitCell("Stretch", 0, "check")
        compose.awaitCondition { notification(uuid) == null }
    }

    @Test
    fun laterOpensTheSnoozePicker() {
        compose.createHabit("Stretch")
        val uuid = uuidOf("Stretch")
        // Upstream's NotificationTray "show now" for a habit with a reminder:
        // set one, then fire the alarm.
        compose.longPressHabit("Stretch")
        compose.tap("sel:edit")
        compose.tap("reminder-time")
        compose.tap("time-done")
        compose.tap("save")
        compose.awaitCondition { app.effects.notify.scheduled.value.any { it.habit == uuid } }
        targetContext.sendBroadcast(
            Intent(targetContext, ReminderReceiver::class.java)
                .setAction(ReminderReceiver.ACTION_DUE)
                .putExtra(NotifyEffects.EXTRA_HABIT, uuid)
                .putExtra(NotifyEffects.EXTRA_DATE, vm.list.days[0].date),
        )
        compose.awaitCondition { notification(uuid) != null }
        notification(uuid)!!.notification.actions.first { it.title == "Later" }.actionIntent.send()
        // The activity gets the intent and the core opens the snooze picker.
        compose.awaitTag("snooze:0")
        compose.tap("snooze:0")
        compose.awaitCondition { notification(uuid) == null }
    }
}
