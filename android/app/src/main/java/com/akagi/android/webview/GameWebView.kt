package com.akagi.android.webview

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.Bitmap
import android.util.Base64
import android.webkit.CookieManager
import android.webkit.JavascriptInterface
import android.webkit.WebChromeClient
import android.webkit.WebResourceRequest
import android.webkit.WebSettings
import android.webkit.WebView
import android.webkit.WebViewClient
import androidx.webkit.WebViewCompat
import androidx.webkit.WebViewFeature
import java.nio.charset.StandardCharsets
import java.util.concurrent.ExecutorService
import java.util.concurrent.Executors

/**
 * Receives intercepted WebSocket frames from `ws_hook.js` and dispatches them
 * sequentially onto a dedicated worker thread so WebView rendering stays 60fps.
 */
class AkagiJsBridge(
    private val onFrame: (direction: Int, bytes: ByteArray) -> Unit
) {
    private val worker: ExecutorService = Executors.newSingleThreadExecutor { r ->
        Thread(r, "AkagiCoreWorker").apply { isDaemon = true }
    }

    @JavascriptInterface
    fun onTextFrame(direction: Int, text: String) {
        val bytes = text.toByteArray(StandardCharsets.UTF_8)
        worker.execute { onFrame(direction, bytes) }
    }

    @JavascriptInterface
    fun onBinaryFrame(direction: Int, base64Payload: String) {
        worker.execute {
            try {
                val bytes = Base64.decode(base64Payload, Base64.DEFAULT)
                onFrame(direction, bytes)
            } catch (_: IllegalArgumentException) {
                // Ignore malformed frame payloads
            }
        }
    }

    fun shutdown() {
        worker.shutdownNow()
    }
}

@SuppressLint("SetJavaScriptEnabled")
fun createConfiguredGameWebView(
    context: Context,
    jsBridge: AkagiJsBridge,
    onLoadingChanged: (Boolean) -> Unit
): WebView {
    val hookScript = context.assets.open("ws_hook.js").bufferedReader().use { it.readText() }

    return WebView(context).apply {
        setBackgroundColor(android.graphics.Color.BLACK)

        settings.apply {
            javaScriptEnabled = true
            domStorageEnabled = true
            databaseEnabled = true
            mediaPlaybackRequiresUserGesture = false
            useWideViewPort = true
            loadWithOverviewMode = true
            builtInZoomControls = false
            displayZoomControls = false
            mixedContentMode = WebSettings.MIXED_CONTENT_COMPATIBILITY_MODE
            cacheMode = WebSettings.LOAD_DEFAULT
            // Desktop-compatible Chrome UA helps Mahjong Soul & Tenhou HTML5 load full UI
            userAgentString =
                "Mozilla/5.0 (Linux; Android 14; Pixel 8) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/130.0.0.0 Mobile Safari/537.36"
        }

        val webView = this
        CookieManager.getInstance().apply {
            setAcceptCookie(true)
            setAcceptThirdPartyCookies(webView, true)
        }

        addJavascriptInterface(jsBridge, "AkagiBridge")

        if (WebViewFeature.isFeatureSupported(WebViewFeature.DOCUMENT_START_SCRIPT)) {
            WebViewCompat.addDocumentStartJavaScript(this, hookScript, setOf("*"))
        }

        webChromeClient = WebChromeClient()
        webViewClient = object : WebViewClient() {
            override fun shouldOverrideUrlLoading(
                view: WebView?,
                request: WebResourceRequest?
            ): Boolean {
                return false
            }

            override fun onPageStarted(view: WebView?, url: String?, favicon: Bitmap?) {
                super.onPageStarted(view, url, favicon)
                onLoadingChanged(true)
                view?.evaluateJavascript(hookScript, null)
            }

            override fun onPageFinished(view: WebView?, url: String?) {
                super.onPageFinished(view, url)
                onLoadingChanged(false)
                view?.evaluateJavascript(hookScript, null)
            }
        }
    }
}
