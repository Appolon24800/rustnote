package dev.appolon.rustnote

import android.content.Context
import android.util.Log
import androidx.work.BackoffPolicy
import androidx.work.Constraints
import androidx.work.ExistingPeriodicWorkPolicy
import androidx.work.NetworkType
import androidx.work.PeriodicWorkRequest
import androidx.work.PeriodicWorkRequestBuilder
import androidx.work.WorkManager
import androidx.work.Worker
import androidx.work.WorkerParameters
import java.util.concurrent.TimeUnit

/**
 * Refreshes the data in the background.
 *
 * Rust schedules the worker after a successful login, with the interval the
 * user chose. The schedule outlives the process: WorkManager keeps it in its
 * own database and sets it again after a boot. The system settings, battery
 * savers and Doze decide when a run really happens.
 *
 * WorkManager starts on demand, when the first schedule is asked for. A
 * process that only shows the interface never opens its database.
 */
class SyncWorker(context: Context, parameters: WorkerParameters) : Worker(context, parameters) {

    override fun doWork(): Result {
        NativeBridge.attach(applicationContext)
        return try {
            when (NativeBridge.nativeSync()) {
                NativeBridge.SYNC_RETRY -> Result.retry()
                NativeBridge.SYNC_FAILED -> Result.failure()
                else -> Result.success()
            }
        } catch (error: RuntimeException) {
            Log.e(TAG, "the native sync failed", error)
            Result.retry()
        }
    }

    companion object {
        private const val TAG = "Rustnote"
        private const val WORK_NAME = "sync"
        /** The system runs periodic work no more often. */
        private val MIN_INTERVAL = TimeUnit.MINUTES.toMillis(15)

        /**
         * Schedules the periodic sync, at best every `intervalMillis`. A new
         * interval replaces the old one and the period starts again from
         * now.
         */
        @JvmStatic
        fun schedule(context: Context, intervalMillis: Long) {
            val interval = TimeUnit.MILLISECONDS.toMinutes(intervalMillis.coerceAtLeast(MIN_INTERVAL))
            val request: PeriodicWorkRequest = PeriodicWorkRequestBuilder<SyncWorker>(
                interval,
                TimeUnit.MINUTES,
            )
                .setConstraints(
                    Constraints.Builder().setRequiredNetworkType(NetworkType.CONNECTED).build(),
                )
                .setBackoffCriteria(BackoffPolicy.EXPONENTIAL, 15, TimeUnit.MINUTES)
                .build()
            WorkManager.getInstance(context).enqueueUniquePeriodicWork(
                WORK_NAME,
                ExistingPeriodicWorkPolicy.CANCEL_AND_REENQUEUE,
                request,
            )
        }

        /** Stops the periodic sync, when the last account is removed. */
        @JvmStatic
        fun cancel(context: Context) {
            WorkManager.getInstance(context).cancelUniqueWork(WORK_NAME)
        }
    }
}
