package com.xmahjong.helper.autoplay

import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import android.util.Base64
import android.util.Log
import android.view.MotionEvent
import android.webkit.WebView
import com.xmahjong.helper.model.AutoPlayConfig
import com.xmahjong.helper.model.BotCandidateUi
import com.xmahjong.helper.model.HudPayload
import org.json.JSONObject
import org.json.JSONTokener
import kotlin.math.max
import kotlin.random.Random

/**
 * Automates Mahjong Soul web moves (including multi-option Chi/Pon/Kan secondary popups,
 * safe two-step Riichi, opening-deal grace delay) and Unity WebGL ranked auto-requeue
 * over the live authenticated Lobby WebSocket.
 */
class MajsoulAutoPlayer(
    private val webViewProvider: () -> WebView?,
    private val buildMatchGameFrame: (modeId: Int, msgId: Int, fallbackVersion: String) -> ByteArray?
) {
    private val handler = Handler(Looper.getMainLooper())
    @Volatile private var latestDecisionSeq: Long = 0L
    @Volatile private var currentlyInGame: Boolean = false
    private var lastActedSeq: Long = -1L
    private var lastRoundKey: String = ""
    private var roundStartedAtMs: Long = 0L
    private var wasGameEnded: Boolean = false
    private var pendingMoveRunnable: Runnable? = null
    private val pendingStepRunnables = mutableListOf<Runnable>()
    private var pendingRequeueRunnables = mutableListOf<Runnable>()

    fun onHudUpdate(hud: HudPayload, config: AutoPlayConfig) {
        latestDecisionSeq = hud.decisionSeq
        currentlyInGame = hud.inGame

        // 1. Handle Auto-Next-Match when a game transitions into ended state
        if (hud.gameEnded && !wasGameEnded) {
            wasGameEnded = true
            lastRoundKey = ""
            cancelPendingMove()
            if (config.autoNextMatch) {
                scheduleAutoNextMatch(config.rankedRoom.modeId, hud.lobbyWsId)
            }
            return
        }
        if (!hud.gameEnded) {
            wasGameEnded = false
            if (hud.inGame) {
                cancelPendingRequeue()
            }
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
            return
        }
        val top = hud.botCandidates.firstOrNull()
        if (top == null) {
            // Current decision window closed (action accepted / turn ended): cancel any pending retry
            cancelPendingMove()
            return
        }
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
        // On a newly started round, Majsoul plays a ~4.2s round-banner & tile-dealing
        // animation before the hand becomes clickable.
        val sinceRoundStart = SystemClock.uptimeMillis() - roundStartedAtMs
        val remainingAnimMs = (OPENING_DEAL_ANIM_MS - sinceRoundStart).coerceAtLeast(0L)
        val openingGraceMs = if (hud.turnCount == 0) {
            max(remainingAnimMs, OPENING_DEAL_ANIM_MS)
        } else {
            remainingAnimMs
        }
        val delayMs = baseDelayMs + openingGraceMs

        scheduleAttempt(hud, top, delayMs, attempt = 0)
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
            executeDecision(snapshotHud, cand, attempt)

            // Self-healing retry: if an animation swallowed the click and the same
            // decision is still open 2.8s later, retry up to 2 times.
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
                val pt = resolveDiscardCoord(hud, cand) ?: return
                doubleTapTile(wv, hud.decisionSeq, pt)
            }
            "reach" -> {
                val pt = if (cand.tile != null) resolveDiscardCoord(hud, cand) else null
                if (attempt == 1 && pt != null) {
                    // Retry #1: if Attempt 0's Reach button succeeded and only the discard tap
                    // was swallowed during transition, re-tap the discard tile alone.
                    doubleTapTile(wv, hud.decisionSeq, pt)
                } else {
                    // Attempt 0 (or final fallback Attempt 2 if both prior attempts failed):
                    // click Reach (always at slot >= 1, distinct from slot 0 Cancel/Pass), wait
                    // for tile-select mode (~620 ms), then double-tap the chosen discard tile.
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
                val hasSecondary = cand.callOptionCount > 1 && cand.callOptionIdx != null
                val secondaryPt = if (hasSecondary) {
                    val idx = cand.callOptionIdx!!
                    if (cand.action == "ankan" || cand.action == "kakan") {
                        kanCandidatePos(idx, cand.callOptionCount)
                    } else {
                        candidatePos(idx, cand.callOptionCount)
                    }
                } else {
                    null
                }

                if (attempt == 1 && secondaryPt != null) {
                    // Retry #1: popup is likely already open — tap secondary candidate directly
                    tapNormalized(wv, secondaryPt.first, secondaryPt.second)
                } else {
                    clickActionButton(wv, hud.availableOps, cand.action)
                    if (secondaryPt != null) {
                        postStepDelayed(450L) {
                            if (latestDecisionSeq == hud.decisionSeq) {
                                tapNormalized(wv, secondaryPt.first, secondaryPt.second)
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

    private fun doubleTapTile(wv: WebView, seq: Long, pt: Pair<Double, Double>) {
        tapNormalized(wv, pt.first, pt.second)
        postStepDelayed(135L) {
            if (latestDecisionSeq == seq) {
                tapNormalized(wv, pt.first, pt.second)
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
        // Mahjong Soul renders ankan, kakan, and daiminkan as a single unified "杠" button.
        val canonicalTarget = canonicalButtonOp(targetOp)
        val ops = buildList {
            availableOps.forEach { add(canonicalButtonOp(it)) }
            if (!contains(canonicalTarget)) add(canonicalTarget)
            // Majsoul always places the "跳过" (Pass) button at slot 0 whenever any action button shows
            if (!contains("pass")) add("pass")
        }
        val sorted = ops.distinct().sortedBy { opPriority(it) }
        val rawIdx = sorted.indexOf(canonicalTarget)
        // Guard against out-of-range indices so they never silently coerce to slot 0 (Pass/跳过).
        if (rawIdx < 0 || rawIdx > ACTIONS.lastIndex) {
            Log.w(TAG, "clickActionButton: $targetOp resolves to slot $rawIdx (sorted=$sorted); skipping tap")
            return
        }
        val pt = ACTIONS[rawIdx]
        tapNormalized(wv, pt.first, pt.second)
    }

    /**
     * Post-game auto-requeue compatible with both Unity WebGL (via live Lobby WebSocket
     * binary Protobuf `.lq.Lobby.matchGame` injection) and legacy LayaAir (`app.NetAgent`).
     */
    private fun scheduleAutoNextMatch(modeId: Int, lobbyWsId: Int?) {
        cancelPendingRequeue()

        // Tap settlement "Confirm" button multiple times to clear score / rank / bond popups
        val confirmDelays = listOf(5500L, 8500L, 11500L, 14500L)
        for (d in confirmDelays) {
            val r = Runnable {
                if (currentlyInGame) return@Runnable
                webViewProvider()?.let { wv ->
                    tapNormalized(wv, 14.3, 8.2)
                }
            }
            pendingRequeueRunnables.add(r)
            handler.postDelayed(r, d)
        }

        // Send `.lq.Lobby.matchGame` over the live Lobby WebSocket (works on Unity WebGL!)
        val requeueDelays = listOf(16500L, 23000L)
        for (d in requeueDelays) {
            val r = Runnable {
                if (currentlyInGame) return@Runnable
                sendLobbyMatchGame(modeId, lobbyWsId)
            }
            pendingRequeueRunnables.add(r)
            handler.postDelayed(r, d)
        }
    }

    private fun sendLobbyMatchGame(modeId: Int, preferredWsId: Int?) {
        val wv = webViewProvider() ?: return
        val wsArg = preferredWsId?.toString() ?: "null"
        wv.evaluateJavascript("window.__xmhLobbyInfo ? window.__xmhLobbyInfo($wsArg) : ''") { raw ->
            if (currentlyInGame) return@evaluateJavascript
            val info = runCatching {
                when (val parsed = JSONTokener(raw).nextValue()) {
                    is JSONObject -> parsed
                    is String -> if (parsed.isNotBlank()) JSONObject(parsed) else null
                    else -> null
                }
            }.getOrNull()

            if (info?.optBoolean("ok") == true) {
                val wsId = info.optInt("wsId", -1)
                val nextMsgId = info.optInt("nextMsgId", 1001)
                val webglVer = info.optString("ver", "")
                val frameBytes = buildMatchGameFrame(modeId, nextMsgId, webglVer)
                if (wsId > 0 && frameBytes != null && frameBytes.isNotEmpty()) {
                    val b64 = Base64.encodeToString(frameBytes, Base64.NO_WRAP)
                    wv.evaluateJavascript("window.__xmhSendBinary($wsId, '$b64')") { res ->
                        Log.i(TAG, "Unity WS auto-requeue mode=$modeId ws=$wsId res=$res")
                    }
                    return@evaluateJavascript
                }
            }

            // Legacy LayaAir fallback
            val fallbackJs = """
                (function() {
                  try {
                    if (window.app && app.NetAgent && app.NetAgent.sendReq2Lobby) {
                      app.NetAgent.sendReq2Lobby('Lobby', 'matchGame', { match_mode: $modeId }, function(){});
                      return 'queued_legacy:$modeId';
                    }
                  } catch (e) { return 'err:' + e; }
                  return 'no_lobby';
                })();
            """.trimIndent()
            wv.evaluateJavascript(fallbackJs) { res ->
                Log.i(TAG, "Legacy auto-requeue mode=$modeId res=$res")
            }
        }
    }

    private fun candidatePos(idx: Int, len: Int): Pair<Double, Double>? {
        if (len <= 0) return null
        val slot = ((-(len / 2.0) + idx + 0.5) * 2.0 + 5.0).toInt()
        return CANDIDATES.getOrNull(slot)
    }

    private fun kanCandidatePos(idx: Int, len: Int): Pair<Double, Double>? {
        if (len <= 0) return null
        val slot = ((-(len / 2.0) + idx + 0.5) * 2.0 + 3.0).toInt()
        return CANDIDATES_KAN.getOrNull(slot)
    }

    /**
     * Converts 16:9 normalized coordinate (x in 0..16, y in 0..9) into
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
        pendingStepRunnables.forEach { handler.removeCallbacks(it) }
        pendingStepRunnables.clear()
    }

    private fun cancelPendingRequeue() {
        pendingRequeueRunnables.forEach { handler.removeCallbacks(it) }
        pendingRequeueRunnables.clear()
    }

    private fun stripAka(tile: String): String =
        if (tile.endsWith("r")) tile.dropLast(1) else tile

    private fun canonicalButtonOp(op: String): String = when (op) {
        "ankan", "kakan" -> "kan"
        else -> op
    }

    private fun opPriority(op: String): Int = when (op) {
        "pass" -> 0
        "zimo", "ron", "hora" -> 1
        "reach", "daiminkan" -> 2
        "pon", "kan", "ankan", "kakan" -> 3
        "chi" -> 4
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

        private val CANDIDATES = arrayOf(
            3.6625 to 6.3,
            4.49625 to 6.3,
            5.33 to 6.3,
            6.16375 to 6.3,
            6.9975 to 6.3,
            7.83125 to 6.3,
            8.665 to 6.3,
            9.49875 to 6.3,
            10.3325 to 6.3,
            11.16625 to 6.3,
            12.0 to 6.3
        )

        private val CANDIDATES_KAN = arrayOf(
            4.325 to 6.3,
            5.4915 to 6.3,
            6.6583 to 6.3,
            7.825 to 6.3,
            8.9917 to 6.3,
            10.1583 to 6.3,
            11.325 to 6.3
        )
    }
}
