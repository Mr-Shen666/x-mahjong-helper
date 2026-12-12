package com.xmahjong.helper.ai

import ai.onnxruntime.OrtEnvironment
import ai.onnxruntime.OrtSession
import android.content.Context
import android.util.Log
import com.epsilon.core.Action
import com.epsilon.core.Tile
import com.epsilon.core.TurnEvent
import com.epsilon.replay.TileNotation
import com.xmahjong.helper.model.BotCandidateUi
import java.util.Locale
import kotlin.math.exp

class PrismOnnxRunner(context: Context) : AutoCloseable {

    data class Result(val candidates: List<BotCandidateUi>, val forced: Boolean)

    private val decision by lazy { PrismDecision() }
    private val env: OrtEnvironment by lazy { OrtEnvironment.getEnvironment() }

    private var inference: PrismInference? = null

    val isReady: Boolean
        get() = inference != null

    init {
        try {
            val modelFile = PrismModelCache.resolve(context)
            OrtSession.SessionOptions().use { options ->
                options.setOptimizationLevel(OrtSession.SessionOptions.OptLevel.ALL_OPT)
                options.setIntraOpNumThreads(1)
                options.addConfigEntry("session.intra_op.allow_spinning", "0")
                inference = PrismInference.open(env, modelFile.absolutePath, options)
            }
            Log.i(TAG, "Loaded Epsilon-Prism v760: ${modelFile.absolutePath}")
        } catch (e: Exception) {
            Log.w(TAG, "Epsilon-Prism v760 unavailable; recommendations disabled", e)
            close()
        } catch (e: LinkageError) {
            Log.w(TAG, "ONNX Runtime unavailable; recommendations disabled", e)
            close()
        }
    }

    fun reset() {
        if (isReady) decision.reset()
    }

    fun evaluate(events: String): Result? {
        val model = inference ?: return null
        return try {
            try {
                if (!decision.accept(events)) return null
            } catch (e: Exception) {
                // Only a partially applied event stream invalidates the reconstructed round.
                decision.reset()
                throw e
            }
            val actions = decision.candidates()
            if (actions.isEmpty()) return Result(emptyList(), false)
            if (actions.size == 1) return Result(listOf(candidate(actions[0], 100f)), true)
            val scores = model.scores(decision.encode(actions))
            val order = decision.rank(actions, scores)
            val maximum = scores[order.first()]
            val weights = scores.map { exp((it - maximum) / DISPLAY_TEMP) }
            val total = weights.sum()
            Result(order.take(3).map { candidate(actions[it], 100f * weights[it] / total) }, false)
        } catch (e: Exception) {
            Log.e(TAG, "Epsilon-Prism v760 decision failed", e)
            Result(emptyList(), false)
        } catch (e: LinkageError) {
            Log.e(TAG, "Epsilon-Prism v760 runtime unavailable", e)
            close()
            Result(emptyList(), false)
        }
    }

    private fun candidate(action: Action, percent: Float): BotCandidateUi {
        val type = action.type()
        val source = decision.lastEvent() as? TurnEvent.ResponseSource
        val hand = decision.ownHand()

        fun tile(type: Int, red: Boolean = false): String =
            TileNotation.formatPhysicalTile(type * 4 + if (red) 0 else 1)

        fun tiles(types: List<Int>, useRed: Boolean): List<String> {
            val redIndex = if (useRed) types.indexOfFirst(Tile::canBeAka) else -1
            return types.mapIndexed { index, id -> tile(id, index == redIndex) }
        }

        val main = when (type) {
            Action.Type.DAHAI, Action.Type.RIICHI_DAHAI -> tile(action.tileType(), action.usesAkaTileFromHand())
            Action.Type.CHI, Action.Type.PON, Action.Type.DAIMINKAN, Action.Type.RON_AGARI ->
                source?.let { tile(it.tileType(), it.isAkaTile) }
            Action.Type.ANKAN, Action.Type.KAKAN -> tile(action.tileType(), hand.hasAkaTile(action.tileType()))
            Action.Type.TSUMO_AGARI -> (decision.lastEvent() as? TurnEvent.Draw)?.let {
                TileNotation.formatPhysicalTile(it.physicalTileId())
            }
            else -> null
        }
        val consumed = when (type) {
            Action.Type.CHI -> tiles(action.chiTileTypes().filter { it != source?.tileType() }, action.usesAkaTileFromHand())
            Action.Type.PON -> tiles(List(2) { action.tileType() }, action.usesAkaTileFromHand())
            Action.Type.ANKAN -> tiles(List(4) { action.tileType() }, hand.hasAkaTile(action.tileType()))
            Action.Type.DAIMINKAN -> tiles(List(3) { action.tileType() }, hand.hasAkaTile(action.tileType()))
            Action.Type.KAKAN -> listOfNotNull(main)
            else -> emptyList()
        }
        val name = when (type) {
            Action.Type.RIICHI_DAHAI -> "reach"
            Action.Type.RON_AGARI, Action.Type.TSUMO_AGARI -> "hora"
            Action.Type.KYUSHU_KYUHAI -> "kyushu"
            else -> type.name.lowercase(Locale.ROOT)
        }
        val tsumogiri = (type == Action.Type.DAHAI || type == Action.Type.RIICHI_DAHAI)
            && action.tileSelection().isTsumogiri
        return BotCandidateUi(name, main, consumed, percent, tsumogiri)
    }

    override fun close() {
        val active = inference
        inference = null
        active?.close()
    }

    companion object {
        private const val TAG = "PrismOnnxRunner"
        private const val DISPLAY_TEMP = 0.10f
    }
}
