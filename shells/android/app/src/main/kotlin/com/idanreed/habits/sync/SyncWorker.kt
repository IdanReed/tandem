package com.idanreed.habits.sync

import android.content.Context
import androidx.work.Constraints
import androidx.work.CoroutineWorker
import androidx.work.ExistingPeriodicWorkPolicy
import androidx.work.NetworkType
import androidx.work.PeriodicWorkRequestBuilder
import androidx.work.WorkManager
import androidx.work.WorkerParameters
import com.idanreed.habits.HabitsApp
import com.idanreed.habits.shared.AppEvent
import com.idanreed.habits.shared.Event
import com.idanreed.habits.shared.SyncStateVm
import java.util.concurrent.TimeUnit
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.withTimeoutOrNull

/**
 * Background sync (docs/core.md, "Sync"): every 15 minutes while online,
 * WorkManager wakes the process and sends `AppEvent::SyncRequested`. The core
 * decides whether a round runs (signed in, none in flight; a request made
 * before it has loaded waits for the load); this worker only keeps the
 * process alive until the round settles.
 */
class SyncWorker(context: Context, params: WorkerParameters) : CoroutineWorker(context, params) {
    override suspend fun doWork(): Result {
        val core = (applicationContext as HabitsApp).core
        core.update(Event.App(AppEvent.SyncRequested))
        // `LOADING` until the core has read the stored session.
        val loaded =
            withTimeoutOrNull(20_000) { core.view.first { it.sync.state != SyncStateVm.LOADING } } ?: return Result.retry()
        if (!loaded.sync.signedIn) return Result.success()
        // The round's state arrives with the next render; then wait for it to end.
        withTimeoutOrNull(3_000) { core.view.first { it.sync.state == SyncStateVm.SYNCING } }
        withTimeoutOrNull(120_000) { core.view.first { it.sync.state != SyncStateVm.SYNCING } }
        return Result.success()
    }

    companion object {
        private const val NAME = "habits-sync"

        fun schedule(context: Context) {
            val request =
                PeriodicWorkRequestBuilder<SyncWorker>(15, TimeUnit.MINUTES)
                    .setConstraints(Constraints.Builder().setRequiredNetworkType(NetworkType.CONNECTED).build())
                    .build()
            WorkManager.getInstance(context).enqueueUniquePeriodicWork(NAME, ExistingPeriodicWorkPolicy.KEEP, request)
        }
    }
}
