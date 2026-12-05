package com.xmahjong.helper.ai

import ai.onnxruntime.OnnxTensor
import ai.onnxruntime.OrtEnvironment
import ai.onnxruntime.OrtSession
import android.content.Context
import android.util.Log
import java.io.File
import java.io.InputStream
import java.nio.FloatBuffer
import java.nio.file.Files
import java.nio.file.StandardCopyOption
import java.security.MessageDigest

/**
 * Runs the exported Mortal v4 `mortal_v4.onnx` model on Android CPU via ONNX Runtime.
 * Input:  obs float32[1, 1012, 34]
 * Output: va  float32[1, 47]
 */
class MortalOnnxRunner(context: Context) : AutoCloseable {

    private val env: OrtEnvironment by lazy { OrtEnvironment.getEnvironment() }
    private var session: OrtSession? = null

    val isReady: Boolean
        get() = session != null

    init {
        try {
            val modelFile = ensureModelFile(context, ASSET_NAME)
            OrtSession.SessionOptions().use { options ->
                options.setOptimizationLevel(OrtSession.SessionOptions.OptLevel.ALL_OPT)
                options.setIntraOpNumThreads(2)
                options.addConfigEntry("session.intra_op.allow_spinning", "0")
                session = env.createSession(modelFile.absolutePath, options)
            }
            Log.i(TAG, "Loaded Mortal ONNX model: ${modelFile.absolutePath}")
        } catch (e: Exception) {
            Log.w(TAG, "Mortal ONNX model unavailable; falling back to native_bot", e)
            session = null
        } catch (e: LinkageError) {
            Log.w(TAG, "ONNX Runtime unavailable; falling back to native_bot", e)
            session = null
        }
    }

    private fun ensureModelFile(context: Context, assetName: String): File {
        // Remove legacy cached model from previous releases so in-place upgrades don't waste storage
        File(context.filesDir, LEGACY_ASSET_NAME).takeIf { it.isFile }?.delete()
        val modelFile = File(context.filesDir, assetName)
        val assetDigest = context.assets.open(assetName).use(::sha256)
        if (modelFile.isFile && assetDigest.contentEquals(modelFile.inputStream().use(::sha256))) {
            return modelFile
        }

        val tempFile = File.createTempFile("mortal-", ".onnx.tmp", modelFile.parentFile)
        try {
            context.assets.open(assetName).use { input ->
                tempFile.outputStream().use { output -> input.copyTo(output) }
            }
            Files.move(
                tempFile.toPath(),
                modelFile.toPath(),
                StandardCopyOption.ATOMIC_MOVE,
                StandardCopyOption.REPLACE_EXISTING
            )
            return modelFile
        } finally {
            tempFile.delete()
        }
    }

    private fun sha256(input: InputStream): ByteArray {
        val digest = MessageDigest.getInstance("SHA-256")
        val buffer = ByteArray(64 * 1024)
        var read = input.read(buffer)
        while (read != -1) {
            digest.update(buffer, 0, read)
            read = input.read(buffer)
        }
        return digest.digest()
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
        private const val ASSET_NAME = "mortal_v4.onnx"
        private const val LEGACY_ASSET_NAME = "style_reach_high.onnx"
        private const val EXPECTED_OBS_LEN = 1012 * 34
    }
}
