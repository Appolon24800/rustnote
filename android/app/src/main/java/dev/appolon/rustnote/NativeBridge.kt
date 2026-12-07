package dev.appolon.rustnote

import android.content.Context
import android.view.Surface

/**
 * The native methods of `librustnote.so`.
 *
 * Kotlin reaches the app through this object, and the app reports back
 * through its methods. Nothing here keeps state. A debug build has the
 * probes and the account entry in `NativeDebug`.
 */
object NativeBridge {
    init {
        System.loadLibrary("rustnote")
    }

    /** The work of a sync is done until the next period. */
    const val SYNC_DONE: Int = 0
    /** The network or the server stopped the sync; WorkManager runs it again. */
    const val SYNC_RETRY: Int = 1
    /** A store or an account is unusable; running again changes nothing. */
    const val SYNC_FAILED: Int = 2

    /**
     * Hands over the application context. Called once per process before any
     * other method, by the activity or by the first worker, whichever starts
     * the process.
     */
    external fun attach(context: Context)

    /** Runs one background sync. Returns `SYNC_DONE`, `SYNC_RETRY` or `SYNC_FAILED`. */
    external fun nativeSync(): Int

    /** Ends the scan that Rust started under `requestId`. `content` is null
     * when the user backed out or the camera was refused.
     */
    external fun onQrResult(requestId: Int, content: String?)

    /** The portal sign-in reached its callback page and read the handoff there. */
    const val PORTAL_DONE: Int = 0

    /** The user closed the browser before the callback page handed over a sign-in. */
    const val PORTAL_CLOSED: Int = 1

    /** The sign-in did not reach the callback page in the time given. */
    const val PORTAL_TIMED_OUT: Int = 2

    /** The device has no WebView, or the browser could not open. */
    const val PORTAL_UNAVAILABLE: Int = 3

    /** The browser could not run the transaction: it refused the request, a
     * cookie was not stored, or the page renderer ended.
     */
    const val PORTAL_FAILED: Int = 4

    /**
     * Ends the portal sign-in that Rust started under `requestId`. `code` is
     * one of the `PORTAL_*` constants. `PORTAL_DONE` carries the page the
     * handoff was read on, the cookies of that page and the handoff; the
     * other codes carry nothing. `reason` names a `PORTAL_FAILED` outcome in
     * the words of this application, never of a page.
     */
    external fun onPortalResult(
        requestId: Int,
        code: Int,
        url: String?,
        cookies: String?,
        handoff: String?,
        reason: String?,
    )

    /** Reports a link the activity was asked to open, such as `rustnote://grades`. */
    external fun onDeepLink(url: String?)

    /** Reports that the system switched dark mode or its wallpaper colours. */
    external fun onConfigurationChanged()

    /**
     * Reports what the window insets cover: [top] pixels of status bar and
     * [bottom] pixels of navigation bar. The app keeps its content out of
     * them.
     */
    external fun onSafeAreaChanged(top: Int, bottom: Int)

    /**
     * Reports a change of the settings that rule motion and time: the
     * animator duration scale, which the developer options and the
     * accessibility option Remove animations set, or the timeouts the
     * accessibility settings recommend. The app reads both again.
     */
    external fun onMotionSettingChanged()

    /**
     * Reports that the window got [surface], the surface the interface draws
     * in, or lost it. The splash of the system waits until the interface drew
     * on the surface the window has.
     */
    external fun onSurfaceCreated(surface: Surface)
    external fun onSurfaceDestroyed()

    /** Whether the interface drew its frames on the surface the window has. */
    external fun framesDrawn(): Boolean
}
