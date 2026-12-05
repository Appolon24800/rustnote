package dev.appolon.rustnote

/**
 * The native methods that only a debug build has: the probes of the Rust
 * library and the account entry of [DebugAccountReceiver]. The release
 * library does not define them.
 */
internal object NativeDebug {
    init {
        System.loadLibrary("rustnote")
    }

    /** Starts a service probe. The Rust library logs what came back. */
    external fun probe(spec: String)

    /**
     * Saves an account through the account manager of the data layer, over
     * the secret store and the cache of the app, and schedules the periodic
     * sync. Returns what was saved, or why nothing was.
     */
    external fun addAccount(address: String, space: String, login: String, password: String): String
}
