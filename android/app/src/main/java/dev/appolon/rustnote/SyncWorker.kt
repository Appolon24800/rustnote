package dev.appolon.rustnote

import android.content.Context
import android.util.Log
import androidx.work.BackoffPolicy
import androidx.work.Constraints
import androidx.work.ExistingPeriodicWorkPolicy
import androidx.work.NetworkType
import androidx.work.PeriodicWorkRequestBuilder
import androidx.work.WorkManager
import androidx.work.Worker
import androidx.work.WorkerParameters
import java.util.concurrent.TimeUnit

/**
 * Refreshes the data in the background, every fifteen minutes at best.
 *
 * A successful login schedules the sync. The wish outlives the process, so
 * the boot receiver can schedule it again. The system settings, battery
 * savers and Doze decide when a run really happens.
 */
class SyncWorker(context: Context, parameters: WorkerParameters) : Worker(context, parameters) {

    override fun doWork(): Result {
        NativeBridge.attach(applicationContext)
        return try {
            if (NativeBridge.nativeSync()) Result.success() else Result.retry()
        } catch (error: RuntimeException) {
            Log.e(TAG, "the native sync failed", error)
            Result.retry()
        }
    }

    companion object {
        private const val TAG = "Rustnote"
        private const val WORK_NAME = "sync"
        private const val PREFERENCES = "sync"
        private const val KEY_WANTED = "wanted"
        private const val MINUTES = 15L

        /**
         * Schedules the periodic sync. Called from Rust after a successful
         * login. Repeated calls keep the schedule that is already in place.
         */
        @JvmStatic
        fun schedule(context: Context) {
            context.getSharedPreferences(PREFERENCES, Context.MODE_PRIVATE)
                .edit().putBoolean(KEY_WANTED, true).apply()
            enqueue(context)
        }

        /** Stops the periodic sync, at logout. */
        @JvmStatic
        fun cancel(context: Context) {
            context.getSharedPreferences(PREFERENCES, Context.MODE_PRIVATE)
                .edit().putBoolean(KEY_WANTED, false).apply()
            WorkManager.getInstance(context).cancelUniqueWork(WORK_NAME)
        }

        /** Schedules the sync again after a boot, when a login asked for it. */
        @JvmStatic
        fun scheduleIfWanted(context: Context) {
            val wanted = context.getSharedPreferences(PREFERENCES, Context.MODE_PRIVATE)
                .getBoolean(KEY_WANTED, false)
            if (wanted) enqueue(context)
        }

        private fun enqueue(context: Context) {
            val request = PeriodicWorkRequestBuilder<SyncWorker>(MINUTES, TimeUnit.MINUTES)
                .setConstraints(
                    Constraints.Builder().setRequiredNetworkType(NetworkType.CONNECTED).build(),
                )
                .setBackoffCriteria(BackoffPolicy.EXPONENTIAL, MINUTES, TimeUnit.MINUTES)
                .build()
            WorkManager.getInstance(context)
                .enqueueUniquePeriodicWork(WORK_NAME, ExistingPeriodicWorkPolicy.KEEP, request)
        }
    }
}
