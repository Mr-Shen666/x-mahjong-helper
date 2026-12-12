package com.xmahjong.helper.core

import com.xmahjong.helper.ai.PrismOnnxRunner
import com.xmahjong.helper.jni.MahjongCore
import kotlinx.serialization.encodeToString
import kotlinx.serialization.json.Json

/** After construction only the session worker touches the model and native session. */
internal class SessionEngine(private val publish: (String) -> Unit) : AutoCloseable {
    private val handle = MahjongCore.nativeCreateSession()
    private var model: PrismOnnxRunner? = null

    fun attach(runner: PrismOnnxRunner) {
        model = runner
        if (handle == 0L) return
        MahjongCore.nativeSetPrismReady(handle, runner.isReady)
        update(MahjongCore.nativeGetHudJson(handle))
    }

    fun reset() {
        if (handle == 0L) return
        model?.reset()
        MahjongCore.nativeReset(handle)
        publish(MahjongCore.nativeGetHudJson(handle))
    }

    fun feed(wsId: Int, direction: Int, bytes: ByteArray) {
        if (handle == 0L) return
        val hud = MahjongCore.nativeFeedFrame(handle, wsId, direction, bytes)
        if (hud.isNotEmpty()) update(hud)
    }

    private fun update(hud: String) {
        val runner = model ?: return publish(hud)
        val events = MahjongCore.nativeTakePrismEvents(handle)
        val result = if (events.isEmpty()) null else runner.evaluate(events)
        val next = when {
            result == null -> hud
            !runner.isReady -> {
                MahjongCore.nativeSetPrismReady(handle, false)
                MahjongCore.nativeGetHudJson(handle)
            }
            else -> MahjongCore.nativeSubmitPrismCandidates(
                handle, Json.encodeToString(result.candidates), result.forced
            )
        }
        if (next.isNotEmpty()) publish(next)
    }

    override fun close() {
        try {
            model?.close()
        } finally {
            model = null
            if (handle != 0L) MahjongCore.nativeDestroySession(handle)
        }
    }
}
