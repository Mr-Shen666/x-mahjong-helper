package com.xmahjong.helper.webview

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.Bitmap
import android.net.Uri
import android.os.Build
import android.util.Base64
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
import java.nio.charset.StandardCharsets
import java.util.concurrent.ExecutorService
import java.util.concurrent.Executors
import java.util.concurrent.Semaphore

/**
 * Receives intercepted WebSocket frames from `ws_hook.js` and dispatches them
 * sequentially onto a dedicated worker thread so WebView rendering stays 60fps.
 */
class HelperJsBridge(
    private val onClose: (wsId: Int) -> Unit = {},
    private val onFrame: (wsId: Int, direction: Int, bytes: ByteArray) -> Unit
) {
    private val worker: ExecutorService = Executors.newSingleThreadExecutor { r ->
        Thread(r, "XMahjongCoreWorker").apply { isDaemon = true }
    }

    // Generous backpressure ceiling (4096 frames) so ONNX inference spikes or
    // 100-event GameRestore reconnect bursts never drop stateful Liqi packets.
    private val frameSlots = Semaphore(4096)
    @Volatile private var closing = false

    fun execute(task: () -> Unit) {
        if (!closing) {
            worker.execute { if (!closing) task() }
        }
    }

    fun acceptMessage(message: String) {
        if (closing || message.length !in 3..MAX_MESSAGE_CHARS) return
        val colonIdx = message.indexOf(':')
        if (colonIdx <= 0 || colonIdx + 1 >= message.length) return
        val wsId = message.substring(0, colonIdx).toIntOrNull() ?: return
        if (colonIdx + 2 == message.length && message[colonIdx + 1] == 'c') {
            worker.execute {
                if (!closing) onClose(wsId)
            }
            return
        }
        if (colonIdx + 2 >= message.length) return
        val direction = when (message[colonIdx + 1]) {
            '0' -> 0
            '1' -> 1
            else -> return
        }
        val binary = when (message[colonIdx + 2]) {
            'b' -> true
            't' -> false
            else -> return
        }
        val payloadStart = colonIdx + 3
        val maxPayloadChars = if (binary) MAX_BASE64_CHARS else MAX_FRAME_BYTES
        if (message.length - payloadStart > maxPayloadChars) return
        if (!frameSlots.tryAcquire()) return

        worker.execute {
            try {
                if (closing) return@execute
                val payload = message.substring(payloadStart)
                val bytes = if (binary) {
                    Base64.decode(payload, Base64.DEFAULT)
                } else {
                    payload.toByteArray(StandardCharsets.UTF_8)
                }
                if (bytes.size <= MAX_FRAME_BYTES) onFrame(wsId, direction, bytes)
            } catch (_: IllegalArgumentException) {
                // Ignore malformed frame payloads
            } finally {
                frameSlots.release()
            }
        }
    }

    fun shutdown(cleanup: () -> Unit) {
        closing = true
        worker.execute { cleanup() }
        worker.shutdown()
    }

    private companion object {
        const val MAX_FRAME_BYTES = 2 * 1024 * 1024
        const val MAX_BASE64_CHARS = ((MAX_FRAME_BYTES + 2) / 3) * 4
        const val MAX_MESSAGE_CHARS = MAX_BASE64_CHARS + 16
    }
}

sealed interface GamePageState {
    data object Loading : GamePageState
    data object Loaded : GamePageState
    data class Error(
        val message: String,
        val rendererGone: Boolean = false,
        val diagnostics: String? = null
    ) : GamePageState
}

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

        // Note: Do NOT enable loadWithOverviewMode or override userAgentString with a stale UA —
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
        var unityFailure: String? = null
        val consoleSignals = linkedSetOf<String>()
        val failedAssets = linkedSetOf<String>()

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
            val report = buildString {
                appendLine("X麻将助手 启动诊断")
                appendLine("设备 ${Build.MANUFACTURER} ${Build.MODEL} · Android ${Build.VERSION.RELEASE}")
                appendLine("WebView ${webViewVersion ?: "unknown"} · 硬件加速 $isHardwareAccelerated")
                appendLine("服务器 ${url?.let { Uri.parse(it).host } ?: "unknown"}")
                appendLine(message)
                pageStatus?.let { appendLine(it) }
                if (consoleSignals.isNotEmpty()) appendLine("控制台 ${consoleSignals.joinToString()}")
                if (failedAssets.isNotEmpty()) appendLine("资源失败 ${failedAssets.joinToString()}")
            }.trimEnd()
            onPageStateChanged(GamePageState.Error(message, rendererGone, report))
        }

        webChromeClient = object : WebChromeClient() {
            override fun onConsoleMessage(consoleMessage: ConsoleMessage): Boolean {
                if (url?.let(::isGameOrigin) == true) {
                    val message = consoleMessage.message()
                    if (consoleMessage.messageLevel() == ConsoleMessage.MessageLevel.ERROR) {
                        classifyUnityStartupError(message)?.let { unityFailure = it }
                    }
                    if (consoleSignals.size < 12) {
                        startupConsoleSignal(message)?.let { consoleSignals.add(it) }
                    }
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
                unityFailure = null
                consoleSignals.clear()
                failedAssets.clear()
                onPageStateChanged(GamePageState.Loading)
                view.postDelayed({
                    if (view.isAttachedToWindow && navigation == currentNavigation &&
                        !pageFinished && !pageFailed
                    ) {
                        showStartupError("游戏网页加载超时，可以点击重试。")
                    }
                }, PAGE_TIMEOUT_MS)
                injectFallbackHook(view, url)
            }

            override fun onPageFinished(view: WebView, url: String) {
                super.onPageFinished(view, url)
                if (pageFinished || pageFailed || view.url != url) return
                pageFinished = true
                onPageStateChanged(GamePageState.Loaded)
                injectFallbackHook(view, url)
                if (!isGameOrigin(url)) return

                // Repair zero-size / hidden Unity or LayaAir canvas in landscape WebView
                view.evaluateJavascript(canvasLayoutScript, null)
                view.evaluateJavascript(OBSERVE_GAME_STARTUP, null)

                val currentNavigation = navigation
                view.postDelayed({
                    if (!view.isAttachedToWindow || navigation != currentNavigation || pageFailed) {
                        return@postDelayed
                    }
                    view.evaluateJavascript(READ_GAME_STARTUP) { result ->
                        if (!view.isAttachedToWindow || navigation != currentNavigation || pageFailed) {
                            return@evaluateJavascript
                        }
                        val snapshot = runCatching {
                            when (val parsed = org.json.JSONTokener(result).nextValue()) {
                                is org.json.JSONObject -> parsed
                                is String -> org.json.JSONObject(parsed)
                                else -> null
                            }
                        }.getOrNull()
                        val failure = unityFailure
                        if (snapshot?.optBoolean("canvasReady") == true && failure == null) {
                            return@evaluateJavascript
                        }
                        val summary = snapshot?.optString("summary")?.take(750)
                            ?.takeIf { it.isNotBlank() }
                        val title = failure ?: if (snapshot?.optBoolean("webglUnavailable") == true) {
                            "系统 WebView 无法创建 WebGL 2 上下文"
                        } else {
                            "游戏网页已打开，但画面尚未初始化"
                        }
                        showStartupError(title, summary)
                    }
                }, CANVAS_WATCHDOG_MS)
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
                } else if (failedAssets.size < 8) {
                    val path = request.url.lastPathSegment ?: request.url.host ?: "asset"
                    failedAssets.add("$path(${error.errorCode})")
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
                } else if (errorResponse.statusCode >= 400 && failedAssets.size < 8) {
                    val path = request.url.lastPathSegment ?: request.url.host ?: "asset"
                    failedAssets.add("$path(HTTP ${errorResponse.statusCode})")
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

private const val PAGE_TIMEOUT_MS = 45_000L
private const val CANVAS_WATCHDOG_MS = 90_000L

private const val OBSERVE_GAME_STARTUP = """
    (() => {
        if (window.__xmhStartupObserved) return;
        window.__xmhStartupObserved = { worker: 'none', workerReady: false };
        if ('serviceWorker' in navigator) {
            window.__xmhStartupObserved.worker = 'supported';
            navigator.serviceWorker.ready.then(() => {
                window.__xmhStartupObserved.workerReady = true;
            }).catch(() => {});
        }
    })()
"""

private const val READ_GAME_STARTUP = """
    (() => {
        const canvas = window.unityInstance?.Module?.canvas ||
            document.getElementById('unity-canvas') ||
            document.getElementById('layaCanvas') ||
            document.querySelector('canvas');
        const bounds = canvas?.getBoundingClientRect();
        const visible = !!(canvas && bounds?.width > 0 && bounds?.height > 0 &&
            canvas.width > 0 && canvas.height > 0 && getComputedStyle(canvas).visibility === 'visible');
        const canvasReady = visible &&
            bounds.right > 0 && bounds.bottom > 0 &&
            bounds.left < window.innerWidth && bounds.top < window.innerHeight;
        let webgl = 'not-tested';
        if (!canvasReady) {
            try {
                const gl = document.createElement('canvas').getContext('webgl2');
                webgl = gl ? 'ok' : 'unavailable';
                gl?.getExtension('WEBGL_lose_context')?.loseContext();
            } catch (_) {
                webgl = 'unavailable';
            }
        }
        const surface = !canvas ? 'missing' : visible ? 'visible' : 'not-visible';
        const surfaceSize = canvas
            ? ' · 内部=' + canvas.width + '×' + canvas.height +
                ' · 页面=' + Math.round(bounds.width) + '×' + Math.round(bounds.height)
            : '';
        const layout = window.__xmhCanvasLayout || 'not-installed';
        const summary = [
            'Unity=' + !!window.unityInstance + ' · 画布=' + surface + surfaceSize,
            '视口 ' + window.innerWidth + '×' + window.innerHeight + ' · 布局 ' + layout,
            'WebGL2=' + webgl + ' · WASM=' + (typeof WebAssembly === 'object')
        ].join('\n');
        return { canvasReady, webglUnavailable: webgl === 'unavailable', summary };
    })()
"""

private fun startupConsoleSignal(message: String): String? {
    val detail = message.lowercase()
    return when {
        "service worker ready" in detail -> "sw-ready"
        "service worker register failed" in detail -> "sw-failed"
        "unity load failed" in detail -> "unity-load-failed"
        "uncaught referenceerror" in detail -> "reference-error"
        "uncaught typeerror" in detail -> "type-error"
        "cross-origin" in detail || "cors policy" in detail -> "cors-error"
        else -> Regex("net::(err_[a-z0-9_]+)").find(detail)?.groupValues?.get(1)
    }
}

private fun classifyUnityStartupError(message: String): String? {
    val detail = message.lowercase()
    val unityFailure = "unity load failed" in detail
    return when {
        "does not support webgl" in detail || "failed to create webgl" in detail ||
            "could not create webgl" in detail ->
            "无法在当前 WebView 启动 WebGL"
        unityFailure && ("wasm" in detail || "webassembly" in detail) ->
            "Unity WebAssembly 模块未能加载或启动"
        unityFailure && ("fetch" in detail || "download" in detail || "network" in detail) ->
            "Unity 游戏资源下载失败"
        unityFailure -> "Unity 游戏引擎启动失败"
        else -> null
    }
}
