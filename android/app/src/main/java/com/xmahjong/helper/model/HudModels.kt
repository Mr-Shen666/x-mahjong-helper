package com.xmahjong.helper.model

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable

const val MAJSOUL_CN_URL = "https://game.maj-soul.com/1/"

object HudOpacity {
    const val DEFAULT = 0.85f
    val range = 0.45f..0.95f
    fun clamp(value: Float) = if (value.isFinite()) value.coerceIn(range) else DEFAULT
}

data class AutoPlayConfig(
    val enabled: Boolean = false,
    val minDelaySec: Float = 0.8f,
    val maxDelaySec: Float = 2.5f,
    val autoNextMatch: Boolean = false
)

@Serializable
data class BotCandidateUi(
    val action: String = "",
    val tile: String? = null,
    val consumed: List<String> = emptyList(),
    @SerialName("prob_pct") val probPct: Float = 0f,
    val tsumogiri: Boolean = false,
    @SerialName("call_option_idx") val callOptionIdx: Int? = null,
    @SerialName("call_option_count") val callOptionCount: Int = 0
)

@Serializable
data class WaitUi(
    val tile: String = "",
    val left: Int = 0,
    @SerialName("ron_points") val ronPoints: Int? = null,
    @SerialName("tsumo_points") val tsumoPoints: Int? = null
)

@Serializable
data class HudPayload(
    @SerialName("in_game") val inGame: Boolean = false,
    @SerialName("game_ended") val gameEnded: Boolean = false,
    @SerialName("match_pending") val matchPending: Boolean = false,
    @SerialName("match_queuing") val matchQueuing: Boolean = false,
    @SerialName("decision_seq") val decisionSeq: Long = 0L,
    @SerialName("lobby_ws_id") val lobbyWsId: Int? = null,
    val status: String = "等待雀魂国服四人麻将对局…",
    @SerialName("frames_seen") val framesSeen: Long = 0,
    @SerialName("events_seen") val eventsSeen: Long = 0,
    @SerialName("our_seat") val ourSeat: Int? = null,
    val bakaze: String = "E",
    val kyoku: Int = 1,
    val honba: Int = 0,
    val kyotaku: Int = 0,
    @SerialName("turn_count") val turnCount: Int = 0,
    @SerialName("dora_markers") val doraMarkers: List<String> = emptyList(),
    @SerialName("hand_tiles") val handTiles: List<String> = emptyList(),
    @SerialName("drawn_tile") val drawnTile: String? = null,
    @SerialName("available_ops") val availableOps: List<String> = emptyList(),
    @SerialName("our_score") val ourScore: Int? = null,
    val shanten: Int? = null,
    @SerialName("is_furiten") val isFuriten: Boolean = false,
    val waits: List<WaitUi> = emptyList(),
    @SerialName("bot_ready") val botReady: Boolean = false,
    @SerialName("bot_forced") val botForced: Boolean = false,
    @SerialName("model_name") val modelName: String = "Epsilon-Prism v760",
    @SerialName("bot_candidates") val botCandidates: List<BotCandidateUi> = emptyList()
)
