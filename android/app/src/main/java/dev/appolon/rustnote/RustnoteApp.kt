package dev.appolon.rustnote

import android.app.Application
import androidx.work.Configuration

/**
 * The application, for the on-demand start of WorkManager: its default
 * initializer is off in the manifest, and the first schedule asks this
 * class for its configuration. A process that only shows the interface
 * never opens the database of WorkManager.
 */
class RustnoteApp : Application(), Configuration.Provider {
    override val workManagerConfiguration: Configuration
        get() = Configuration.Builder().build()
}
