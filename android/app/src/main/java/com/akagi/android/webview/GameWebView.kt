package com.akagi.android.webview

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.Bitmap
import android.net.Uri
import android.os.Build
import android.util.Base64
import android.webkit.ConsoleMessage
import android.webkit.CookieManager
import android.webkit.RenderProcessGoneDetail
import android.webkit.WebResourceError
import android.webkit.WebChromeClient
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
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
    jsBridge: AkagiJsBridge,
    analysisEnabled: Boolean,
    onPageStateChanged: (GamePageState) -> Unit
): WebView {
    val hookScript = if (analysisEnabled) {
        context.assets.open("ws_hook.js").bufferedReader().use { it.readText() }
    } else {
        null
    }

    val canvasLayoutScript = context.assets.open("game_canvas_layout.js").bufferedReader().use { it.readText() }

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
            builtInZoomControls = false
            displayZoomControls = false
            mixedContentMode = WebSettings.MIXED_CONTENT_NEVER_ALLOW
            cacheMode = WebSettings.LOAD_DEFAULT
        }

        val webView = this
        CookieManager.getInstance().apply {
            setAcceptCookie(true)
            setAcceptThirdPartyCookies(webView, true)
        }

        if (supportsBridge && hookScript != null) {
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

        val webViewVersion = WebView.getCurrentWebViewPackage()?.versionName
        var unityFailure: String? = null
        val consoleSignals = linkedSetOf<String>()
        val failedAssets = linkedSetOf<String>()

        fun isGameOrigin(url: String): Boolean {
            val uri = Uri.parse(url)
            return "${uri.scheme}://${uri.encodedAuthority}" in gameOrigins
        }

        fun showStartupError(message: String, pageStatus: String? = null, rendererGone: Boolean = false) {
            val report = buildString {
                appendLine("Akagi 雀魂启动诊断")
                appendLine("设备 ${Build.MANUFACTURER} ${Build.MODEL} · Android ${Build.VERSION.RELEASE}")
                appendLine("WebView ${webViewVersion ?: "unknown"} · 硬件加速 $isHardwareAccelerated")
                appendLine("服务器 ${url?.let { Uri.parse(it).host } ?: "unknown"} · 牌局分析 $analysisEnabled")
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
                return request?.isForMainFrame == true && request.url.scheme != "https"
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
                        showStartupError("雀魂网页加载超时，可以重试。")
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
                        if (snapshot?.optBoolean("unityReady") == true && failure == null) {
                            return@evaluateJavascript
                        }
                        val summary = snapshot?.optString("summary")?.take(750)
                            ?.takeIf { it.isNotBlank() }
                        val title = failure ?: if (snapshot?.optBoolean("webglUnavailable") == true) {
                            "系统 WebView 无法创建 WebGL 2 上下文"
                        } else {
                            "雀魂网页已打开，但游戏画面尚未初始化"
                        }
                        showStartupError(title, summary)
                    }
                }, PAGE_TIMEOUT_MS)
            }

            override fun onReceivedError(
                view: WebView,
                request: WebResourceRequest,
                error: WebResourceError
            ) {
                if (request.isForMainFrame) {
                    pageFailed = true
                    showStartupError("无法打开雀魂网页（WebView ${error.errorCode}）。")
                } else {
                    recordAssetFailure(request.url, "WebView ${error.errorCode}")
                }
            }

            override fun onReceivedHttpError(
                view: WebView,
                request: WebResourceRequest,
                response: WebResourceResponse
            ) {
                if (request.isForMainFrame) {
                    pageFailed = true
                    showStartupError("雀魂网页返回 HTTP ${response.statusCode}。")
                } else {
                    recordAssetFailure(request.url, "HTTP ${response.statusCode}")
                }
            }

            override fun onRenderProcessGone(view: WebView, detail: RenderProcessGoneDetail): Boolean {
                pageFailed = true
                showStartupError("网页渲染已停止，可以重试。", rendererGone = true)
                return true
            }

            private fun recordAssetFailure(uri: Uri, reason: String) {
                if (failedAssets.size >= 12) return
                val path = uri.path.orEmpty()
                val assetType = when {
                    path.endsWith("/sw.js") -> "service-worker"
                    ".wasm" in path -> "wasm"
                    ".framework.js" in path -> "framework"
                    ".data" in path -> "data"
                    path.endsWith(".js") -> "script"
                    path.endsWith(".json") -> "json"
                    path.endsWith(".majset") -> "bundle"
                    else -> return
                }
                failedAssets.add("$assetType $reason")
            }

            private fun injectFallbackHook(view: WebView, url: String) {
                if (hookScript != null && supportsBridge && !supportsDocumentStart &&
                    isGameOrigin(url)
                ) {
                    view.evaluateJavascript(hookScript, null)
                }
            }
        }
    }
}

private const val PAGE_TIMEOUT_MS = 30_000L
private const val OBSERVE_GAME_STARTUP = """
    (() => {
        const status = { worker: 'checking' };
        window.__akagiStartupStatus = status;

        const workers = navigator.serviceWorker;
        if (!workers) {
            status.worker = 'unsupported';
            return;
        }
        try {
            workers.getRegistration().then(registration => {
                status.worker = 'none';
                if (!registration) return;
                status.worker = 'registered';
                const read = () => {
                    status.worker = registration.active?.state ||
                        registration.waiting?.state || registration.installing?.state || 'registered';
                };
                const watch = () => {
                    registration.installing?.addEventListener('statechange', read);
                    registration.waiting?.addEventListener('statechange', read);
                    registration.active?.addEventListener('statechange', read);
                    read();
                };
                watch();
                registration.addEventListener('updatefound', watch);
            }).catch(() => { status.worker = 'registration-error'; });
            workers.ready.then(() => { status.workerReady = true; });
        } catch (_) {
            status.worker = 'registration-error';
        }
    })()
"""

private const val READ_GAME_STARTUP = """
    (() => {
        const observed = window.__akagiStartupStatus || {};
        const moduleCanvas = window.unityInstance?.Module?.canvas;
        const canvas = moduleCanvas?.tagName === 'CANVAS' && moduleCanvas.isConnected
            ? moduleCanvas : document.getElementById('unity-canvas') || document.querySelector('canvas');
        const bounds = canvas?.getBoundingClientRect();
        const visible = !!(canvas && bounds?.width > 0 && bounds?.height > 0 &&
            canvas.width > 0 && canvas.height > 0 && getComputedStyle(canvas).visibility === 'visible');
        const unityReady = !!window.unityInstance && visible &&
            bounds.right > 0 && bounds.bottom > 0 &&
            bounds.left < window.innerWidth && bounds.top < window.innerHeight;
        const timings = {};
        for (const entry of performance.getEntriesByType('resource')) {
            const path = new URL(entry.name, location.href).pathname;
            const type = path.endsWith('.loader.js') ? 'loader' :
                path.endsWith('/webgl-boot.js') ? 'boot' :
                path.includes('.framework.js') ? 'framework' :
                path.includes('.wasm') ? 'wasm' :
                path.includes('.data') ? 'data' : '';
            if (type) {
                const status = entry.responseStatus || '?';
                timings[type] = status + '/' + Math.round(entry.duration) + 'ms';
            }
        }
        let webgl = 'not-tested';
        if (!unityReady) {
            try {
                const gl = document.createElement('canvas').getContext('webgl2');
                webgl = gl ? 'ok' : 'unavailable';
                gl?.getExtension('WEBGL_lose_context')?.loseContext();
            } catch (_) {
                webgl = 'unavailable';
            }
        }
        const worker = [
            observed.worker || 'unknown',
            'ready=' + !!observed.workerReady,
            'controller=' + !!navigator.serviceWorker?.controller
        ].join(' ');
        const assets = ['boot', 'loader', 'framework', 'wasm', 'data']
            .map(type => type + '=' + (timings[type] || '未观察到')).join(' ');
        const validVersion = /^[0-9.]{1,20}$/.test(window.__webglProductVersion || '');
        const version = validVersion ? window.__webglProductVersion : '?';
        const surface = !canvas ? 'missing' : visible ? 'visible' : 'not-visible';
        const surfaceSize = canvas
            ? ' · 内部=' + canvas.width + '×' + canvas.height +
                ' · 页面=' + Math.round(bounds.width) + '×' + Math.round(bounds.height) +
                ' · visibility=' + getComputedStyle(canvas).visibility
            : '';
        const layout = window.__akagiCanvasLayout || 'not-installed';
        const elementLayouts = [];
        for (let element = canvas; element && elementLayouts.length < 6; element = element.parentElement) {
            const style = getComputedStyle(element);
            const rect = element.getBoundingClientRect();
            elementLayouts.push(element.tagName + ':' + style.display + '/' + style.contentVisibility +
                '/' + Math.round(rect.width) + '×' + Math.round(rect.height));
        }
        const summary = [
            '雀魂 ' + version + ' · Unity=' + !!window.unityInstance + ' · 画布=' + surface + surfaceSize,
            '视口 ' + window.innerWidth + '×' + window.innerHeight + ' · 画布布局 ' + layout,
            '元素布局 ' + (elementLayouts.join(' → ') || '无'),
            'Service Worker ' + worker,
            'WebGL2=' + webgl + ' · WASM=' + (typeof WebAssembly === 'object'),
            '启动资源 ' + assets
        ].join('\n');
        return { unityReady, webglUnavailable: webgl === 'unavailable', summary };
    })()
"""

private fun startupConsoleSignal(message: String): String? {
    val detail = message.lowercase()
    return when {
        "service worker ready" in detail -> "service-worker-ready"
        "service worker register failed" in detail -> "service-worker-registration-failed"
        "unity load failed" in detail -> "unity-load-failed"
        "unexpected token" in detail -> "unexpected-token"
        "uncaught referenceerror" in detail -> "reference-error"
        "uncaught typeerror" in detail -> "type-error"
        "cross-origin" in detail || "cors policy" in detail -> "cross-origin-error"
        else -> Regex("net::(err_[a-z0-9_]+)").find(detail)?.groupValues?.get(1)
    }
}

private fun classifyUnityStartupError(message: String): String? {
    val detail = message.lowercase()
    val unityFailure = "unity load failed" in detail
    return when {
        "does not support webgl" in detail || "failed to create webgl" in detail ||
            "could not create webgl" in detail ->
            "雀魂无法在当前 WebView 启动 WebGL"
        unityFailure && ("wasm" in detail || "webassembly" in detail) ->
            "雀魂的 WebAssembly 模块未能加载或启动"
        unityFailure && ("fetch" in detail || "download" in detail || "network" in detail) ->
            "雀魂的 Unity 游戏资源下载失败"
        unityFailure -> "雀魂的 Unity 游戏引擎启动失败"
        else -> null
    }
}
