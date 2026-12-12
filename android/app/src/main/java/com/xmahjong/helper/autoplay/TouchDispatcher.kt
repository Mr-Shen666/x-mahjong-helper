package com.xmahjong.helper.autoplay

import android.os.Handler
import android.os.SystemClock
import android.view.MotionEvent
import android.webkit.WebView
import kotlin.random.Random

/**
 * Dispatches realistic single-tap touch events onto the Mahjong Soul WebView using
 * 16:9 normalized coordinates.
 */
internal class TouchDispatcher(
    private val handler: Handler
) {
    fun tapNormalized(wv: WebView, xNorm: Double, yNorm: Double) {
        val base = MajsoulCoordinates.normalizedToPixel(wv.width, wv.height, xNorm, yNorm) ?: return
        val px = (base.first + Random.nextDouble(-4.0, 4.0)).toFloat()
        val py = (base.second + Random.nextDouble(-4.0, 4.0)).toFloat()
        tapPixel(wv, px, py)
    }

    fun tapPixel(wv: WebView, px: Float, py: Float) {

        val downTime = SystemClock.uptimeMillis()
        val down = MotionEvent.obtain(downTime, downTime, MotionEvent.ACTION_DOWN, px, py, 0)
        wv.dispatchTouchEvent(down)
        down.recycle()

        val dwellMs = Random.nextLong(45L, 85L)
        handler.postDelayed({
            val upTime = SystemClock.uptimeMillis()
            val up = MotionEvent.obtain(downTime, upTime, MotionEvent.ACTION_UP, px, py, 0)
            wv.dispatchTouchEvent(up)
            up.recycle()
        }, dwellMs)
    }
}
