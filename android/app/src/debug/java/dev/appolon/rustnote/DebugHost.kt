package dev.appolon.rustnote

import android.content.Intent
import android.os.Build
import android.util.Log
import android.view.Gravity
import android.view.WindowInsets
import androidx.annotation.RequiresApi

/**
 * What only a debug build does at the window: the service probes of the
 * Rust library, and the padding that stands in for the interface until it
 * applies the safe area. The release build has an empty [DebugHost].
 * `docs/BUILD-ANDROID.md` lists the probes.
 */
internal object DebugHost {
    private const val TAG = "Rustnote"

    /** Action of an intent that starts a probe. */
    private const val ACTION_PROBE = "dev.appolon.rustnote.PROBE"
    private const val EXTRA_PROBE = "probe"

    /** The probe that pads the window instead of calling into Rust. */
    private const val PADDING = "padding"

    /** Set by the `padding` probe, until the process ends. */
    private var padding = false

    /** Runs the probe the activity was started or resumed with, if any. */
    fun onLaunch(activity: MainActivity, intent: Intent) {
        if (intent.action != ACTION_PROBE) return
        val spec = intent.getStringExtra(EXTRA_PROBE) ?: return
        if (spec == PADDING) {
            padding = true
            pad(activity)
        } else {
            Log.i(TAG, NativeBridge.probe(spec))
        }
    }

    /**
     * Keeps the window below the status bar and above the navigation bar,
     * the result the interface gets with `Services::safe_area_top()` and
     * `Services::safe_area_bottom()`. The Rust library draws into the
     * surface of the whole window, so a padding of the views moves nothing:
     * the window is made smaller than the display instead. The system then
     * draws the bars around it, in black.
     */
    fun pad(activity: MainActivity) {
        if (!padding || Build.VERSION.SDK_INT < Build.VERSION_CODES.R) return
        padOfMaximumWindow(activity)
    }

    /** Called after a rotation or another change of the configuration. */
    fun changed(activity: MainActivity) {
        pad(activity)
    }

    /// The insets of the largest window the display gives, whatever the
    /// size of this one: a window that already clears the bars reports none.
    @RequiresApi(Build.VERSION_CODES.R)
    private fun padOfMaximumWindow(activity: MainActivity) {
        val metrics = activity.windowManager.maximumWindowMetrics
        val covered = metrics.windowInsets.getInsets(
            WindowInsets.Type.systemBars() or WindowInsets.Type.displayCutout(),
        )
        if (covered == android.graphics.Insets.NONE) return
        val display = metrics.bounds
        val window = activity.window
        window.setGravity(Gravity.TOP or Gravity.LEFT)
        window.setLayout(
            display.width() - covered.left - covered.right,
            display.height() - covered.top - covered.bottom,
        )
        window.attributes = window.attributes.apply {
            x = covered.left
            y = covered.top
        }
    }
}
