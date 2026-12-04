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

    /**
     * Hands over the application context. Called once per process before any
     * other method, by the activity or by the first worker, whichever starts
     * the process.
     */
    external fun attach(context: Context)

    /** Runs one background sync. `false` asks WorkManager to run it again later. */
    external fun nativeSync(): Boolean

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

    /** Debug builds only: runs a service probe and logs what came back. */
    external fun probe(spec: String): String
}
