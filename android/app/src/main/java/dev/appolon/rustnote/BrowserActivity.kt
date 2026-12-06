package dev.appolon.rustnote

import android.annotation.SuppressLint
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.view.View
import android.webkit.CookieManager
import android.webkit.GeolocationPermissions
import android.webkit.PermissionRequest
import android.webkit.RenderProcessGoneDetail
import android.webkit.WebChromeClient
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebSettings
import android.webkit.WebStorage
import android.webkit.WebView
import android.webkit.WebViewClient
import android.widget.ProgressBar
import android.widget.Toolbar
import androidx.activity.ComponentActivity
import androidx.activity.OnBackPressedCallback
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat
import org.json.JSONException
import org.json.JSONObject
import org.json.JSONTokener
import java.io.ByteArrayInputStream
import java.time.Instant
import java.time.ZoneOffset
import java.time.format.DateTimeFormatter
import java.util.Locale

/**
 * In-app browser of the portal sign-ins: the school portal (ENT) of an
 * instance that delegates its login to it.
 *
 * [open] starts one transaction, which [EXTRA_REQUEST] carries as JSON:
 *
 * ```json
 * {"cookies": [{"url": "https://host/pronote/", "name": "...", "value": "...", "max_age": 300}],
 *  "url": "https://host/pronote/mobile.eleve.html?fd=1",
 *  "callback": "https://host/pronote/mobile.eleve.html",
 *  "timeout_ms": 300000}
 * ```
 *
 * The browser empties its profile, sets the cookies, opens `url` and reads
 * the handoff of the page while its address is `callback`: same HTTPS
 * origin and exact path, whatever the query is. When the page exposes a
 * handoff, or when the transaction ends another way, it empties the profile
 * again and reports to Rust, once the cookies are gone.
 *
 * A window the system closes for good is a sign-in the user gave up. One it
 * creates again, after a change it does not handle itself, runs the
 * transaction over under the same request, which keeps waiting in Rust.
 *
 * The user signs in on the pages of the portal. Nothing of that reaches
 * Rust but the handoff of `callback`, and the profile keeps nothing of the
 * portal: its cookies, its storage and its cache are removed at both ends
 * of the transaction.
 *
 * The page gets nothing of the device: no file or content access, no popup
 * and no second window, no position, camera, microphone or other permission,
 * no download. Nothing loads that is not HTTPS, not even a redirect a server
 * sends or a script a page pulls in.
 */
class BrowserActivity : ComponentActivity() {
    private var webView: WebView? = null
    private var toolbar: Toolbar? = null
    private var progress: ProgressBar? = null
    private val handler = Handler(Looper.getMainLooper())
    private var requestId = 0
    private var transaction: Transaction? = null

    /** Set once the transaction ended: nothing runs for it after that. */
    private var ended = false

    /** The outcome, from the end of the transaction until Rust has it. */
    private var outcome: Outcome? = null

    /** The main frame shows the callback page. The handoff is read there only. */
    private var onCallback = false

    /** Reads of the callback page so far, to space them out. */
    private var reads = 0

    private val poll: Runnable = Runnable { readHandoff() }
    private val timeOut: Runnable = Runnable { end(Outcome.TimedOut) }

    /** Gives Rust the outcome once the cookies of the profile are gone. */
    private val delivery: Runnable = Runnable { deliver() }

    /** How a transaction ended. */
    private sealed interface Outcome {
        /** The callback page exposed a handoff. */
        data class Done(val url: String, val cookies: String, val handoff: String) : Outcome

        /** The user closed the browser before that. */
        data object Closed : Outcome

        /** The callback page exposed nothing in the time given. */
        data object TimedOut : Outcome

        /** The device has no WebView, or it could not start. */
        data object Unavailable : Outcome

        /** The transaction could not run. `reason` is the application's own text. */
        data class Failed(val reason: String) : Outcome
    }

    /** The transaction, checked. */
    private class Transaction(
        val url: String,
        val callback: Callback,
        val cookies: List<Cookie>,
        val timeoutMillis: Long,
    )

    /** A cookie to set, with the address it is bound to and its `Set-Cookie` line. */
    private class Cookie(val url: String, val header: String)

    /**
     * The address the sign-in ends on. Its query and fragment are dropped:
     * the page is recognised by its scheme, its authority and its path.
     */
    private class Callback private constructor(
        val value: String,
        val authority: String,
        val path: String,
    ) {
        fun matches(address: Uri?): Boolean {
            val host = address?.host
            if (address == null || host.isNullOrEmpty() ||
                !address.scheme.equals("https", ignoreCase = true) || address.userInfo != null
            ) {
                return false
            }
            return authority(address, host) == this.authority && Uri.decode(address.encodedPath ?: "") == path
        }

        /**
         * The script that reads the handoff. It checks the address of the
         * page it runs on itself, so a page that moved on between the check
         * of the activity and the read exposes nothing.
         */
        fun handoff(): String =
            "(function(){try{var u=new URL(location.href);" +
                "if(u.protocol!==${JSONObject.quote("https:")}||" +
                "u.host!==${JSONObject.quote(authority)}||" +
                "decodeURIComponent(u.pathname)!==${JSONObject.quote(path)})return '';" +
                "return window.loginState?JSON.stringify(window.loginState):'';" +
                "}catch(e){return '';}})()"

        companion object {
            /** The callback of an address over HTTPS, with a host; `null` for any other. */
            fun of(address: String): Callback? = try {
                val uri = Uri.parse(address)
                val host = uri.host
                if (!uri.scheme.equals("https", ignoreCase = true) || host.isNullOrEmpty() || uri.userInfo != null) {
                    null
                } else {
                    Callback(address, authority(uri, host), Uri.decode(uri.encodedPath ?: ""))
                }
            } catch (error: RuntimeException) {
                null
            }

            /** The authority as the page's own `URL` gives it: the host in lower case, and the port unless it is the one of HTTPS. */
            private fun authority(uri: Uri, host: String): String {
                val bare = host.lowercase(Locale.ROOT).let { if (it.contains(':')) "[$it]" else it }
                val port = uri.port
                return if (port == -1 || port == 443) bare else "$bare:$port"
            }
        }
    }

    @SuppressLint("SetJavaScriptEnabled")
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        requestId = intent.getIntExtra(EXTRA_REQUEST_ID, 0)
        // A transaction starts over when the activity is created again: the
        // pages and the time of the earlier one are gone. Rust keeps waiting
        // under the same request, since a window it saw close reports once.
        val request = intent.getStringExtra(EXTRA_REQUEST)?.let(::read)
        if (request == null) {
            end(Outcome.Failed("the request is not a portal sign-in"))
            finish()
            return
        }
        transaction = request
        try {
            setContentView(R.layout.activity_browser)
        } catch (error: Exception) {
            // No WebView package on the device: the view cannot exist.
            end(Outcome.Unavailable)
            finish()
            return
        }
        toolbar = findViewById(R.id.toolbar)
        toolbar?.setNavigationOnClickListener { end(Outcome.Closed) }
        keepOutOfSystemBars()
        progress = findViewById(R.id.progress)
        val view = findViewById<WebView>(R.id.web_view)
        webView = view
        with(view.settings) {
            // The portals are web applications: without scripts, no login.
            javaScriptEnabled = true
            domStorageEnabled = true
            allowFileAccess = false
            allowContentAccess = false
            setSupportZoom(false)
            setGeolocationEnabled(false)
            // One window, the one on screen: a page opens no popup and no other app.
            setSupportMultipleWindows(false)
            javaScriptCanOpenWindowsAutomatically = false
            // Nothing of a page loads over plain HTTP either.
            mixedContentMode = WebSettings.MIXED_CONTENT_NEVER_ALLOW
        }
        // A page downloads nothing.
        view.setDownloadListener { _, _, _, _, _ -> }
        view.webViewClient = object : WebViewClient() {
            override fun shouldOverrideUrlLoading(
                view: WebView,
                request: WebResourceRequest,
            ): Boolean {
                // HTTPS pages load. Everything else is cancelled before it
                // starts: plain HTTP, files, and the addresses that open another app.
                return !request.url.scheme.equals("https", ignoreCase = true)
            }

            override fun shouldInterceptRequest(
                view: WebView,
                request: WebResourceRequest,
            ): WebResourceResponse? =
                // This one sees what the other does not: a page a server
                // redirects to plain HTTP, and a script or an image a page
                // pulls in over it. An empty answer stands in for the load.
                if (request.url.scheme.equals("http", ignoreCase = true)) {
                    WebResourceResponse("text/plain", "utf-8", ByteArrayInputStream(ByteArray(0)))
                } else {
                    null
                }

            override fun onPageStarted(view: WebView, url: String?, favicon: android.graphics.Bitmap?) {
                // A page the portal sends over plain HTTP, with a redirect or
                // a form, ends the sign-in: its load stops, and nothing of it
                // is shown or read.
                if (Uri.parse(url ?: "").scheme.equals("http", ignoreCase = true)) {
                    end(Outcome.Failed("the portal left the secure connection"))
                    return
                }
                // The handoff is read on the callback page only: leaving it ends the reads.
                onCallback = transaction?.callback?.matches(url?.let(Uri::parse)) == true
                if (!onCallback) {
                    handler.removeCallbacks(poll)
                }
            }

            override fun onPageFinished(view: WebView, url: String?) {
                // The same page, when it started before the activity could
                // see it: a redirect the server answers.
                if (Uri.parse(url ?: "").scheme.equals("http", ignoreCase = true)) {
                    end(Outcome.Failed("the portal left the secure connection"))
                    return
                }
                toolbar?.title = view.title?.takeIf { it.isNotBlank() } ?: url
                if (transaction?.callback?.matches(Uri.parse(view.url ?: url ?: "")) == true) {
                    reads = 0
                    handler.removeCallbacks(poll)
                    handler.post(poll)
                }
            }

            override fun onRenderProcessGone(
                view: WebView,
                detail: RenderProcessGoneDetail,
            ): Boolean {
                // The WebView is not used again from here.
                webView = null
                end(Outcome.Failed("the page renderer ended"))
                view.destroy()
                return true
            }
        }
        view.webChromeClient = object : WebChromeClient() {
            override fun onProgressChanged(view: WebView, newProgress: Int) {
                progress?.let { bar ->
                    bar.progress = newProgress
                    bar.visibility = if (newProgress >= 100) View.INVISIBLE else View.VISIBLE
                }
            }

            /** No page learns where the device is. */
            override fun onGeolocationPermissionsShowPrompt(
                origin: String?,
                callback: GeolocationPermissions.Callback?,
            ) {
                callback?.invoke(origin, false, false)
            }

            /** No page gets the camera, the microphone or any other permission. */
            override fun onPermissionRequest(request: PermissionRequest?) {
                request?.deny()
            }

            /** No page opens a file chooser. */
            override fun onShowFileChooser(
                webView: WebView?,
                filePathCallback: android.webkit.ValueCallback<Array<Uri>?>?,
                fileChooserParams: FileChooserParams?,
            ): Boolean = false
        }

        // Back follows the history of the portal. A second press leaves it.
        onBackPressedDispatcher.addCallback(this, object : OnBackPressedCallback(true) {
            override fun handleOnBackPressed() {
                val view = webView
                if (view != null && view.canGoBack()) {
                    view.goBack()
                } else {
                    end(Outcome.Closed)
                }
            }
        })

        // Nothing of an earlier sign-in remains, then the cookies are in
        // place before the first page asks for them.
        clearProfile { setCookies(request, 0) }
    }

    /** Reads the transaction Rust sends. `null` when it is not one the browser can run. */
    private fun read(spec: String): Transaction? = try {
        val document = JSONObject(spec)
        val url = document.getString("url")
        val callback = Callback.of(document.getString("callback"))
        val timeout = document.getLong("timeout_ms")
        val cookies = document.getJSONArray("cookies")
        val page = Uri.parse(url)
        val bound = cookies.length() <= MAX_COOKIES
        if (callback == null || !bound || timeout <= 0 ||
            !page.scheme.equals("https", ignoreCase = true) || page.host.isNullOrEmpty()
        ) {
            null
        } else {
            val list = (0 until cookies.length()).map { index ->
                cookie(cookies.getJSONObject(index)) ?: return null
            }
            Transaction(url, callback, list, timeout)
        }
    } catch (error: JSONException) {
        null
    }

    /** The cookie of an entry, or `null` when the browser cannot store it. */
    private fun cookie(entry: JSONObject): Cookie? = try {
        val url = entry.getString("url")
        val name = entry.getString("name")
        val value = entry.getString("value")
        val maxAge = if (entry.has("max_age")) entry.getLong("max_age") else -1L
        val bound = Uri.parse(url)
        if (!bound.scheme.equals("https", ignoreCase = true) || bound.host.isNullOrEmpty() ||
            bound.userInfo != null || !cookieName(name) || !cookieValue(value) ||
            maxAge < -1 || maxAge > MAX_AGE_SECONDS
        ) {
            null
        } else {
            val header = StringBuilder(name).append('=').append(value)
            if (maxAge >= 0) {
                val expiry = Instant.ofEpochMilli(System.currentTimeMillis() + maxAge * 1000)
                header.append("; Expires=")
                    .append(DateTimeFormatter.RFC_1123_DATE_TIME.format(expiry.atOffset(ZoneOffset.UTC)))
            }
            // The pages are over HTTPS, so the cookies never travel without it.
            header.append("; Secure")
            Cookie(url, header.toString())
        }
    } catch (error: JSONException) {
        null
    }

    private fun setCookies(request: Transaction, index: Int) {
        if (ended) return
        val view = webView ?: return end(Outcome.Unavailable)
        if (index == request.cookies.size) {
            handler.postDelayed(timeOut, request.timeoutMillis)
            view.loadUrl(request.url)
            return
        }
        val cookie = request.cookies[index]
        CookieManager.getInstance().setCookie(cookie.url, cookie.header) { stored ->
            // The cookie is in place before the next one, and before the page.
            if (stored == true) {
                setCookies(request, index + 1)
            } else {
                end(Outcome.Failed("a cookie of the sign-in was not stored"))
            }
        }
    }

    /** Reads the handoff, on the callback page only. */
    private fun readHandoff() {
        val view = webView ?: return
        val callback = transaction?.callback ?: return
        if (ended || !onCallback || !callback.matches(view.url?.let(Uri::parse))) return
        reads += 1
        view.evaluateJavascript(callback.handoff()) { encoded -> received(encoded) }
    }

    private fun received(encoded: String?) {
        if (ended) return
        val request = transaction ?: return
        val text = exposed(encoded)
        val shown = webView?.url
        if (text.isEmpty()) {
            // The page has not signed in yet. Read again while it stays the callback page.
            val interval = if (reads < QUICK_READS) QUICK_INTERVAL_MS else SLOW_INTERVAL_MS
            handler.postDelayed(poll, interval)
            return
        }
        // The script checked the address of its page. The page on screen
        // may have moved on since, so the cookies are those of the callback.
        val url = shown?.takeIf { request.callback.matches(Uri.parse(it)) } ?: request.callback.value
        val cookies = CookieManager.getInstance().getCookie(url) ?: ""
        end(Outcome.Done(url, cookies, text))
    }

    /** The text a read returned: empty when the page exposed nothing, or more than a handoff. */
    private fun exposed(encoded: String?): String {
        if (encoded == null || encoded.length > HANDOFF_LIMIT) return ""
        return try {
            JSONTokener(encoded).nextValue() as? String ?: ""
        } catch (error: JSONException) {
            ""
        }
    }

    /**
     * Removes what the profile holds: cookies, storage, cache, form data and
     * history. `next` runs once the cookies are gone and that empty jar is
     * written out.
     */
    private fun clearProfile(next: Runnable?) {
        try {
            webView?.let { view ->
                view.clearCache(true)
                view.clearFormData()
                view.clearHistory()
            }
            WebStorage.getInstance().deleteAllData()
            val cookies = CookieManager.getInstance()
            cookies.removeAllCookies {
                // The removal stays in memory until it is written. A profile
                // that outlives the process holds no cookie of a portal.
                cookies.flush()
                next?.run()
            }
        } catch (error: RuntimeException) {
            // Without a WebView stack there is no profile to empty.
            next?.run()
        }
    }

    /**
     * Ends the transaction. The page stops, the profile is emptied again,
     * and Rust gets the outcome once the cookies are gone. The report leaves
     * without them when their removal does not answer in [CLEAR_LIMIT_MS].
     */
    private fun end(outcome: Outcome) {
        if (ended) return
        ended = true
        this.outcome = outcome
        handler.removeCallbacks(poll)
        handler.removeCallbacks(timeOut)
        webView?.stopLoading()
        clearProfile { deliver() }
        handler.postDelayed(delivery, CLEAR_LIMIT_MS)
    }

    /** Gives Rust the outcome a transaction ended with, and closes. */
    private fun deliver() {
        handler.removeCallbacks(delivery)
        val outcome = this.outcome ?: return
        this.outcome = null
        report(outcome)
    }

    /** Reports `outcome` to Rust and closes. */
    private fun report(outcome: Outcome) {
        val code = when (outcome) {
            is Outcome.Done -> NativeBridge.PORTAL_DONE
            Outcome.Closed -> NativeBridge.PORTAL_CLOSED
            Outcome.TimedOut -> NativeBridge.PORTAL_TIMED_OUT
            Outcome.Unavailable -> NativeBridge.PORTAL_UNAVAILABLE
            is Outcome.Failed -> NativeBridge.PORTAL_FAILED
        }
        NativeBridge.onPortalResult(
            requestId,
            code,
            (outcome as? Outcome.Done)?.url,
            (outcome as? Outcome.Done)?.cookies,
            (outcome as? Outcome.Done)?.handoff,
            (outcome as? Outcome.Failed)?.reason,
        )
        finish()
    }

    /**
     * Android 15 and newer draw the window edge to edge: the toolbar stays
     * below the status bar and display cutout, and the page ends above the
     * navigation bar or the keyboard, whichever covers more. Older systems
     * fit the window between the bars and report nothing to pad.
     */
    private fun keepOutOfSystemBars() {
        val root = findViewById<View>(android.R.id.content) ?: return
        val bar = toolbar ?: return
        // The bars show the window background: the colour of the toolbar.
        root.background = bar.background
        ViewCompat.setOnApplyWindowInsetsListener(root) { view, insets ->
            val covered = WindowInsetsCompat.Type.displayCutout()
            val bars = insets.getInsets(WindowInsetsCompat.Type.systemBars() or covered)
            val keyboard = insets.getInsets(WindowInsetsCompat.Type.ime()).bottom
            view.setPadding(bars.left, bars.top, bars.right, maxOf(bars.bottom, keyboard))
            insets
        }
    }

    override fun onDestroy() {
        // A window that closes for good is a sign-in the user gave up. One
        // the system destroys to create it again keeps the transaction: the
        // new window runs it under the same request, which keeps waiting.
        if (isFinishing) end(Outcome.Closed)
        // The view comes out of the window first: destroyed while attached,
        // WebView reports the end of its renderer as a crash.
        webView?.let { view ->
            (view.parent as? android.view.ViewGroup)?.removeView(view)
            view.destroy()
        }
        webView = null
        super.onDestroy()
    }

    companion object {
        private const val EXTRA_REQUEST_ID = "request_id"
        private const val EXTRA_REQUEST = "request"

        /** Cookies a transaction sets at most. The enrollment sets three. */
        private const val MAX_COOKIES = 16

        /** Longest the report of an outcome waits for the removal of the cookies. */
        private const val CLEAR_LIMIT_MS = 2_000L

        /** Longest time a cookie is kept, in seconds: what browsers cap a cookie at. */
        private const val MAX_AGE_SECONDS = 400L * 24 * 60 * 60

        /** Longest handoff a read returns, as JSON text. */
        private const val HANDOFF_LIMIT = 64 * 1024

        /** Reads of the callback page: [QUICK_INTERVAL_MS] apart for [QUICK_READS] of them, then [SLOW_INTERVAL_MS] apart. */
        private const val QUICK_INTERVAL_MS = 250L
        private const val QUICK_READS = 40
        private const val SLOW_INTERVAL_MS = 1000L

        /** Characters a cookie name is made of. */
        private fun cookieName(name: String): Boolean =
            name.isNotEmpty() && name.all { it.code in 0x21..0x7e && it !in "()<>@,;:\\\"/[]?={}" }

        /** Characters a cookie value is made of. */
        private fun cookieValue(value: String): Boolean =
            value.isNotEmpty() && value.all {
                it.code >= 0x80 || it.code == 0x21 || it.code in 0x23..0x7e && it !in "\",;\\"
            }

        /** Entry of `Services::open_portal`. `context` is the main activity and `spec` the transaction as JSON. */
        @JvmStatic
        fun open(context: Context, requestId: Int, spec: String) {
            val intent = Intent(context, BrowserActivity::class.java)
                .putExtra(EXTRA_REQUEST_ID, requestId)
                .putExtra(EXTRA_REQUEST, spec)
            context.startActivity(intent)
        }
    }
}
