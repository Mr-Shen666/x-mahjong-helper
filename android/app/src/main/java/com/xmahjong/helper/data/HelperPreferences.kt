package com.xmahjong.helper.data

import android.content.Context
import com.xmahjong.helper.model.AutoPlayConfig
import com.xmahjong.helper.model.HudOpacity

/**
 * Persists user-configurable helper settings (AutoPlay, auto requeue, HUD opacity).
 */
class HelperPreferences(context: Context) {

    private val prefs = context.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)

    fun loadAutoPlayConfig(): AutoPlayConfig = AutoPlayConfig(
        enabled = prefs.getBoolean(KEY_AUTOPLAY_ENABLED, false),
        minDelaySec = prefs.getFloat(KEY_AUTOPLAY_MIN_SEC, 0.8f),
        maxDelaySec = prefs.getFloat(KEY_AUTOPLAY_MAX_SEC, 2.5f),
        autoNextMatch = prefs.getBoolean(KEY_AUTO_NEXT_MATCH, false),
    )

    fun saveAutoPlayConfig(cfg: AutoPlayConfig) {
        prefs.edit()
            .putBoolean(KEY_AUTOPLAY_ENABLED, cfg.enabled)
            .putFloat(KEY_AUTOPLAY_MIN_SEC, cfg.minDelaySec)
            .putFloat(KEY_AUTOPLAY_MAX_SEC, cfg.maxDelaySec)
            .putBoolean(KEY_AUTO_NEXT_MATCH, cfg.autoNextMatch)
            .apply()
    }

    fun loadHudAlpha(): Float =
        HudOpacity.clamp(prefs.getFloat(KEY_HUD_ALPHA, HudOpacity.DEFAULT))

    fun saveHudAlpha(alpha: Float) {
        prefs.edit()
            .putFloat(KEY_HUD_ALPHA, HudOpacity.clamp(alpha))
            .apply()
    }

    private companion object {
        const val PREFS_NAME = "xmahjong_prefs"
        const val KEY_AUTOPLAY_ENABLED = "autoplay_enabled"
        const val KEY_AUTOPLAY_MIN_SEC = "autoplay_min_sec"
        const val KEY_AUTOPLAY_MAX_SEC = "autoplay_max_sec"
        const val KEY_AUTO_NEXT_MATCH = "auto_next_match"
        const val KEY_HUD_ALPHA = "hud_alpha"
    }
}
