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
    external fun nativeCreateSession(platform: String): Long
    external fun nativeDestroySession(handle: Long)
    external fun nativeSwitchPlatform(handle: Long, platform: String)
    external fun nativeReset(handle: Long)
    external fun nativeFeedFrame(handle: Long, wsId: Int, direction: Int, data: ByteArray): String
    external fun nativeGetHudJson(handle: Long): String
    external fun nativeSetMortalEnabled(handle: Long, enabled: Boolean)
    external fun nativeTakeMortalObs(handle: Long): FloatArray?
    external fun nativeSubmitMortalOutput(handle: Long, va: FloatArray): String
    external fun nativeTakeReachObs(handle: Long): FloatArray?
    external fun nativeSubmitReachOutput(handle: Long, va: FloatArray): String
    external fun nativeBuildMatchGameFrame(
        handle: Long,
        modeId: Int,
        msgId: Int,
        fallbackVersion: String
    ): ByteArray?
}
