package com.xmahjong.helper.core

import android.content.Context
import android.os.Handler
import android.os.Looper
import android.util.Log
import com.xmahjong.helper.ai.PrismOnnxRunner
import com.xmahjong.helper.data.HelperPreferences
import com.xmahjong.helper.jni.MahjongCore
import com.xmahjong.helper.model.AutoPlayConfig
import com.xmahjong.helper.model.HudOpacity
import com.xmahjong.helper.model.HudPayload
import com.xmahjong.helper.webview.HelperJsBridge
import java.util.concurrent.atomic.AtomicBoolean
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.serialization.json.Json

/**
 * Coordinates the native Rust session, Epsilon-Prism v760 ONNX inference, WebSocket frame bridge,
 * and persisted settings, exposing immutable [StateFlow] streams to the UI and AutoPlayer.
 */
class HelperSessionController(
    context: Context,
    private val onHudUpdated: (HudPayload, AutoPlayConfig) -> Unit
) : AutoCloseable {

    private val appContext = context.applicationContext
    private val mainHandler = Handler(Looper.getMainLooper())
    private val preferences = HelperPreferences(appContext)
    private val json = Json {
        ignoreUnknownKeys = true
        isLenient = true
    }

    private val closed = AtomicBoolean()
    private val engine = SessionEngine(::publishHudJson)

    val coreVersion: String = MahjongCore.nativeGetVersion()

    private val _hudState = MutableStateFlow(HudPayload())
    val hudState: StateFlow<HudPayload> = _hudState.asStateFlow()

    private val _autoPlayConfig = MutableStateFlow(preferences.loadAutoPlayConfig())
    val autoPlayConfig: StateFlow<AutoPlayConfig> = _autoPlayConfig.asStateFlow()

    private val _hudAlpha = MutableStateFlow(preferences.loadHudAlpha())
    val hudAlpha: StateFlow<Float> = _hudAlpha.asStateFlow()

    val jsBridge: HelperJsBridge = HelperJsBridge(engine::feed)

    init {
        loadPrismModelAsync()
    }

    fun updateAutoPlayConfig(nextConfig: AutoPlayConfig) {
        _autoPlayConfig.value = nextConfig
        preferences.saveAutoPlayConfig(nextConfig)
    }

    fun updateHudAlpha(alpha: Float) {
        val clamped = HudOpacity.clamp(alpha)
        _hudAlpha.value = clamped
        preferences.saveHudAlpha(clamped)
    }

    fun resetSession() {
        jsBridge.execute(engine::reset)
    }

    private fun loadPrismModelAsync() {
        Thread({
            val runner = PrismOnnxRunner(appContext)
            // Either the worker owns the model or the loader releases it.
            if (!jsBridge.execute { engine.attach(runner) }) runner.close()
        }, "PrismModelLoader").start()
    }

    private fun publishHudJson(raw: String) {
        try {
            val payload = json.decodeFromString<HudPayload>(raw)
            mainHandler.post {
                if (closed.get()) return@post
                _hudState.value = payload
                onHudUpdated(payload, _autoPlayConfig.value)
            }
        } catch (e: Exception) {
            Log.w(TAG, "Failed to decode HUD payload", e)
        }
    }

    override fun close() {
        if (closed.compareAndSet(false, true)) {
            jsBridge.shutdown(engine::close)
        }
    }

    private companion object {
        const val TAG = "HelperSessionController"
    }
}
