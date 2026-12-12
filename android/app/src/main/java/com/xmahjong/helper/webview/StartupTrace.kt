package com.xmahjong.helper.webview

import android.net.Uri
import android.webkit.ConsoleMessage
import org.json.JSONObject
import org.json.JSONTokener

/** Short, bounded diagnostics scoped to one navigation. Never retain raw console messages. */
internal class StartupTrace {
    private val signals = linkedSetOf<String>()
    private val failures = linkedSetOf<String>()
    private var unityFailure: String? = null

    fun record(message: ConsoleMessage) {
        val text = message.message()
        if (message.messageLevel() == ConsoleMessage.MessageLevel.ERROR) {
            GameStartupDiagnostics.classifyUnityStartupError(text)?.let { unityFailure = it }
        }
        if (signals.size < 12) {
            GameStartupDiagnostics.startupConsoleSignal(text)?.let(signals::add)
        }
    }

    fun failedAsset(uri: Uri, reason: String) {
        if (failures.size >= 8) return
        val name = uri.lastPathSegment ?: uri.host ?: "asset"
        failures.add("$name($reason)")
    }

    fun report(version: String?, accelerated: Boolean, url: String?, message: String, status: String?) =
        GameStartupDiagnostics.buildReport(version, accelerated, url, message, status, signals, failures)

    fun inspectCanvas(result: String?, onFailure: (String, String?) -> Unit) {
        val snapshot = runCatching {
            when (val parsed = JSONTokener(result ?: "null").nextValue()) {
                is JSONObject -> parsed
                is String -> JSONObject(parsed)
                else -> null
            }
        }.getOrNull()
        if (snapshot?.optBoolean("canvasReady") == true && unityFailure == null) return
        val summary = snapshot?.optString("summary")?.take(750)?.takeIf { it.isNotBlank() }
        val title = unityFailure ?: if (snapshot?.optBoolean("webglUnavailable") == true) {
            "系统 WebView 无法创建 WebGL 2 上下文"
        } else {
            "游戏网页已打开，但画面尚未初始化"
        }
        onFailure(title, summary)
    }
}
