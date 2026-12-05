package dev.appolon.rustnote

import android.content.Intent

/** The release build runs no probe and pads nothing. */
internal object DebugHost {
    fun onLaunch(activity: MainActivity, intent: Intent) {}

    fun pad(activity: MainActivity) {}

    fun changed(activity: MainActivity) {}
}
