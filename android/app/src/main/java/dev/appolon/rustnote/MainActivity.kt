package dev.appolon.rustnote

import android.Manifest
import android.app.Activity
import android.app.NativeActivity
import android.content.Intent
import android.content.pm.PackageManager
import android.content.res.Configuration
import android.database.ContentObserver
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import android.provider.Settings
import android.util.Log
import android.view.SurfaceHolder
import android.view.View
import android.window.SplashScreenView
import androidx.annotation.RequiresApi
import androidx.core.app.ActivityCompat
import androidx.core.content.ContextCompat
import androidx.core.view.ViewCompat
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import com.journeyapps.barcodescanner.ScanIntentResult
import com.journeyapps.barcodescanner.ScanOptions

/**
 * Hosts the Slint window. The Rust library draws everything.
 *
 * Kotlin adds what needs an Activity: the QR scanner, the permissions for the
 * camera and the notifications, the part of the window that system bars
 * cover, the delivery of the links that opened or resumed the activity, and
 * the animator duration scale that tells animations to go. It keeps the
 * splash of the system until the interface has drawn.
 *
 * Nothing here schedules work or reads the network at start: the first frame
 * depends on the app's own cache only.
 */
class MainActivity : NativeActivity() {

    /** Request of the scan in flight, if any. */
    private var scanRequest: Int? = null

    /**
     * Reports each change of the settings that rule motion and time to the
     * app, which reads them again. The animator duration scale is zero once
     * the developer options or the accessibility option Remove animations
     * remove animations. The two timeouts are what the accessibility
     * settings recommend for interfaces that time out.
     */
    private val motionSettings = object : ContentObserver(Handler(Looper.getMainLooper())) {
        override fun onChange(selfChange: Boolean) {
            NativeBridge.onMotionSettingChanged()
        }
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        // Before the native side starts in `super.onCreate`: the app reads the
        // system language as soon as its window exists.
        NativeBridge.attach(applicationContext)
        super.onCreate(savedInstanceState)
        // After the native side started: a report needs the app's event loop.
        watchMotionSettings()
        reportInsets()
        holdSplashUntilDrawn()
        deliver(intent)
    }

    override fun onDestroy() {
        contentResolver.unregisterContentObserver(motionSettings)
        super.onDestroy()
    }

    /**
     * The timeout keys are hidden constants of the SDK (the
     * `ACCESSIBILITY_*_UI_TIMEOUT_MS` of `Settings.Secure`), so their names
     * are written here. A system that renames them reports no timeout
     * change: the app then reads the timeout again at its next start.
     */
    private fun watchMotionSettings() {
        val scale = Settings.Global.getUriFor(Settings.Global.ANIMATOR_DURATION_SCALE)
        contentResolver.registerContentObserver(scale, false, motionSettings)
        for (key in listOf("accessibility_interactive_ui_timeout_ms", "accessibility_non_interactive_ui_timeout_ms")) {
            contentResolver.registerContentObserver(
                Settings.Secure.getUriFor(key),
                false,
                motionSettings,
            )
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        deliver(intent)
    }

    /**
     * The system switched dark mode, or changed the colours it draws from
     * the wallpaper. The manifest keeps the activity alive across these
     * changes, so the app is told instead of being restarted.
     */
    override fun onConfigurationChanged(newConfig: Configuration) {
        super.onConfigurationChanged(newConfig)
        NativeBridge.onConfigurationChanged()
        DebugHost.changed(this)
    }

    /** Hands the link the activity was started or resumed with to the app. */
    private fun deliver(intent: Intent) {
        intent.data?.toString()?.let(NativeBridge::onDeepLink)
        DebugHost.onLaunch(this, intent)
    }

    /** The copy of the splash of the system, from when the system hands it over until the interface has drawn. */
    private var splash: SplashScreenView? = null

    /**
     * Whether the interface drew its frames on the surface the window has
     * now. Until it has, the view root holds its passes back.
     */
    private var framesDrawn = false

    /**
     * When the view root lets its passes go whatever happened, in the
     * milliseconds of [SystemClock.uptimeMillis].
     */
    private var drawDeadline = Long.MAX_VALUE

    /**
     * Keeps the splash of the system until the interface has drawn.
     *
     * The interface draws through the surface of its window, which the
     * native activity takes over from the view tree: the view tree never
     * draws. The system takes its splash away when the window reports a
     * draw, and the view root reports one at its first pass over a new
     * surface, before anything is on that surface. In between the screen was
     * black, for most of a second on the emulator.
     *
     * So each pass of the view root is held while the interface has not drawn
     * its frames, which it asks [NativeBridge] at the pass. The splash then
     * goes straight onto the interface. A limit lets the passes go in any
     * case, so that an interface that fails to draw does not keep the splash.
     * Android 12 and newer also hand a copy of the splash over, which this
     * view tree would never draw: it is released with the passes.
     */
    private fun holdSplashUntilDrawn() {
        val observer = window.peekDecorView()?.viewTreeObserver ?: return
        observer.addOnPreDrawListener {
            if (framesDrawn) return@addOnPreDrawListener true
            val drawn = NativeBridge.framesDrawn()
            if (drawn || SystemClock.uptimeMillis() >= drawDeadline) releaseSplash(drawn)
            framesDrawn
        }
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) keepSplashCopy()
    }

    /**
     * Keeps the copy of the splash that the system hands over: without a
     * listener, the system would play its own exit over it.
     */
    @RequiresApi(Build.VERSION_CODES.S)
    private fun keepSplashCopy() {
        splashScreen.setOnExitAnimationListener { view ->
            if (framesDrawn) view.remove() else splash = view
        }
    }

    /**
     * The interface drew its frames, or the limit passed: the passes of the
     * view root go on, and the copy of the splash goes.
     */
    private fun releaseSplash(drawn: Boolean) {
        if (!drawn) Log.w(TAG, "The splash left before the interface drew")
        framesDrawn = true
        splash?.remove()
        splash = null
    }

    /**
     * The window got the surface the interface draws in. Nothing is on it
     * yet: the passes of the view root wait for the frames again.
     */
    override fun surfaceCreated(holder: SurfaceHolder) {
        super.surfaceCreated(holder)
        NativeBridge.onSurfaceCreated(holder.surface)
        framesDrawn = false
        drawDeadline = SystemClock.uptimeMillis() + DRAW_LIMIT
    }

    /** The window lost its surface: the frames Rust drew on it count for nothing now. */
    override fun surfaceDestroyed(holder: SurfaceHolder) {
        super.surfaceDestroyed(holder)
        NativeBridge.onSurfaceDestroyed()
    }

    /**
     * Reports the part of the window that system bars and the display cutout
     * cover. Android 15 and newer draw every window edge to edge, so the app
     * keeps its own content below the status bar and above the navigation
     * bar. The listener sits on the content view because Slint owns the one
     * of the decor view, and it returns the insets unconsumed, so Slint still
     * gets the keyboard.
     */
    private fun reportInsets() {
        WindowCompat.setDecorFitsSystemWindows(window, false)
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            window.isNavigationBarContrastEnforced = false
        }
        val content = findViewById<View>(android.R.id.content) ?: return
        ViewCompat.setOnApplyWindowInsetsListener(content) { _, insets ->
            val covered = WindowInsetsCompat.Type.displayCutout()
            val top = insets.getInsets(WindowInsetsCompat.Type.statusBars() or covered).top
            val bottom = insets.getInsets(WindowInsetsCompat.Type.navigationBars() or covered).bottom
            DebugHost.pad(this)
            NativeBridge.onSafeAreaChanged(top, bottom)
            insets
        }
        ViewCompat.requestApplyInsets(content)
    }

    /**
     * Android 13 and newer ask for the right to notify. The question comes
     * when a login first schedules the background sync, which is when the
     * notifications start, and never again after a refusal.
     */
    fun askNotificationPermission() {
        val granted = ContextCompat.checkSelfPermission(
            this,
            Manifest.permission.POST_NOTIFICATIONS,
        ) == PackageManager.PERMISSION_GRANTED
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU || granted) return

        val preferences = getPreferences(MODE_PRIVATE)
        if (preferences.getBoolean(KEY_NOTIFICATIONS_ASKED, false)) return
        preferences.edit().putBoolean(KEY_NOTIFICATIONS_ASKED, true).apply()
        ActivityCompat.requestPermissions(
            this,
            arrayOf(Manifest.permission.POST_NOTIFICATIONS),
            REQUEST_NOTIFICATIONS,
        )
    }

    /** Starts the QR scanner for Rust, which calls it on the Java main thread. */
    fun startScan(requestId: Int) {
        // One scan at a time: the one in flight ends as cancelled.
        scanRequest?.let { NativeBridge.onQrResult(it, null) }
        scanRequest = requestId
        val camera = ContextCompat.checkSelfPermission(this, Manifest.permission.CAMERA)
        if (camera == PackageManager.PERMISSION_GRANTED) {
            launchScanner()
        } else {
            ActivityCompat.requestPermissions(this, arrayOf(Manifest.permission.CAMERA), REQUEST_CAMERA)
        }
    }

    private fun launchScanner() {
        val options = ScanOptions()
            .setDesiredBarcodeFormats(ScanOptions.QR_CODE)
            .setOrientationLocked(true)
            .setBeepEnabled(false)
            .setPrompt(getString(R.string.qr_prompt))
        startActivityForResult(options.createScanIntent(this), REQUEST_SCAN)
    }

    override fun onRequestPermissionsResult(
        requestCode: Int,
        permissions: Array<out String>,
        grantResults: IntArray,
    ) {
        if (requestCode == REQUEST_CAMERA) {
            if (grantResults.firstOrNull() == PackageManager.PERMISSION_GRANTED) {
                launchScanner()
            } else {
                finishScan(null)
            }
            return
        }
        super.onRequestPermissionsResult(requestCode, permissions, grantResults)
    }

    override fun onActivityResult(requestCode: Int, resultCode: Int, data: Intent?) {
        if (requestCode == REQUEST_SCAN) {
            finishScan(ScanIntentResult.parseActivityResult(resultCode, data)?.contents)
            return
        }
        super.onActivityResult(requestCode, resultCode, data)
    }

    private fun finishScan(text: String?) {
        val requestId = scanRequest ?: return
        scanRequest = null
        NativeBridge.onQrResult(requestId, text)
    }

    companion object {
        private const val KEY_NOTIFICATIONS_ASKED = "notifications_asked"
        private const val REQUEST_SCAN = 41001
        private const val REQUEST_CAMERA = 41002
        private const val REQUEST_NOTIFICATIONS = 41003

        /** The longest the passes of the view root wait for the frames, in milliseconds. */
        private const val DRAW_LIMIT = 2_000L

        private const val TAG = "Rustnote"

        /** Entry of `Services::scan_qr_code`. */
        @JvmStatic
        fun scanQrCode(activity: Activity, requestId: Int) {
            val main = activity as? MainActivity
            if (main == null) {
                NativeBridge.onQrResult(requestId, null)
                return
            }
            main.startScan(requestId)
        }

        /** Entry of `Services::schedule_background_sync`, for the permission. */
        @JvmStatic
        fun requestNotificationPermission(activity: Activity) {
            (activity as? MainActivity)?.askNotificationPermission()
        }
    }
}
