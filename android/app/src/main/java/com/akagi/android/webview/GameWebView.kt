package com.akagi.android.webview

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.Bitmap
import android.net.Uri
import android.util.Base64
import android.webkit.CookieManager
import android.webkit.WebChromeClient
import android.webkit.WebResourceRequest
import android.webkit.WebSettings
import android.webkit.WebView
import android.webkit.WebViewClient
import androidx.webkit.WebMessageCompat
import androidx.webkit.WebViewCompat
import androidx.webkit.WebViewFeature
import com.akagi.android.model.GamePlatform
import java.nio.charset.StandardCharsets
import java.util.concurrent.ExecutorService
import java.util.concurrent.Executors
import java.util.concurrent.Semaphore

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

    private val frameSlots = Semaphore(24)
    @Volatile private var closing = false

    // Lifecycle commands run on the same worker, with room even when frames fill the queue.
    fun execute(task: () -> Unit) {
        if (!closing) {
            worker.execute { if (!closing) task() }
        }
    }

    fun acceptMessage(message: String) {
        if (closing || message.length !in 2..MAX_MESSAGE_CHARS) return
        val direction = when (message[0]) {
            '0' -> 0
            '1' -> 1
            else -> return
        }
        val binary = when (message[1]) {
            'b' -> true
            't' -> false
            else -> return
        }
        val maxPayloadChars = if (binary) MAX_BASE64_CHARS else MAX_FRAME_BYTES
        if (message.length - 2 > maxPayloadChars) return
        if (!frameSlots.tryAcquire()) return

        worker.execute {
            try {
                if (closing) return@execute
                val payload = message.substring(2)
                val bytes = if (binary) {
                    Base64.decode(payload, Base64.DEFAULT)
                } else {
                    payload.toByteArray(StandardCharsets.UTF_8)
                }
                if (bytes.size <= MAX_FRAME_BYTES) onFrame(direction, bytes)
            } catch (_: IllegalArgumentException) {
                // Ignore malformed frame payloads.
            } finally {
                frameSlots.release()
            }
        }
    }

    // Called on the UI thread, as are execute and acceptMessage.
    fun shutdown(cleanup: () -> Unit) {
        closing = true
        worker.execute { cleanup() }
        worker.shutdown()
    }

    private companion object {
        const val MAX_FRAME_BYTES = 2 * 1024 * 1024
        const val MAX_BASE64_CHARS = ((MAX_FRAME_BYTES + 2) / 3) * 4
        const val MAX_MESSAGE_CHARS = MAX_BASE64_CHARS + 2
    }
}

@SuppressLint("SetJavaScriptEnabled")
fun createConfiguredGameWebView(
    context: Context,
    jsBridge: AkagiJsBridge,
    onLoadingChanged: (Boolean) -> Unit
): WebView {
    val hookScript = context.assets.open("ws_hook.js").bufferedReader().use { it.readText() }

    val gameOrigins = GamePlatform.entries.mapTo(mutableSetOf()) { platform ->
        val url = Uri.parse(platform.url)
        "${url.scheme}://${url.encodedAuthority}"
    }
    val supportsBridge = WebViewFeature.isFeatureSupported(WebViewFeature.WEB_MESSAGE_LISTENER)
    val supportsDocumentStart =
        WebViewFeature.isFeatureSupported(WebViewFeature.DOCUMENT_START_SCRIPT)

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
            mixedContentMode = WebSettings.MIXED_CONTENT_NEVER_ALLOW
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

        if (supportsBridge) {
            WebViewCompat.addWebMessageListener(this, "AkagiBridge", gameOrigins) {
                    _, message, _, isMainFrame, _ ->
                if (isMainFrame && message.type == WebMessageCompat.TYPE_STRING) {
                    message.data?.let(jsBridge::acceptMessage)
                }
            }
            if (supportsDocumentStart) {
                WebViewCompat.addDocumentStartJavaScript(this, hookScript, gameOrigins)
            }
        }

        webChromeClient = WebChromeClient()
        webViewClient = object : WebViewClient() {
            override fun shouldOverrideUrlLoading(
                view: WebView?,
                request: WebResourceRequest?
            ): Boolean {
                return request?.isForMainFrame == true && request.url.scheme != "https"
            }

            override fun onPageStarted(view: WebView?, url: String?, favicon: Bitmap?) {
                super.onPageStarted(view, url, favicon)
                onLoadingChanged(true)
                if (supportsBridge && !supportsDocumentStart) {
                    val uri = url?.let(Uri::parse)
                    if (uri != null && "${uri.scheme}://${uri.encodedAuthority}" in gameOrigins) {
                        view?.evaluateJavascript(hookScript, null)
                    }
                }
            }

            override fun onPageFinished(view: WebView?, url: String?) {
                super.onPageFinished(view, url)
                onLoadingChanged(false)
                if (supportsBridge && !supportsDocumentStart) {
                    val uri = url?.let(Uri::parse)
                    if (uri != null && "${uri.scheme}://${uri.encodedAuthority}" in gameOrigins) {
                        view?.evaluateJavascript(hookScript, null)
                    }
                }
            }
        }
    }
}
