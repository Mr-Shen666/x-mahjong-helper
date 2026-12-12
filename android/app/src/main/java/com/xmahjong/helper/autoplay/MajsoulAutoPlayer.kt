package com.xmahjong.helper.autoplay

import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import android.view.Window
import android.util.Log
import android.webkit.WebView
import com.xmahjong.helper.model.AutoPlayConfig
import com.xmahjong.helper.model.BotCandidateUi
import com.xmahjong.helper.model.HudPayload
import kotlin.math.max
import kotlin.random.Random

/**
 * Automates Mahjong Soul web moves (including multi-option Chi/Pon/Kan secondary popups,
 * safe two-step Riichi, opening-deal grace delay) and screen-verified replay.
 */
class MajsoulAutoPlayer(
    window: Window,
    private val webViewProvider: () -> WebView?
) {
    private val handler = Handler(Looper.getMainLooper())
    private val touchDispatcher = TouchDispatcher(handler)

    private var latestDecisionSeq: Long = 0L
    private val settlement = SettlementCoordinator(window, webViewProvider, touchDispatcher)
    val requeueStatus get() = settlement.requeueStatus
    private var lastActedSeq: Long = -1L
    private var lastRoundKey: String = ""
    private var roundStartedAtMs: Long = 0L

    private var pendingMoveRunnable: Runnable? = null
    private val pendingStepRunnables = mutableListOf<Runnable>()

    private fun runOnMain(block: () -> Unit) {
        if (Looper.myLooper() == Looper.getMainLooper()) {
            block()
        } else {
            handler.post(block)
        }
    }

    fun onConfigUpdate(hud: HudPayload, config: AutoPlayConfig) = runOnMain {
        if (!config.enabled) {
            cancelPendingMove()
        }
        settlement.update(hud, config)
    }

    fun onHudUpdate(hud: HudPayload, config: AutoPlayConfig) = runOnMain {
        latestDecisionSeq = hud.decisionSeq
        settlement.update(hud, config)
        if (hud.gameEnded && !hud.inGame) {
            lastRoundKey = ""
            cancelPendingMove()
            return@runOnMain
        }

        // Track round boundaries so stale retries never bleed into a new round and
        // the opening deal animation grace window applies reliably for all seats.
        if (hud.inGame) {
            val roundKey = "${hud.bakaze}:${hud.kyoku}:${hud.honba}"
            if (roundKey != lastRoundKey) {
                lastRoundKey = roundKey
                roundStartedAtMs = SystemClock.uptimeMillis()
                cancelPendingMove()
            }
        } else {
            lastRoundKey = ""
            cancelPendingMove()
        }

        // 2. Handle Auto-Play during live matches
        if (!config.enabled || !hud.inGame) {
            cancelPendingMove()
            return@runOnMain
        }
        val top = hud.botCandidates.firstOrNull()
        if (top == null) {
            cancelPendingMove()
            return@runOnMain
        }
        if (hud.decisionSeq <= 0L || hud.decisionSeq == lastActedSeq) {
            return@runOnMain
        }

        lastActedSeq = hud.decisionSeq
        cancelPendingMove()
        scheduleAttempt(hud, top, computeMoveDelayMs(hud, config), attempt = 0)
    }

    private fun computeMoveDelayMs(hud: HudPayload, config: AutoPlayConfig): Long {
        val minMs = (config.minDelaySec.coerceAtLeast(0.1f) * 1000f).toLong()
        val maxMs = (max(config.maxDelaySec, config.minDelaySec) * 1000f).toLong()
        val baseDelayMs = if (maxMs > minMs) Random.nextLong(minMs, maxMs + 1) else minMs

        val sinceRoundStart = SystemClock.uptimeMillis() - roundStartedAtMs
        val remainingAnimMs = (OPENING_DEAL_ANIM_MS - sinceRoundStart).coerceAtLeast(0L)
        val openingGraceMs = if (hud.turnCount == 0) {
            max(remainingAnimMs, OPENING_DEAL_ANIM_MS)
        } else {
            remainingAnimMs
        }
        return baseDelayMs + openingGraceMs
    }

    private fun scheduleAttempt(
        snapshotHud: HudPayload,
        cand: BotCandidateUi,
        delayMs: Long,
        attempt: Int
    ) {
        val runnable = Runnable {
            if (latestDecisionSeq != snapshotHud.decisionSeq) return@Runnable
            executeDecision(snapshotHud, cand, attempt)
            if (attempt < MAX_RETRIES) {
                scheduleAttempt(snapshotHud, cand, RETRY_INTERVAL_MS, attempt + 1)
            }
        }
        pendingMoveRunnable = runnable
        handler.postDelayed(runnable, delayMs)
    }

    private fun executeDecision(hud: HudPayload, cand: BotCandidateUi, attempt: Int) {
        val wv = webViewProvider() ?: return
        when (cand.action) {
            "dahai" -> {
                val pt = MajsoulCoordinates.resolveDiscardCoord(hud, cand) ?: return
                doubleTapTile(wv, hud.decisionSeq, pt)
            }
            "reach" -> {
                val pt = if (cand.tile != null) {
                    MajsoulCoordinates.resolveDiscardCoord(hud, cand)
                } else {
                    null
                }
                if (attempt == 1 && pt != null) {
                    doubleTapTile(wv, hud.decisionSeq, pt)
                } else {
                    clickActionButton(wv, hud.availableOps, "reach")
                    if (pt != null) {
                        postStepDelayed(620L) {
                            if (latestDecisionSeq == hud.decisionSeq) {
                                doubleTapTile(wv, hud.decisionSeq, pt)
                            }
                        }
                    }
                }
            }
            "hora" -> {
                val op = if (hud.availableOps.contains("zimo")) "zimo" else "ron"
                clickActionButton(wv, hud.availableOps, op)
            }
            "chi", "pon", "ankan", "kakan" -> {
                val secondaryPt = MajsoulCoordinates.resolveSecondaryCallOption(cand)
                if (attempt == 1 && secondaryPt != null) {
                    touchDispatcher.tapNormalized(wv, secondaryPt.first, secondaryPt.second)
                } else {
                    clickActionButton(wv, hud.availableOps, cand.action)
                    if (secondaryPt != null) {
                        postStepDelayed(450L) {
                            if (latestDecisionSeq == hud.decisionSeq) {
                                touchDispatcher.tapNormalized(
                                    wv,
                                    secondaryPt.first,
                                    secondaryPt.second
                                )
                            }
                        }
                    }
                }
            }
            "daiminkan", "kyushu", "pass" -> {
                clickActionButton(wv, hud.availableOps, cand.action)
            }
        }
    }

    private fun clickActionButton(wv: WebView, availableOps: List<String>, targetOp: String) {
        val pt = MajsoulCoordinates.resolveActionButton(availableOps, targetOp)
        if (pt == null) {
            Log.w(TAG, "clickActionButton: $targetOp out of range (ops=$availableOps); skipping tap")
            return
        }
        touchDispatcher.tapNormalized(wv, pt.first, pt.second)
    }

    private fun doubleTapTile(wv: WebView, seq: Long, pt: Pair<Double, Double>) {
        touchDispatcher.tapNormalized(wv, pt.first, pt.second)
        postStepDelayed(135L) {
            if (latestDecisionSeq == seq) {
                touchDispatcher.tapNormalized(wv, pt.first, pt.second)
            }
        }
    }

    private fun postStepDelayed(delayMs: Long, block: () -> Unit) {
        lateinit var r: Runnable
        r = Runnable {
            pendingStepRunnables.remove(r)
            block()
        }
        pendingStepRunnables.add(r)
        handler.postDelayed(r, delayMs)
    }

    fun onManualInteraction() = settlement.onManualInteraction()

    fun close() = runOnMain {
        cancelPendingMove()
        settlement.close()
    }

    fun cancelAll() = runOnMain {
        cancelPendingMove()
        settlement.cancel()
    }

    private fun cancelPendingMove() {
        pendingMoveRunnable?.let { handler.removeCallbacks(it) }
        pendingMoveRunnable = null
        pendingStepRunnables.forEach { handler.removeCallbacks(it) }
        pendingStepRunnables.clear()
    }

    private companion object {
        const val TAG = "MajsoulAutoPlayer"
        const val OPENING_DEAL_ANIM_MS = 4200L
        const val RETRY_INTERVAL_MS = 2800L
        const val MAX_RETRIES = 2
    }
}
