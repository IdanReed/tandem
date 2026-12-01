package com.idanreed.habits.notify

import android.Manifest
import android.app.AlarmManager
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import androidx.compose.ui.graphics.toArgb
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat
import androidx.core.content.ContextCompat
import com.idanreed.habits.MainActivity
import com.idanreed.habits.R
import com.idanreed.habits.core.UiRequest
import com.idanreed.habits.core.UiRequests
import com.idanreed.habits.shared.NotificationActionKind
import com.idanreed.habits.shared.NotifyOperation
import com.idanreed.habits.shared.ReminderFire
import com.idanreed.habits.shared.ReminderNotification
import com.idanreed.habits.ui.theme.Palette
import java.time.LocalDate
import java.time.LocalDateTime
import java.time.LocalTime
import java.time.ZoneId
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow

/**
 * The core's `Notify` effect. `Schedule` replaces every pending reminder with
 * one exact alarm per fire (upstream `IntentScheduler`); a firing alarm sends
 * `ReminderDue` back and the core decides whether to `Show`. Notification
 * buttons go to [ReminderReceiver] (Yes, No, dismiss) or to [MainActivity]
 * (Enter, Later, a tap), which turn them into `NotificationEvent`s.
 */
class NotifyEffects(private val context: Context, private val ui: UiRequests) {
    private val alarms = context.getSystemService(AlarmManager::class.java)
    private val prefs = context.getSharedPreferences(PREFS, Context.MODE_PRIVATE)

    /** An alarm this handler set (a test hook and the boot receiver's signal). */
    data class Alarm(val habit: String, val day: Int, val triggerAtMillis: Long, val exact: Boolean, val uri: String)

    private val _scheduled = MutableStateFlow<List<Alarm>>(emptyList())
    val scheduled: StateFlow<List<Alarm>> = _scheduled.asStateFlow()

    /** How many `Schedule`s were applied since the process started. */
    private val _schedules = MutableStateFlow(0)
    val schedules: StateFlow<Int> = _schedules.asStateFlow()

    private var askedForExactAlarms = false

    fun handle(op: NotifyOperation) {
        when (op) {
            is NotifyOperation.Schedule -> schedule(op.schedule.fires)
            is NotifyOperation.Show -> show(op.notification)
            is NotifyOperation.Cancel -> NotificationManagerCompat.from(context).cancel(notificationId(op.habit))
        }
    }

    private fun schedule(fires: List<ReminderFire>) {
        // Replace all: cancel what the last schedule set (even in an earlier process).
        for (uri in prefs.getStringSet(KEY_ALARMS, emptySet()).orEmpty()) {
            val intent = alarmIntent(Uri.parse(uri), null, 0)
            PendingIntent.getBroadcast(context, 0, intent, PendingIntent.FLAG_NO_CREATE or PendingIntent.FLAG_IMMUTABLE)
                ?.let {
                    alarms.cancel(it)
                    it.cancel()
                }
        }
        val exact = Build.VERSION.SDK_INT < Build.VERSION_CODES.S || alarms.canScheduleExactAlarms()
        if (!exact && fires.isNotEmpty() && !askedForExactAlarms) {
            askedForExactAlarms = true
            ui.send(UiRequest.ExactAlarmPermission)
        }
        val now = System.currentTimeMillis()
        val set = mutableListOf<Alarm>()
        val uris = mutableSetOf<String>()
        val zone = ZoneId.systemDefault()
        for (fire in fires) {
            // Past fires are dropped, never fired late (docs/core.md, DST).
            val at = fireInstant(fire.at.date, fire.at.hour, fire.at.minute, zone, now) ?: continue
            val uri = alarmUri(fire)
            val pending =
                PendingIntent.getBroadcast(
                    context,
                    0,
                    alarmIntent(uri, fire.uuid, fire.at.day),
                    PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
                )
            if (exact) {
                alarms.setExactAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, at, pending)
            } else {
                alarms.setAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, at, pending)
            }
            set += Alarm(fire.uuid, fire.at.day, at, exact, uri.toString())
            uris += uri.toString()
        }
        prefs.edit().putStringSet(KEY_ALARMS, uris).apply()
        _scheduled.value = set
        _schedules.value += 1
    }

    /** The alarm's PendingIntent if AlarmManager still holds it (a test hook). */
    fun pendingAlarm(alarm: Alarm): PendingIntent? =
        PendingIntent.getBroadcast(
            context,
            0,
            alarmIntent(Uri.parse(alarm.uri), alarm.habit, alarm.day),
            PendingIntent.FLAG_NO_CREATE or PendingIntent.FLAG_IMMUTABLE,
        )

    private fun alarmUri(fire: ReminderFire): Uri =
        Uri.Builder()
            .scheme("habits-reminder")
            .authority(fire.uuid)
            .appendPath(fire.at.day.toString())
            .appendPath("%02d%02d".format(fire.at.hour, fire.at.minute))
            .build()

    private fun alarmIntent(uri: Uri, habit: String?, day: Int) =
        Intent(context, ReminderReceiver::class.java)
            .setAction(ReminderReceiver.ACTION_DUE)
            .setData(uri)
            .apply {
                if (habit != null) {
                    putExtra(EXTRA_HABIT, habit)
                    putExtra(EXTRA_DATE, day)
                }
            }

    private fun show(n: ReminderNotification) {
        if (
            Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU &&
            ContextCompat.checkSelfPermission(context, Manifest.permission.POST_NOTIFICATIONS) !=
            PackageManager.PERMISSION_GRANTED
        ) {
            return
        }
        createChannel(context)
        val builder =
            NotificationCompat.Builder(context, CHANNEL_ID)
                .setSmallIcon(R.drawable.ic_notification)
                .setContentTitle(n.title)
                .setContentText(n.text)
                .setColor(Palette.light[n.color.coerceIn(0, Palette.light.lastIndex)].toArgb())
                .setContentIntent(activityIntent(MainActivity.ACTION_OPEN_HABIT, n))
                .setDeleteIntent(receiverIntent(ReminderReceiver.ACTION_DISMISSED, n))
                .setWhen(System.currentTimeMillis())
                .setShowWhen(true)
                .setOngoing(n.sticky)
        for (action in n.actions) {
            val (icon, intent) =
                when (action.kind) {
                    NotificationActionKind.YES -> R.drawable.ic_action_check to receiverIntent(ReminderReceiver.ACTION_YES, n)
                    NotificationActionKind.NO -> R.drawable.ic_action_cancel to receiverIntent(ReminderReceiver.ACTION_NO, n)
                    NotificationActionKind.ENTER -> R.drawable.ic_action_check to activityIntent(MainActivity.ACTION_ENTER, n)
                    NotificationActionKind.SNOOZE -> R.drawable.ic_action_snooze to activityIntent(MainActivity.ACTION_SNOOZE, n)
                }
            builder.addAction(icon, action.label, intent)
        }
        NotificationManagerCompat.from(context).notify(notificationId(n.uuid), builder.build())
    }

    private fun notificationData(action: String, n: ReminderNotification): Uri =
        Uri.Builder().scheme("habits-notification").authority(n.uuid).appendPath(action).appendPath(n.day.toString()).build()

    private fun receiverIntent(action: String, n: ReminderNotification): PendingIntent =
        PendingIntent.getBroadcast(
            context,
            0,
            Intent(context, ReminderReceiver::class.java)
                .setAction(action)
                .setData(notificationData(action, n))
                .putExtra(EXTRA_HABIT, n.uuid)
                .putExtra(EXTRA_DATE, n.day),
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
        )

    /** Buttons that open the app go straight to the activity (no trampoline, deviation views-3). */
    private fun activityIntent(action: String, n: ReminderNotification): PendingIntent =
        PendingIntent.getActivity(
            context,
            0,
            Intent(context, MainActivity::class.java)
                .setAction(action)
                .setData(notificationData(action, n))
                .putExtra(EXTRA_HABIT, n.uuid)
                .putExtra(EXTRA_DATE, n.day)
                .addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP),
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
        )

    companion object {
        /**
         * A fire's local wall-clock time as an instant in [zone]
         * (docs/core.md, "Time zones and DST"): in a spring-forward gap, the
         * end of the gap (not `atZone`'s gap-length shift); in a fall-back
         * overlap, the first occurrence; `null` when that instant is before
         * [now] (dropped, never fired late).
         */
        fun fireInstant(date: String, hour: Int, minute: Int, zone: ZoneId, now: Long): Long? {
            val local = LocalDateTime.of(LocalDate.parse(date), LocalTime.of(hour, minute))
            val transition = zone.rules.getTransition(local)
            val at =
                if (transition != null && transition.isGap) {
                    transition.instant.toEpochMilli()
                } else {
                    local.atZone(zone).toInstant().toEpochMilli()
                }
            return at.takeIf { it >= now }
        }

        /** Upstream `AndroidNotificationTray.REMINDERS_CHANNEL_ID`. */
        const val CHANNEL_ID = "REMINDERS"
        const val EXTRA_HABIT = "habit"
        const val EXTRA_DATE = "date"
        private const val PREFS = "reminders"
        private const val KEY_ALARMS = "alarms"

        fun notificationId(habit: String): Int = habit.hashCode()

        fun createChannel(context: Context) {
            val manager = context.getSystemService(NotificationManager::class.java)
            manager.createNotificationChannel(
                NotificationChannel(
                    CHANNEL_ID,
                    context.getString(R.string.reminder),
                    NotificationManager.IMPORTANCE_DEFAULT,
                ),
            )
        }
    }
}
