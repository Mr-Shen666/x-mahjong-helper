package com.akagi.android.autoplay

import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import android.util.Log
import android.view.MotionEvent
import android.webkit.WebView
import com.akagi.android.model.AutoPlayConfig
import com.akagi.android.model.BotCandidateUi
import com.akagi.android.model.HudPayload
import kotlin.math.max
import kotlin.random.Random

/**
 * Automates Mahjong Soul web moves and post-game ranked requeue inside the WebView,
 * using Akagi's calibrated 16:9 normalized coordinate table.
 */
class MajsoulAutoPlayer(
    private val webViewProvider: () -> WebView?
) {
    private val handler = Handler(Looper.getMainLooper())
    @Volatile private var latestDecisionSeq: Long = 0L
    private var lastActedSeq: Long = -1L
    private var wasGameEnded: Boolean = false
    private var pendingMoveRunnable: Runnable? = null
    private var pendingRequeueRunnables = mutableListOf<Runnable>()

    fun onHudUpdate(hud: HudPayload, config: AutoPlayConfig) {
        latestDecisionSeq = hud.decisionSeq

        // 1. Handle Auto-Next-Match when a game transitions into ended state
        if (hud.gameEnded && !wasGameEnded) {
            wasGameEnded = true
            cancelPendingMove()
            if (config.autoNextMatch && hud.platform == "majsoul") {
                scheduleAutoNextMatch(config.rankedRoom.modeId)
            }
            return
        }
        if (!hud.gameEnded) {
            wasGameEnded = false
            if (hud.inGame) {
                cancelPendingRequeue()
            }
        }

        // 2. Handle Auto-Play during live matches
        if (!config.enabled || !hud.inGame || hud.platform != "majsoul") {
            return
        }
        val top = hud.botCandidates.firstOrNull() ?: return
        if (hud.decisionSeq <= 0L || hud.decisionSeq == lastActedSeq) {
            return
        }

        lastActedSeq = hud.decisionSeq
        cancelPendingMove()

        val minMs = (config.minDelaySec.coerceAtLeast(0.1f) * 1000f).toLong()
        val maxMs = (max(config.maxDelaySec, config.minDelaySec) * 1000f).toLong()
        val baseDelayMs = if (maxMs > minMs) {
            Random.nextLong(minMs, maxMs + 1)
        } else {
            minMs
        }
        // On the dealer's very first turn of a round (turnCount == 0), Majsoul plays a ~4.2s
        // round-banner & tile-dealing animation before the hand becomes clickable.
        val openingGraceMs = if (hud.turnCount == 0) OPENING_DEAL_ANIM_MS else 0L
        val delayMs = baseDelayMs + openingGraceMs

        val snapshotHud = hud
        scheduleAttempt(snapshotHud, top, delayMs, attempt = 0)
    }

    private fun scheduleAttempt(
        snapshotHud: HudPayload,
        cand: BotCandidateUi,
        delayMs: Long,
        attempt: Int
    ) {
        val runnable = Runnable {
            // Abort if a newer decision already arrived (prevents stale misclicks)
            if (latestDecisionSeq != snapshotHud.decisionSeq) return@Runnable
            executeDecision(snapshotHud, cand)

            // Self-healing retry: if an animation swallowed the click and the same
            // decision is still open 2.8s later, retry up to 2 times.
            if (attempt < MAX_RETRIES) {
                scheduleAttempt(snapshotHud, cand, RETRY_INTERVAL_MS, attempt + 1)
            }
        }
        pendingMoveRunnable = runnable
        handler.postDelayed(runnable, delayMs)
    }

    private fun executeDecision(hud: HudPayload, cand: BotCandidateUi) {
        val wv = webViewProvider() ?: return
        when (cand.action) {
            "dahai" -> {
                val pt = resolveDiscardCoord(hud, cand) ?: return
                // Tap twice (130ms apart) so both single-click and double-click Majsoul settings work
                tapNormalized(wv, pt.first, pt.second)
                handler.postDelayed({
                    if (latestDecisionSeq == hud.decisionSeq) {
                        tapNormalized(wv, pt.first, pt.second)
                    }
                }, 130L)
            }
            "reach" -> {
                // Step 1: Click the Riichi button (with "pass" guaranteed at slot 0 -> Riichi at slot 1+)
                clickActionButton(wv, hud.availableOps, "reach")
                // Step 2: After Majsoul enters riichi-discard selection mode, click the predicted tile
                if (cand.tile != null) {
                    val pt = resolveDiscardCoord(hud, cand)
                    if (pt != null) {
                        handler.postDelayed({
                            if (latestDecisionSeq == hud.decisionSeq) {
                                tapNormalized(wv, pt.first, pt.second)
                                handler.postDelayed({
                                    if (latestDecisionSeq == hud.decisionSeq) {
                                        tapNormalized(wv, pt.first, pt.second)
                                    }
                                }, 140L)
                            }
                        }, 550L)
                    }
                }
            }
            "hora" -> {
                val op = if (hud.availableOps.contains("zimo")) "zimo" else "ron"
                clickActionButton(wv, hud.availableOps, op)
            }
            "pon", "chi", "daiminkan", "ankan", "kakan", "kyushu", "kita", "pass" -> {
                clickActionButton(wv, hud.availableOps, cand.action)
            }
        }
    }

    /**
     * `hud.handTiles` is the exact Majsoul-sorted closed hand WITHOUT `drawnTile`
     * (length 13, 10, 7, 4, or 1). When a drawn tile exists, it sits at
     * `TILES[closed.size] + TSUMO_SPACE` to the right of the closed hand.
     */
    private fun resolveDiscardCoord(
        hud: HudPayload,
        cand: BotCandidateUi
    ): Pair<Double, Double>? {
        val targetTile = cand.tile ?: return null
        val closed = hud.handTiles

        // Case 1: Tsumogiri (discarding the just-drawn tile on the far right)
        if (cand.tsumogiri && hud.drawnTile != null) {
            val slot = closed.size.coerceIn(0, TILES.lastIndex)
            val base = TILES[slot]
            return Pair(base.first + TSUMO_SPACE, base.second)
        }

        // Case 2: Exact match in sorted closed hand (e.g. "5mr" vs "5m")
        val exactIdx = closed.indexOfFirst { it == targetTile }
        if (exactIdx >= 0) {
            return TILES[exactIdx.coerceIn(0, TILES.lastIndex)]
        }

        // Case 3: Matches the drawn tile
        if (hud.drawnTile != null &&
            (hud.drawnTile == targetTile || stripAka(hud.drawnTile) == stripAka(targetTile))
        ) {
            val slot = closed.size.coerceIn(0, TILES.lastIndex)
            val base = TILES[slot]
            return Pair(base.first + TSUMO_SPACE, base.second)
        }

        // Case 4: Fallback match ignoring red-5 distinction in closed hand
        val fallbackIdx = closed.indexOfFirst { stripAka(it) == stripAka(targetTile) }
        if (fallbackIdx >= 0) {
            return TILES[fallbackIdx.coerceIn(0, TILES.lastIndex)]
        }

        return null
    }

    private fun clickActionButton(
        wv: WebView,
        availableOps: List<String>,
        targetOp: String
    ) {
        val ops = buildList {
            addAll(availableOps)
            if (!contains(targetOp)) add(targetOp)
            // Majsoul always places the "跳过" (Pass) button at slot 0 whenever any action button shows
            if (!contains("pass")) add("pass")
        }
        val sorted = ops.distinct().sortedBy { opPriority(it) }
        val slotIdx = sorted.indexOf(targetOp).coerceIn(0, ACTIONS.lastIndex)
        val pt = ACTIONS[slotIdx]
        tapNormalized(wv, pt.first, pt.second)
    }

    private fun scheduleAutoNextMatch(modeId: Int) {
        cancelPendingRequeue()
        // Tap settlement "Confirm" button multiple times to clear score / rank / bond popups
        val confirmDelays = listOf(5500L, 8500L, 11500L)
        for (d in confirmDelays) {
            val r = Runnable {
                webViewProvider()?.let { wv ->
                    tapNormalized(wv, 14.3, 8.2)
                }
            }
            pendingRequeueRunnables.add(r)
            handler.postDelayed(r, d)
        }

        // Request next ranked match directly via Majsoul's Lobby WebSocket client
        val requeue = Runnable {
            val wv = webViewProvider() ?: return@Runnable
            val js = """
                (function() {
                  try {
                    if (window.app && app.NetAgent && app.NetAgent.sendReq2Lobby) {
                      app.NetAgent.sendReq2Lobby('Lobby', 'matchGame', { match_mode: $modeId }, function(){});
                      return 'queued:$modeId';
                    }
                  } catch (e) { return 'err:' + e; }
                  return 'no_lobby';
                })();
            """.trimIndent()
            wv.evaluateJavascript(js) { res ->
                Log.i(TAG, "Auto-requeue mode=$modeId result=$res")
            }
        }
        pendingRequeueRunnables.add(requeue)
        handler.postDelayed(requeue, 14500L)
    }

    /**
     * Converts Akagi's 16:9 normalized coordinate (x in 0..16, y in 0..9) into
     * actual WebView pixel coordinates accounting for letterboxing/pillarboxing,
     * then dispatches a realistic Android touch event.
     */
    private fun tapNormalized(wv: WebView, xNorm: Double, yNorm: Double) {
        val w = wv.width.toDouble()
        val h = wv.height.toDouble()
        if (w <= 0.0 || h <= 0.0) return

        val targetAspect = 16.0 / 9.0
        val viewAspect = w / h
        val canvasW: Double
        val canvasH: Double
        val offsetX: Double
        val offsetY: Double

        if (viewAspect > targetAspect) {
            canvasH = h
            canvasW = h * targetAspect
            offsetX = (w - canvasW) / 2.0
            offsetY = 0.0
        } else {
            canvasW = w
            canvasH = w / targetAspect
            offsetX = 0.0
            offsetY = (h - canvasH) / 2.0
        }

        val jitterX = Random.nextDouble(-4.0, 4.0)
        val jitterY = Random.nextDouble(-4.0, 4.0)
        val px = (offsetX + (xNorm / 16.0) * canvasW + jitterX).toFloat()
        val py = (offsetY + (yNorm / 9.0) * canvasH + jitterY).toFloat()

        val downTime = SystemClock.uptimeMillis()
        val down = MotionEvent.obtain(downTime, downTime, MotionEvent.ACTION_DOWN, px, py, 0)
        wv.dispatchTouchEvent(down)
        down.recycle()

        val dwellMs = Random.nextLong(45L, 85L)
        handler.postDelayed({
            val upTime = SystemClock.uptimeMillis()
            val up = MotionEvent.obtain(downTime, upTime, MotionEvent.ACTION_UP, px, py, 0)
            wv.dispatchTouchEvent(up)
            up.recycle()
        }, dwellMs)
    }

    fun cancelAll() {
        cancelPendingMove()
        cancelPendingRequeue()
    }

    private fun cancelPendingMove() {
        pendingMoveRunnable?.let { handler.removeCallbacks(it) }
        pendingMoveRunnable = null
    }

    private fun cancelPendingRequeue() {
        pendingRequeueRunnables.forEach { handler.removeCallbacks(it) }
        pendingRequeueRunnables.clear()
    }

    private fun stripAka(tile: String): String =
        if (tile.endsWith("r")) tile.dropLast(1) else tile

    private fun opPriority(op: String): Int = when (op) {
        "pass" -> 0
        "zimo", "ron", "hora" -> 1
        "reach", "daiminkan" -> 2
        "pon", "ankan", "kakan" -> 3
        "chi", "kita" -> 4
        "kyushu" -> 5
        else -> 99
    }

    companion object {
        private const val TAG = "MajsoulAutoPlayer"
        private const val TSUMO_SPACE = 0.246875
        private const val OPENING_DEAL_ANIM_MS = 4200L
        private const val RETRY_INTERVAL_MS = 2800L
        private const val MAX_RETRIES = 2

        private val TILES = arrayOf(
            2.23125 to 8.3625,
            3.021875 to 8.3625,
            3.8125 to 8.3625,
            4.603125 to 8.3625,
            5.39375 to 8.3625,
            6.184375 to 8.3625,
            6.975 to 8.3625,
            7.765625 to 8.3625,
            8.55625 to 8.3625,
            9.346875 to 8.3625,
            10.1375 to 8.3625,
            10.928125 to 8.3625,
            11.71875 to 8.3625,
            12.509375 to 8.3625
        )

        private val ACTIONS = arrayOf(
            10.875 to 7.0,
            8.6375 to 7.0,
            6.4 to 7.0,
            10.875 to 5.9,
            8.6375 to 5.9,
            6.4 to 5.9,
            10.875 to 4.8,
            8.6375 to 4.8,
            6.4 to 4.8
        )
    }
}
