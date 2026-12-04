package com.xmahjong.helper.model

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable

const val MAJSOUL_CN_URL = "https://game.maj-soul.com/1/"

enum class MajsoulRankedRoom(
    val label: String,
    val modeId: Int
) {
    BRONZE_4E("铜之间 · 四人东", 2),
    BRONZE_4S("铜之间 · 四人南", 3),
    SILVER_4E("银之间 · 四人东", 5),
    SILVER_4S("银之间 · 四人南", 6),
    GOLD_4E("金之间 · 四人东", 8),
    GOLD_4S("金之间 · 四人南", 9),
    JADE_4E("玉之间 · 四人东", 11),
    JADE_4S("玉之间 · 四人南", 12),
    THRONE_4E("王座之间 · 四人东", 15),
    THRONE_4S("王座之间 · 四人南", 16);

    companion object {
        fun fromModeId(id: Int): MajsoulRankedRoom =
            entries.firstOrNull { it.modeId == id } ?: GOLD_4S
    }
}

data class AutoPlayConfig(
    val enabled: Boolean = false,
    val minDelaySec: Float = 0.8f,
    val maxDelaySec: Float = 2.5f,
    val autoNextMatch: Boolean = false,
    val rankedRoom: MajsoulRankedRoom = MajsoulRankedRoom.GOLD_4S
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
data class OpponentUi(
    val seat: Int = 0,
    @SerialName("relative_seat") val relativeSeat: String = "",
    val score: Int = 25000,
    @SerialName("is_riichi") val isRiichi: Boolean = false,
    @SerialName("tenpai_rate") val tenpaiRate: Double = 0.0
)

@Serializable
data class HudPayload(
    @SerialName("in_game") val inGame: Boolean = false,
    @SerialName("game_ended") val gameEnded: Boolean = false,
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
    @SerialName("model_name") val modelName: String = "style_reach_high",
    @SerialName("bot_candidates") val botCandidates: List<BotCandidateUi> = emptyList(),
    val opponents: List<OpponentUi> = emptyList()
)
