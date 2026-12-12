package com.xmahjong.helper.jni

object MahjongCore {
    init {
        System.loadLibrary("xmahjong_core")
        nativeInitLogging()
    }

    const val DIR_UP = 0
    const val DIR_DOWN = 1

    external fun nativeInitLogging()
    external fun nativeGetVersion(): String
    external fun nativeCreateSession(): Long
    external fun nativeDestroySession(handle: Long)
    external fun nativeReset(handle: Long)
    external fun nativeFeedFrame(handle: Long, wsId: Int, direction: Int, data: ByteArray): String
    external fun nativeGetHudJson(handle: Long): String
    external fun nativeSetPrismReady(handle: Long, ready: Boolean)
    external fun nativeTakePrismEvents(handle: Long): String
    external fun nativeSubmitPrismCandidates(handle: Long, candidates: String, forced: Boolean): String
}
