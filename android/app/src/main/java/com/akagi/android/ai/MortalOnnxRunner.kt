package com.akagi.android.ai

import ai.onnxruntime.OnnxTensor
import ai.onnxruntime.OrtEnvironment
import ai.onnxruntime.OrtSession
import android.content.Context
import android.util.Log
import java.io.File
import java.nio.FloatBuffer

/**
 * Runs the exported Mortal v4 `style_reach_high.onnx` model on Android CPU via ONNX Runtime.
 * Input:  obs float32[1, 1012, 34]
 * Output: va  float32[1, 47]
 */
class MortalOnnxRunner(context: Context) : AutoCloseable {

    private val env: OrtEnvironment = OrtEnvironment.getEnvironment()
    private var session: OrtSession? = null

    val isReady: Boolean
        get() = session != null

    init {
        try {
            val modelFile = ensureModelFile(context, ASSET_NAME)
            val opts = OrtSession.SessionOptions().apply {
                setOptimizationLevel(OrtSession.SessionOptions.OptLevel.ALL_OPT)
                setIntraOpNumThreads(Runtime.getRuntime().availableProcessors().coerceIn(2, 4))
            }
            session = env.createSession(modelFile.absolutePath, opts)
            Log.i(TAG, "Loaded Mortal ONNX model: ${modelFile.absolutePath}")
        } catch (e: Exception) {
            Log.w(TAG, "Mortal ONNX model unavailable; falling back to native_bot", e)
            session = null
        }
    }

    private fun ensureModelFile(context: Context, assetName: String): File {
        val outFile = File(context.filesDir, assetName)
        if (!outFile.exists() || outFile.length() < 1_000_000L) {
            context.assets.open(assetName).use { input ->
                outFile.outputStream().use { output ->
                    input.copyTo(output, bufferSize = 64 * 1024)
                }
            }
        }
        return outFile
    }

    fun infer(obsFlat: FloatArray): FloatArray? {
        val sess = session ?: return null
        if (obsFlat.size != EXPECTED_OBS_LEN) {
            Log.w(TAG, "Unexpected obs length: ${obsFlat.size}, expected $EXPECTED_OBS_LEN")
            return null
        }
        return try {
            val tensor = OnnxTensor.createTensor(
                env,
                FloatBuffer.wrap(obsFlat),
                longArrayOf(1L, 1012L, 34L)
            )
            tensor.use { inputTensor ->
                sess.run(mapOf("obs" to inputTensor)).use { result ->
                    @Suppress("UNCHECKED_CAST")
                    val out = result[0].value as Array<FloatArray>
                    out[0]
                }
            }
        } catch (e: Exception) {
            Log.e(TAG, "Mortal ONNX inference failed", e)
            null
        }
    }

    override fun close() {
        session?.close()
        session = null
    }

    companion object {
        private const val TAG = "MortalOnnxRunner"
        private const val ASSET_NAME = "style_reach_high.onnx"
        private const val EXPECTED_OBS_LEN = 1012 * 34
    }
}
