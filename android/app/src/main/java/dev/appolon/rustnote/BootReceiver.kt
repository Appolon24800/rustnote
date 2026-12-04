package dev.appolon.rustnote

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent

/**
 * Schedules the background sync again after the device started, when a login
 * asked for it.
 */
class BootReceiver : BroadcastReceiver() {

    override fun onReceive(context: Context, intent: Intent) {
        if (intent.action != Intent.ACTION_BOOT_COMPLETED) return
        SyncWorker.scheduleIfWanted(context.applicationContext)
    }
}
