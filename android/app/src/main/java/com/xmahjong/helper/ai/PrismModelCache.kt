package com.xmahjong.helper.ai

import android.content.Context
import java.io.File
import java.io.InputStream
import java.nio.file.Files
import java.nio.file.StandardCopyOption
import java.security.MessageDigest

internal object PrismModelCache {
    private const val ASSET_NAME = "epsilon_prism_v760.onnx"
    private val LEGACY_ASSET_NAMES = listOf("mortal_v3.onnx", "mortal_4p.onnx", "mortal_v4.onnx", "style_reach_high.onnx")

    fun resolve(context: Context): File = synchronized(this) {
        val assetName = ASSET_NAME
        // Remove models used by older releases after an in-place upgrade.
        for (legacyAsset in LEGACY_ASSET_NAMES) {
            File(context.filesDir, legacyAsset).takeIf { it.isFile }?.delete()
        }
        val modelFile = File(context.filesDir, assetName)
        val preferences = context.getSharedPreferences("prism_model_cache", Context.MODE_PRIVATE)
        // Use the install timestamp so replacing the APK invalidates verification even at the same version.
        @Suppress("DEPRECATION")
        val apkUpdatedAt = context.packageManager.getPackageInfo(context.packageName, 0).lastUpdateTime
        val stamp = modelCacheStamp(modelFile, apkUpdatedAt)
        if (stamp != null && stamp == preferences.getString(assetName, null)) {
            return@synchronized modelFile
        }

        val assetDigest = context.assets.open(assetName).use(::sha256)
        val cachedDigest = if (stamp != null) modelFile.inputStream().use(::sha256) else null
        if (cachedDigest == null || !assetDigest.contentEquals(cachedDigest)) {
            val tempFile = File.createTempFile("prism-", ".onnx.tmp", modelFile.parentFile)
            try {
                context.assets.open(assetName).use { input ->
                    tempFile.outputStream().use { output -> input.copyTo(output) }
                }
                check(assetDigest.contentEquals(tempFile.inputStream().use(::sha256))) {
                    "Copied Prism model does not match the bundled asset"
                }
                Files.move(
                    tempFile.toPath(),
                    modelFile.toPath(),
                    StandardCopyOption.ATOMIC_MOVE,
                    StandardCopyOption.REPLACE_EXISTING
                )
            } finally {
                tempFile.delete()
            }
        }

        val verifiedStamp = modelCacheStamp(modelFile, apkUpdatedAt)
        if (verifiedStamp != null) {
            preferences.edit().putString(assetName, verifiedStamp).apply()
        }
        modelFile
    }

    private fun modelCacheStamp(modelFile: File, apkUpdatedAt: Long): String? {
        if (!modelFile.isFile || !modelFile.canRead()) return null
        val size = modelFile.length()
        val modifiedAt = modelFile.lastModified()
        if (apkUpdatedAt <= 0L || size <= 0L || modifiedAt <= 0L) return null
        return "$apkUpdatedAt:$size:$modifiedAt"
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
}
