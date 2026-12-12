package com.xmahjong.helper.webview

import android.net.Uri
import android.os.Build

internal object GameStartupDiagnostics {

    const val PAGE_TIMEOUT_MS = 30_000L
    const val CANVAS_WATCHDOG_MS = 35_000L

    const val OBSERVE_GAME_STARTUP = """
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

    const val READ_GAME_STARTUP = """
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

    fun buildReport(
        webViewVersion: String?,
        isHardwareAccelerated: Boolean,
        currentUrl: String?,
        message: String,
        pageStatus: String?,
        consoleSignals: Collection<String>,
        failedAssets: Collection<String>
    ): String = buildString {
        appendLine("X麻将助手 启动诊断")
        appendLine("设备 ${Build.MANUFACTURER} ${Build.MODEL} · Android ${Build.VERSION.RELEASE}")
        appendLine("WebView ${webViewVersion ?: "unknown"} · 硬件加速 $isHardwareAccelerated")
        appendLine("服务器 ${currentUrl?.let { Uri.parse(it).host } ?: "unknown"}")
        appendLine(message)
        pageStatus?.let { appendLine(it) }
        if (consoleSignals.isNotEmpty()) appendLine("控制台 ${consoleSignals.joinToString()}")
        if (failedAssets.isNotEmpty()) appendLine("资源失败 ${failedAssets.joinToString()}")
    }.trimEnd()

    fun startupConsoleSignal(message: String): String? {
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

    fun classifyUnityStartupError(message: String): String? {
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
}
