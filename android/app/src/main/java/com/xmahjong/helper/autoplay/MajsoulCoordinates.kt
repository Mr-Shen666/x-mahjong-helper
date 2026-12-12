package com.xmahjong.helper.autoplay

import com.xmahjong.helper.model.BotCandidateUi
import com.xmahjong.helper.model.HudPayload

/**
 * 16:9 normalized coordinate tables (x in 0..16, y in 0..9) and slot resolution
 * for Mahjong Soul CN's Unity WebGL canvas.
 */
internal object MajsoulCoordinates {

    private const val TSUMO_SPACE = 0.246875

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

    /**
     * `hud.handTiles` is the exact Majsoul-sorted closed hand WITHOUT `drawnTile`
     * (length 13, 10, 7, 4, or 1). When a drawn tile exists, it sits at
     * `TILES[closed.size] + TSUMO_SPACE` to the right of the closed hand.
     */
    fun resolveDiscardCoord(hud: HudPayload, cand: BotCandidateUi): Pair<Double, Double>? {
        val targetTile = cand.tile ?: return null
        val closed = hud.handTiles

        // Case 1: Tsumogiri (discarding the just-drawn tile on the far right)
        if (cand.tsumogiri && hud.drawnTile != null) {
            val base = TILES[closed.size.coerceIn(0, TILES.lastIndex)]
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
            val base = TILES[closed.size.coerceIn(0, TILES.lastIndex)]
            return Pair(base.first + TSUMO_SPACE, base.second)
        }

        // Case 4: Fallback match ignoring red-5 distinction in closed hand
        val fallbackIdx = closed.indexOfFirst { stripAka(it) == stripAka(targetTile) }
        if (fallbackIdx >= 0) {
            return TILES[fallbackIdx.coerceIn(0, TILES.lastIndex)]
        }

        return null
    }

    /**
     * Resolves an action button coordinate or returns null if the resolved slot is out of range
     * (never silently coercing to slot 0 Pass/跳过).
     */
    fun resolveActionButton(
        availableOps: List<String>,
        targetOp: String
    ): Pair<Double, Double>? {
        val canonicalTarget = canonicalButtonOp(targetOp)
        val ops = buildList {
            availableOps.forEach { add(canonicalButtonOp(it)) }
            if (!contains(canonicalTarget)) add(canonicalTarget)
            if (!contains("pass")) add("pass")
        }
        val sorted = ops.distinct().sortedBy(::opPriority)
        val rawIdx = sorted.indexOf(canonicalTarget)
        return ACTIONS.getOrNull(rawIdx)
    }

    fun resolveSecondaryCallOption(cand: BotCandidateUi): Pair<Double, Double>? {
        if (cand.callOptionCount <= 1) return null
        val idx = cand.callOptionIdx ?: return null
        return if (cand.action == "ankan" || cand.action == "kakan") {
            kanCandidatePos(idx, cand.callOptionCount)
        } else {
            candidatePos(idx, cand.callOptionCount)
        }
    }

    /**
     * Converts a 16:9 normalized coordinate (x in 0..16, y in 0..9) into actual pixel
     * coordinates inside a container of size [viewWidth] x [viewHeight], accounting for
     * letterboxing/pillarboxing (e.g., 2378x1080 -> 1920x1080 centered at offsetX = 229).
     */
    fun normalizedToPixel(
        viewWidth: Int,
        viewHeight: Int,
        xNorm: Double,
        yNorm: Double
    ): Pair<Double, Double>? {
        if (viewWidth <= 0 || viewHeight <= 0) return null
        val w = viewWidth.toDouble()
        val h = viewHeight.toDouble()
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

        return Pair(
            offsetX + (xNorm / 16.0) * canvasW,
            offsetY + (yNorm / 9.0) * canvasH
        )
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
}
