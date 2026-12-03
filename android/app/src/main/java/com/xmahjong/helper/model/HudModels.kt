package com.xmahjong.helper.model

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable

enum class GamePlatform(
    val displayName: String,
    val bridgeId: String,
    val url: String
) {
    MAJSOUL_CN("雀魂国服", "majsoul", "https://game.maj-soul.com/1/"),
    MAJSOUL_JP("雀魂日服", "majsoul", "https://game.mahjongsoul.com/"),
    MAJSOUL_EN("雀魂国际服", "majsoul", "https://mahjongsoul.game.yo-star.com/"),
    TENHOU("天凤", "tenhou", "https://tenhou.net/4/")
}

enum class MajsoulRankedRoom(
    val label: String,
    val modeId: Int,
    val players: Int
) {
    BRONZE_4E("铜之间 · 四人东", 2, 4),
    BRONZE_4S("铜之间 · 四人南", 3, 4),
    SILVER_4E("银之间 · 四人东", 5, 4),
    SILVER_4S("银之间 · 四人南", 6, 4),
    GOLD_4E("金之间 · 四人东", 8, 4),
    GOLD_4S("金之间 · 四人南", 9, 4),
    JADE_4E("玉之间 · 四人东", 11, 4),
    JADE_4S("玉之间 · 四人南", 12, 4),
    THRONE_4E("王座之间 · 四人东", 15, 4),
    THRONE_4S("王座之间 · 四人南", 16, 4),
    BRONZE_3E("铜之间 · 三人东", 17, 3),
    BRONZE_3S("铜之间 · 三人南", 18, 3),
    SILVER_3E("银之间 · 三人东", 19, 3),
    SILVER_3S("银之间 · 三人南", 20, 3),
    GOLD_3E("金之间 · 三人东", 21, 3),
    GOLD_3S("金之间 · 三人南", 22, 3),
    JADE_3E("玉之间 · 三人东", 23, 3),
    JADE_3S("玉之间 · 三人南", 24, 3),
    THRONE_3E("王座之间 · 三人东", 25, 3),
    THRONE_3S("王座之间 · 三人南", 26, 3);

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
    @SerialName("agari_rate") val agariRate: Double? = null
)

@Serializable
data class DiscardOptionUi(
    val tile: String = "",
    val shanten: Int = 0,
    @SerialName("waits_total") val waitsTotal: Int = 0,
    @SerialName("avg_agari_rate") val avgAgariRate: Double = 0.0,
    @SerialName("mixed_round_point") val mixedRoundPoint: Double = 0.0,
    @SerialName("deal_in_risk") val dealInRisk: Double? = null
)

@Serializable
data class OpponentUi(
    val seat: Int = 0,
    @SerialName("relative_seat") val relativeSeat: String = "",
    val score: Int = 25000,
    @SerialName("is_riichi") val isRiichi: Boolean = false,
    @SerialName("tenpai_rate") val tenpaiRate: Double = 0.0,
    @SerialName("expected_point") val expectedPoint: Int = 0
)

@Serializable
data class HudPayload(
    val platform: String = "majsoul",
    @SerialName("in_game") val inGame: Boolean = false,
    @SerialName("game_ended") val gameEnded: Boolean = false,
    @SerialName("decision_seq") val decisionSeq: Long = 0L,
    @SerialName("lobby_ws_id") val lobbyWsId: Int? = null,
    val status: String = "待机中",
    @SerialName("frames_seen") val framesSeen: Long = 0,
    @SerialName("events_seen") val eventsSeen: Long = 0,
    @SerialName("num_players") val numPlayers: Int = 4,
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
    @SerialName("avg_agari_rate") val avgAgariRate: Double? = null,
    @SerialName("dama_point") val damaPoint: Double? = null,
    @SerialName("riichi_point") val riichiPoint: Double? = null,
    @SerialName("mixed_round_point") val mixedRoundPoint: Double? = null,
    @SerialName("waits_total") val waitsTotal: Int? = null,
    val waits: List<WaitUi> = emptyList(),
    @SerialName("best_attack_discard") val bestAttackDiscard: String? = null,
    @SerialName("best_defence_discard") val bestDefenceDiscard: String? = null,
    @SerialName("discard_options") val discardOptions: List<DiscardOptionUi> = emptyList(),
    @SerialName("bot_ready") val botReady: Boolean = false,
    @SerialName("bot_forced") val botForced: Boolean = false,
    @SerialName("model_name") val modelName: String = "style_reach_high",
    @SerialName("bot_candidates") val botCandidates: List<BotCandidateUi> = emptyList(),
    val opponents: List<OpponentUi> = emptyList()
)
