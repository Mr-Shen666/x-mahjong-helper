package com.xmahjong.helper.autoplay

import android.graphics.Bitmap
import android.graphics.Rect
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import android.view.PixelCopy
import android.view.Window
import android.webkit.WebView
import com.google.mlkit.vision.common.InputImage
import com.google.mlkit.vision.text.TextRecognition
import com.google.mlkit.vision.text.chinese.ChineseTextRecognizerOptions
import com.xmahjong.helper.autoplay.SettlementPolicy.Target

/** Capture only the game surface in window coordinates. No screenshots are persisted. */
internal class SettlementReader(private val window: Window) {
    private var closed = false
    private val main = Handler(Looper.getMainLooper())
    private val client = lazy {
        TextRecognition.getClient(ChineseTextRecognizerOptions.Builder().build())
    }

    fun close() {
        closed = true
        if (client.isInitialized()) client.value.close()
    }

    fun read(view: WebView, done: (Target?) -> Unit) {
        val w = view.width
        val h = view.height
        if (w <= 0 || h <= 0 || !view.isShown) return done(null)
        val origin = IntArray(2)
        view.getLocationInWindow(origin)
        val rect = Rect(origin[0], origin[1], origin[0] + w, origin[1] + h)
        val width = minOf(1280, w)
        val height = (h * width / w).coerceAtLeast(1)
        val bitmap = Bitmap.createBitmap(width, height, Bitmap.Config.ARGB_8888)
        val start = SystemClock.uptimeMillis()
        try {
            PixelCopy.request(window, rect, bitmap, { result ->
                if (closed || result != PixelCopy.SUCCESS || !view.isAttachedToWindow) {
                    bitmap.recycle()
                    done(null)
                } else {
                    val task = runCatching {
                        client.value.process(InputImage.fromBitmap(bitmap, 0))
                    }.getOrNull()
                    if (task == null) {
                        bitmap.recycle()
                        done(null)
                    } else task.addOnCompleteListener { response ->
                        if (closed || !response.isSuccessful || w != view.width || h != view.height ||
                            SystemClock.uptimeMillis() - start > 1500L) {
                            bitmap.recycle()
                            done(null)
                        } else {
                            val visual = try {
                                SettlementLayout(width, height) { x, y -> bitmap.getPixel(x, y) }.detect()
                            } finally {
                                bitmap.recycle()
                            }
                            val lines = response.result.textBlocks.flatMap { it.lines }.mapNotNull {
                                val box = it.boundingBox ?: return@mapNotNull null
                                val label = it.text.filterNot(Char::isWhitespace)
                                Target("", label, box.exactCenterX() / width, box.exactCenterY() / height)
                            }
                            done(SettlementPolicy.classify(lines, visual))
                        }
                    }
                }
            }, main)
        } catch (_: IllegalArgumentException) {
            bitmap.recycle()
            done(null)
        }
    }
}
