package com.xmahjong.helper.webview

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.Bitmap
import android.net.Uri
import android.view.View
import android.webkit.ConsoleMessage
import android.webkit.CookieManager
import android.webkit.RenderProcessGoneDetail
import android.webkit.WebChromeClient
import android.webkit.WebResourceError
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebSettings
import android.webkit.WebView
import android.webkit.WebViewClient
import androidx.webkit.WebMessageCompat
import androidx.webkit.WebViewCompat
import androidx.webkit.WebViewFeature
import com.xmahjong.helper.model.MAJSOUL_CN_URL

@SuppressLint("SetJavaScriptEnabled")
fun createConfiguredGameWebView(
    context: Context,
    jsBridge: HelperJsBridge,
    onPageStateChanged: (GamePageState) -> Unit
): WebView {
    val hookScript = context.assets.open("ws_hook.js").bufferedReader().use { it.readText() }
    val canvasLayoutScript =
        context.assets.open("game_canvas_layout.js").bufferedReader().use { it.readText() }

    val parsedCn = Uri.parse(MAJSOUL_CN_URL)
    val gameOrigins = setOf("${parsedCn.scheme}://${parsedCn.encodedAuthority}")
    val supportsBridge = WebViewFeature.isFeatureSupported(WebViewFeature.WEB_MESSAGE_LISTENER)
    val supportsDocumentStart =
        WebViewFeature.isFeatureSupported(WebViewFeature.DOCUMENT_START_SCRIPT)

    return WebView(context).apply {
        setBackgroundColor(android.graphics.Color.BLACK)
        setLayerType(View.LAYER_TYPE_HARDWARE, null)

        // Do NOT enable loadWithOverviewMode or override userAgentString with a stale UA —
        // both caused Mahjong Soul's Unity WebGL canvas to initialize at 0x0 (black screen).
        settings.apply {
            javaScriptEnabled = true
            domStorageEnabled = true
            databaseEnabled = true
            mediaPlaybackRequiresUserGesture = false
            useWideViewPort = true
            builtInZoomControls = false
            displayZoomControls = false
            mixedContentMode = WebSettings.MIXED_CONTENT_COMPATIBILITY_MODE
            cacheMode = WebSettings.LOAD_DEFAULT
        }

        val webView = this
        CookieManager.getInstance().apply {
            setAcceptCookie(true)
            setAcceptThirdPartyCookies(webView, true)
        }

        if (supportsBridge) {
            WebViewCompat.addWebMessageListener(this, "XMahjongBridge", gameOrigins) {
                    _, message, _, isMainFrame, _ ->
                if (isMainFrame && message.type == WebMessageCompat.TYPE_STRING) {
                    message.data?.let(jsBridge::acceptMessage)
                }
            }
            if (supportsDocumentStart) {
                WebViewCompat.addDocumentStartJavaScript(this, hookScript, gameOrigins)
            }
        }

        // Notify WebGL canvas whenever Android finishes measuring/rotating into landscape
        addOnLayoutChangeListener { v, left, top, right, bottom, oldLeft, oldTop, oldRight, oldBottom ->
            val newW = right - left
            val newH = bottom - top
            val oldW = oldRight - oldLeft
            val oldH = oldBottom - oldTop
            if (newW > 0 && newH > 0 && (newW != oldW || newH != oldH)) {
                (v as? WebView)?.evaluateJavascript(
                    "window.dispatchEvent(new Event('resize'));",
                    null
                )
            }
        }

        val webViewVersion = WebView.getCurrentWebViewPackage()?.versionName
        var trace = StartupTrace()

        fun isGameOrigin(url: String): Boolean {
            val uri = Uri.parse(url)
            return "${uri.scheme}://${uri.encodedAuthority}" in gameOrigins
        }

        fun injectFallbackHook(view: WebView, url: String) {
            if (supportsBridge && !supportsDocumentStart && isGameOrigin(url)) {
                view.evaluateJavascript(hookScript, null)
            }
        }

        fun showStartupError(
            message: String,
            pageStatus: String? = null,
            rendererGone: Boolean = false
        ) {
            val report = trace.report(webViewVersion, isHardwareAccelerated, url, message, pageStatus)
            onPageStateChanged(GamePageState.Error(message, rendererGone, report))
        }

        webChromeClient = object : WebChromeClient() {
            override fun onConsoleMessage(consoleMessage: ConsoleMessage): Boolean {
                if (url?.let(::isGameOrigin) == true) {
                    trace.record(consoleMessage)
                }
                return super.onConsoleMessage(consoleMessage)
            }
        }

        webViewClient = object : WebViewClient() {
            private var navigation = 0
            private var pageFinished = false
            private var pageFailed = false

            override fun shouldOverrideUrlLoading(
                view: WebView?,
                request: WebResourceRequest?
            ): Boolean {
                val scheme = request?.url?.scheme
                return request?.isForMainFrame == true && scheme != "https" && scheme != "http"
            }

            override fun onPageStarted(view: WebView, url: String, favicon: Bitmap?) {
                super.onPageStarted(view, url, favicon)
                val currentNavigation = ++navigation
                pageFinished = false
                pageFailed = false
                trace = StartupTrace()
                onPageStateChanged(GamePageState.Loading)
                view.postDelayed({
                    if (view.isAttachedToWindow && navigation == currentNavigation &&
                        !pageFinished && !pageFailed
                    ) {
                        showStartupError("游戏网页加载超时，可以点击重试。")
                    }
                }, GameStartupDiagnostics.PAGE_TIMEOUT_MS)
                injectFallbackHook(view, url)
            }

            override fun onPageFinished(view: WebView, url: String) {
                super.onPageFinished(view, url)
                if (pageFinished || pageFailed || view.url != url) return
                pageFinished = true
                onPageStateChanged(GamePageState.Loaded)
                injectFallbackHook(view, url)
                if (!isGameOrigin(url)) return

                view.evaluateJavascript(canvasLayoutScript, null)
                view.evaluateJavascript(GameStartupDiagnostics.OBSERVE_GAME_STARTUP, null)

                val currentNavigation = navigation
                view.postDelayed({
                    if (!view.isAttachedToWindow || navigation != currentNavigation || pageFailed) {
                        return@postDelayed
                    }
                    view.evaluateJavascript(GameStartupDiagnostics.READ_GAME_STARTUP) { result ->
                        if (!view.isAttachedToWindow || navigation != currentNavigation || pageFailed) {
                            return@evaluateJavascript
                        }
                        trace.inspectCanvas(result) { title, summary -> showStartupError(title, summary) }
                    }
                }, GameStartupDiagnostics.CANVAS_WATCHDOG_MS)
            }

            override fun onReceivedError(
                view: WebView,
                request: WebResourceRequest,
                error: WebResourceError
            ) {
                super.onReceivedError(view, request, error)
                if (request.isForMainFrame) {
                    pageFailed = true
                    showStartupError("网页加载失败 (${error.errorCode}): ${error.description}")
                } else {
                    trace.failedAsset(request.url, error.errorCode.toString())
                }
            }

            override fun onReceivedHttpError(
                view: WebView,
                request: WebResourceRequest,
                errorResponse: WebResourceResponse
            ) {
                super.onReceivedHttpError(view, request, errorResponse)
                if (request.isForMainFrame && errorResponse.statusCode >= 400) {
                    pageFailed = true
                    showStartupError("服务器返回 HTTP ${errorResponse.statusCode}")
                } else if (errorResponse.statusCode >= 400) {
                    trace.failedAsset(request.url, "HTTP ${errorResponse.statusCode}")
                }
            }

            override fun onRenderProcessGone(
                view: WebView,
                detail: RenderProcessGoneDetail
            ): Boolean {
                pageFailed = true
                showStartupError(
                    if (detail.didCrash()) "WebView 渲染进程意外崩溃" else "WebView 渲染进程被系统回收",
                    rendererGone = true
                )
                return true
            }
        }
    }
}
