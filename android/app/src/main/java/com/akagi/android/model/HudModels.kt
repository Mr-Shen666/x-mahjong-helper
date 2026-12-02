package com.akagi.android.model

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

@Serializable
data class BotCandidateUi(
    val action: String = "",
    val tile: String? = null,
    val consumed: List<String> = emptyList(),
    @SerialName("prob_pct") val probPct: Float = 0f,
    val tsumogiri: Boolean = false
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
    val score: Int = 25000,
    @SerialName("is_riichi") val isRiichi: Boolean = false,
    @SerialName("tenpai_rate") val tenpaiRate: Double = 0.0
)

@Serializable
data class HudPayload(
    val platform: String = "majsoul",
    @SerialName("in_game") val inGame: Boolean = false,
    val status: String = "等待对局开始…",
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
    @SerialName("our_score") val ourScore: Int? = null,
    val shanten: Int? = null,
    @SerialName("is_furiten") val isFuriten: Boolean = false,
    @SerialName("avg_agari_rate") val avgAgariRate: Double? = null,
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
