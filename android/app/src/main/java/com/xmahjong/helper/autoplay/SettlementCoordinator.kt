package com.xmahjong.helper.autoplay

import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import android.view.Window
import android.webkit.WebView
import androidx.compose.runtime.mutableStateOf
import com.xmahjong.helper.model.AutoPlayConfig
import com.xmahjong.helper.model.HudPayload

internal class SettlementCoordinator(
    window: Window,
    private val webViewProvider: () -> WebView?,
    private val touchDispatcher: TouchDispatcher
) : AutoCloseable {
    private val reader = SettlementReader(window)
    val requeueStatus = mutableStateOf<String?>(null)
    private val queueHandler = Handler(Looper.getMainLooper())
    private var generation = 0L
    private var armed = false
    private var scanning = false
    private var submitted = false

    fun update(hud: HudPayload, config: AutoPlayConfig) {
        if (hud.inGame || !hud.gameEnded || hud.matchQueuing) {
            armed = hud.inGame && hud.ourSeat != null
            cancelPendingRequeue()
            return
        }
        if (hud.matchPending) {
            armed = false
            if (!submitted) cancelPendingRequeue()
            return
        }
        if (!config.autoNextMatch) {
            cancelPendingRequeue()
            return
        }
        if (!armed || scanning) return
        scanning = true
        val token = generation
        requeueStatus.value = "正在识别结算页…"
        queueHandler.postDelayed({ scan(token, SettlementPolicy()) }, 1500L)
        queueHandler.postDelayed({
            if (generation == token) stopAttempt("未识别到安全按钮，请手动续局")
        }, 120000L)
    }

    private fun scan(token: Long, policy: SettlementPolicy) {
        if (generation != token) return
        val view = webViewProvider()
        // A transient focus loss invalidates the frame sequence. Activity pause,
        // manual input and the overall deadline still invalidate the entire attempt.
        fun retryWhenVisible() {
            policy.accept(null, SystemClock.uptimeMillis())
            queueHandler.postDelayed({ scan(token, policy) }, 800L)
        }
        if (view == null || !view.hasWindowFocus() || !view.isShown) {
            retryWhenVisible()
            return
        }
        reader.read(view) { target ->
            if (generation != token) return@read
            if (webViewProvider() !== view || !view.hasWindowFocus() || !view.isShown) {
                retryWhenVisible()
                return@read
            }
            val tap = policy.accept(target, SystemClock.uptimeMillis())
            if (tap != null) {
                if (tap.page == "replay") {
                    armed = false
                    submitted = true
                    queueHandler.removeCallbacksAndMessages(null)
                    requeueStatus.value = "等待匹配确认…"
                    queueHandler.postDelayed({
                        if (generation == token) stopAttempt("未收到确认，请检查匹配状态")
                    }, 20000L)
                }
                touchDispatcher.tapPixel(view, tap.x * view.width, tap.y * view.height)
                if (submitted || token != generation) return@read
            }
            queueHandler.postDelayed({ scan(token, policy) }, if (tap == null) 350L else 1200L)
        }
    }

    fun onManualInteraction() {
        if (scanning && !submitted) stopAttempt("已切换为手动续局")
    }

    private fun stopAttempt(message: String) {
        armed = false
        cancelPendingRequeue()
        requeueStatus.value = message
    }

    private fun cancelPendingRequeue() {
        generation++
        queueHandler.removeCallbacksAndMessages(null)
        scanning = false
        submitted = false
        requeueStatus.value = null
    }

    fun cancel() {
        armed = false
        cancelPendingRequeue()
    }

    override fun close() {
        cancel()
        reader.close()
    }
}
