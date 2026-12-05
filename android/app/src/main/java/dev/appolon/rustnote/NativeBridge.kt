package dev.appolon.rustnote

import android.content.Context

/**
 * The native methods of `librustnote.so`.
 *
 * Kotlin reaches the app through this object, and the app reports back
 * through its methods. Nothing here keeps state.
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

    /**
     * Ends the scan that Rust started under `requestId`. `content` is null
     * when the user backed out or the camera was refused.
     */
    external fun onQrResult(requestId: Int, content: String?)

    /**
     * Ends the browser session that Rust started under `requestId`. `url` is
     * null when the browser closed before the page under the stop prefix
     * loaded.
     */
    external fun onBrowserResult(requestId: Int, url: String?, cookies: String?)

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

    /** Debug builds only: runs a service probe and logs what came back. */
    external fun probe(spec: String): String
}
