package dev.appolon.rustnote

import android.annotation.SuppressLint
import android.content.Context
import android.content.Intent
import android.os.Bundle
import android.view.View
import android.webkit.CookieManager
import android.webkit.WebChromeClient
import android.webkit.WebResourceRequest
import android.webkit.WebView
import android.webkit.WebViewClient
import android.widget.ProgressBar
import android.widget.Toolbar
import androidx.activity.ComponentActivity
import androidx.activity.OnBackPressedCallback
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat

/**
 * In-app browser for the ENT logins.
 *
 * It opens [EXTRA_URL] and reports to Rust, once, the first page of the main
 * frame whose address starts with [EXTRA_STOP_PREFIX], together with the
 * cookies the browser holds for that address. The HTTP client then continues
 * the session with them. Closing the browser before that reports a cancelled
 * session.
 */
class BrowserActivity : ComponentActivity() {
    private lateinit var webView: WebView
    private lateinit var progress: ProgressBar
    private lateinit var toolbar: Toolbar
    private lateinit var stopPrefix: String
    private var requestId = 0
    private var reported = false

    @SuppressLint("SetJavaScriptEnabled")
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        setContentView(R.layout.activity_browser)
        requestId = intent.getIntExtra(EXTRA_REQUEST_ID, 0)
        stopPrefix = intent.getStringExtra(EXTRA_STOP_PREFIX).orEmpty()
        val url = intent.getStringExtra(EXTRA_URL)
        if (url == null) {
            finish()
            return
        }
        toolbar = findViewById(R.id.toolbar)
        toolbar.setNavigationOnClickListener { finish() }
        keepOutOfSystemBars()
        progress = findViewById(R.id.progress)
        webView = findViewById(R.id.web_view)
        with(webView.settings) {
            // The ENT portals are web applications: without scripts, no login.
            javaScriptEnabled = true
            domStorageEnabled = true
            allowFileAccess = false
            allowContentAccess = false
            setSupportZoom(false)
            setGeolocationEnabled(false)
        }
        webView.webViewClient = object : WebViewClient() {
            override fun shouldOverrideUrlLoading(
                view: WebView,
                request: WebResourceRequest,
            ): Boolean {
                val target = request.url.toString()
                if (request.isForMainFrame && isStopPage(target)) {
                    report(target)
                    return true
                }
                return false
            }

            override fun onPageStarted(view: WebView, url: String?, favicon: android.graphics.Bitmap?) {
                // The first page can already be the one to stop at.
                if (url != null && isStopPage(url)) report(url)
            }

            override fun onPageFinished(view: WebView, url: String?) {
                toolbar.title = view.title?.takeIf { it.isNotBlank() } ?: url
            }
        }
        webView.webChromeClient = object : WebChromeClient() {
            override fun onProgressChanged(view: WebView, newProgress: Int) {
                progress.progress = newProgress
                progress.visibility = if (newProgress >= 100) View.INVISIBLE else View.VISIBLE
            }
        }

        // Back follows the history of the portal. A second press leaves it.
        onBackPressedDispatcher.addCallback(this, object : OnBackPressedCallback(true) {
            override fun handleOnBackPressed() {
                if (webView.canGoBack()) webView.goBack() else finish()
            }
        })

        if (savedInstanceState == null) {
            webView.loadUrl(url)
        } else {
            webView.restoreState(savedInstanceState)
        }
    }

    private fun isStopPage(url: String): Boolean =
        stopPrefix.isNotEmpty() && url.startsWith(stopPrefix)

    /**
     * Android 15 and newer draw the window edge to edge: the toolbar stays
     * below the status bar and display cutout, and the page ends above the
     * navigation bar or the keyboard, whichever covers more. Older systems
     * fit the window between the bars and report nothing to pad.
     */
    private fun keepOutOfSystemBars() {
        val root = findViewById<View>(android.R.id.content) ?: return
        // The bars show the window background: the colour of the toolbar.
        root.background = toolbar.background
        ViewCompat.setOnApplyWindowInsetsListener(root) { view, insets ->
            val covered = WindowInsetsCompat.Type.displayCutout()
            val bars = insets.getInsets(WindowInsetsCompat.Type.systemBars() or covered)
            val keyboard = insets.getInsets(WindowInsetsCompat.Type.ime()).bottom
            view.setPadding(bars.left, bars.top, bars.right, maxOf(bars.bottom, keyboard))
            insets
        }
    }

    /**
     * Hands `url` and its cookies to Rust and closes the browser. A null
     * `url` is a session closed before the page under the stop prefix.
     */
    private fun report(url: String?) {
        if (reported) return
        reported = true
        val cookies = url?.let { CookieManager.getInstance().getCookie(it) }
        NativeBridge.onBrowserResult(requestId, url, cookies)
        finish()
    }

    override fun onSaveInstanceState(outState: Bundle) {
        super.onSaveInstanceState(outState)
        webView.saveState(outState)
    }

    override fun onDestroy() {
        report(null)
        if (::webView.isInitialized) webView.destroy()
        super.onDestroy()
    }

    companion object {
        private const val EXTRA_REQUEST_ID = "request_id"
        private const val EXTRA_URL = "url"
        private const val EXTRA_STOP_PREFIX = "stop_prefix"

        /** Entry of `Services::open_in_app_browser`. `context` is the main activity. */
        @JvmStatic
        fun open(context: Context, requestId: Int, url: String, stopPrefix: String) {
            val intent = Intent(context, BrowserActivity::class.java)
                .putExtra(EXTRA_REQUEST_ID, requestId)
                .putExtra(EXTRA_URL, url)
                .putExtra(EXTRA_STOP_PREFIX, stopPrefix)
            context.startActivity(intent)
        }
    }
}
