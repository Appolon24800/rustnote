package dev.appolon.rustnote

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.util.Log
import kotlin.concurrent.thread

/**
 * Debug builds only: saves an account and starts its background sync, for a
 * build whose interface cannot sign in yet.
 *
 * The account takes the path of a sign-in from the interface: the account
 * manager of the data layer over the secret store and the cache of the app.
 * The periodic sync is scheduled with it, and WorkManager runs a new
 * periodic work at once: that first run saves what the instance returns.
 * `docs/BUILD-ANDROID.md` gives the command.
 */
class DebugAccountReceiver : BroadcastReceiver() {

    override fun onReceive(context: Context, intent: Intent) {
        if (intent.action != ACTION) return
        // The account is saved off the main thread, in the time `goAsync`
        // gives this receiver.
        val pending = goAsync()
        NativeBridge.attach(context.applicationContext)
        thread(name = "debug-account") {
            try {
                val saved = NativeDebug.addAccount(
                    intent.getStringExtra(EXTRA_ADDRESS).orEmpty(),
                    intent.getStringExtra(EXTRA_SPACE).orEmpty(),
                    intent.getStringExtra(EXTRA_IDENTIFIANT).orEmpty(),
                    intent.getStringExtra(EXTRA_PASSWORD).orEmpty(),
                )
                intent.removeExtra(EXTRA_PASSWORD)
                Log.i(TAG, "debug account: $saved")
            } finally {
                pending.finish()
            }
        }
    }

    companion object {
        private const val TAG = "Rustnote"
        const val ACTION = "dev.appolon.rustnote.DEBUG_ACCOUNT"
        private const val EXTRA_ADDRESS = "address"
        private const val EXTRA_SPACE = "space"
        private const val EXTRA_IDENTIFIANT = "identifiant"
        private const val EXTRA_PASSWORD = "password"
    }
}
