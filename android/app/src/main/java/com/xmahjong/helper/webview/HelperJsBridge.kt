package com.xmahjong.helper.webview

import android.util.Base64
import java.nio.charset.StandardCharsets

/**
 * Receives intercepted WebSocket frames from `ws_hook.js` and dispatches them
 * sequentially onto a dedicated worker thread so WebView rendering stays 60fps.
 */
class HelperJsBridge(
    private val onFrame: (wsId: Int, direction: Int, bytes: ByteArray) -> Unit
) {
    private val worker = SessionWorker(24)

    internal fun execute(task: () -> Unit): Boolean = worker.submit(task)

    fun acceptMessage(message: String) {
        if (message.length !in 4..MAX_MESSAGE_CHARS) return
        val colonIdx = message.indexOf(':')
        if (colonIdx <= 0 || colonIdx + 2 >= message.length) return
        val wsId = message.substring(0, colonIdx).toIntOrNull() ?: return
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

        worker.frame {
            try {
                val payload = message.substring(payloadStart)
                val bytes = if (binary) {
                    Base64.decode(payload, Base64.DEFAULT)
                } else {
                    payload.toByteArray(StandardCharsets.UTF_8)
                }
                if (bytes.size <= MAX_FRAME_BYTES) onFrame(wsId, direction, bytes)
            } catch (_: IllegalArgumentException) {
                // Ignore malformed frame payloads
            }
        }
    }

    internal fun shutdown(cleanup: () -> Unit) = worker.shutdown(cleanup)

    private companion object {
        const val MAX_FRAME_BYTES = 2 * 1024 * 1024
        const val MAX_BASE64_CHARS = ((MAX_FRAME_BYTES + 2) / 3) * 4
        const val MAX_MESSAGE_CHARS = MAX_BASE64_CHARS + 16
    }
}
