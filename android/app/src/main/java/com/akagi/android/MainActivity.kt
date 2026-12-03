package com.akagi.android

import android.content.Context
import android.os.Bundle
import android.view.WindowManager
import android.webkit.WebView
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.viewinterop.AndroidView
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import com.akagi.android.ai.MortalOnnxRunner
import com.akagi.android.autoplay.MajsoulAutoPlayer
import com.akagi.android.jni.AkagiCore
import com.akagi.android.model.AutoPlayConfig
import com.akagi.android.model.GamePlatform
import com.akagi.android.model.HudPayload
import com.akagi.android.model.MajsoulRankedRoom
import com.akagi.android.ui.AkagiHudOverlay
import com.akagi.android.ui.PlatformSettingsDialog
import com.akagi.android.webview.AkagiJsBridge
import com.akagi.android.webview.createConfiguredGameWebView
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.serialization.json.Json

class MainActivity : ComponentActivity() {

    private val json = Json {
        ignoreUnknownKeys = true
        isLenient = true
    }

    private var sessionHandle: Long = 0L
    private var gameWebView: WebView? = null
    private var mortalRunner: MortalOnnxRunner? = null
    private lateinit var jsBridge: AkagiJsBridge
    private lateinit var autoPlayer: MajsoulAutoPlayer

    private val hudFlow = MutableStateFlow(HudPayload())
    private val loadingFlow = MutableStateFlow(true)
    private val platformFlow = MutableStateFlow(GamePlatform.MAJSOUL_CN)
    private val autoPlayFlow = MutableStateFlow(AutoPlayConfig())

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)

        // Restore persisted AutoPlay & ranked room preferences
        autoPlayFlow.value = loadAutoPlayConfig()
        autoPlayer = MajsoulAutoPlayer { gameWebView }

        // Keep screen on and enter immersive fullscreen landscape mode
        window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        WindowCompat.setDecorFitsSystemWindows(window, false)
        WindowInsetsControllerCompat(window, window.decorView).apply {
            hide(WindowInsetsCompat.Type.systemBars())
            systemBarsBehavior =
                WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
        }

        sessionHandle = AkagiCore.nativeCreateSession(platformFlow.value.bridgeId)
        val coreVersion = AkagiCore.nativeGetVersion()

        // Load style_reach_high.onnx on a background thread so app launch stays instant
        Thread({
            val runner = MortalOnnxRunner(applicationContext)
            mortalRunner = runner
            if (sessionHandle != 0L) {
                AkagiCore.nativeSetMortalEnabled(sessionHandle, runner.isReady)
                refreshHudSnapshot()
            }
        }, "MortalModelLoader").start()

        jsBridge = AkagiJsBridge { direction, bytes ->
            val handle = sessionHandle
            if (handle == 0L) return@AkagiJsBridge
            val updatedJson = AkagiCore.nativeFeedFrame(handle, direction, bytes)
            if (updatedJson.isNotEmpty()) {
                publishHudJson(updatedJson)

                // If 4p Mortal v4 has a pending observation, run style_reach_high.onnx
                val runner = mortalRunner
                if (runner != null && runner.isReady) {
                    val obs = AkagiCore.nativeTakeMortalObs(handle)
                    if (obs != null) {
                        val va = runner.infer(obs)
                        if (va != null) {
                            val afterMortalJson = AkagiCore.nativeSubmitMortalOutput(handle, va)
                            if (afterMortalJson.isNotEmpty()) {
                                publishHudJson(afterMortalJson)
                            }
                        }
                    }
                }
            }
        }

        setContent {
            MaterialTheme(colorScheme = darkColorScheme()) {
                val hud by hudFlow.collectAsState()
                val loading by loadingFlow.collectAsState()
                val platform by platformFlow.collectAsState()
                val autoPlayCfg by autoPlayFlow.collectAsState()
                var showSettings by remember { mutableStateOf(false) }
                var hudAlpha by remember { mutableFloatStateOf(0.82f) }

                Box(
                    modifier = Modifier
                        .fillMaxSize()
                        .background(Color.Black)
                ) {
                    AndroidView(
                        modifier = Modifier.fillMaxSize(),
                        factory = { ctx ->
                            createConfiguredGameWebView(
                                context = ctx,
                                jsBridge = jsBridge,
                                onLoadingChanged = { isLoading -> loadingFlow.value = isLoading }
                            ).also { webView ->
                                gameWebView = webView
                                webView.loadUrl(platform.url)
                            }
                        }
                    )

                    if (loading) {
                        LinearProgressIndicator(
                            modifier = Modifier
                                .fillMaxWidth()
                                .align(Alignment.TopCenter),
                            color = Color(0xFF38BDF8),
                            trackColor = Color.Transparent
                        )
                    }

                    AkagiHudOverlay(
                        hud = hud,
                        autoPlayConfig = autoPlayCfg,
                        hudAlpha = hudAlpha,
                        onOpenSettings = { showSettings = true },
                        onReload = { gameWebView?.reload() }
                    )

                    if (showSettings) {
                        PlatformSettingsDialog(
                            currentPlatform = platform,
                            autoPlayConfig = autoPlayCfg,
                            hudAlpha = hudAlpha,
                            coreVersion = coreVersion,
                            onSelectPlatform = { next ->
                                platformFlow.value = next
                                autoPlayer.cancelAll()
                                if (sessionHandle != 0L) {
                                    AkagiCore.nativeSwitchPlatform(sessionHandle, next.bridgeId)
                                    refreshHudSnapshot()
                                }
                                gameWebView?.loadUrl(next.url)
                                showSettings = false
                            },
                            onUpdateAutoPlay = { nextCfg ->
                                autoPlayFlow.value = nextCfg
                                saveAutoPlayConfig(nextCfg)
                                if (!nextCfg.enabled) {
                                    autoPlayer.cancelAll()
                                }
                            },
                            onHudAlphaChange = { hudAlpha = it },
                            onResetSession = {
                                autoPlayer.cancelAll()
                                if (sessionHandle != 0L) {
                                    AkagiCore.nativeReset(sessionHandle)
                                    refreshHudSnapshot()
                                }
                            },
                            onDismiss = { showSettings = false }
                        )
                    }
                }
            }
        }
    }

    private fun publishHudJson(raw: String) {
        try {
            val payload = json.decodeFromString<HudPayload>(raw)
            hudFlow.value = payload
            autoPlayer.onHudUpdate(payload, autoPlayFlow.value)
        } catch (_: Exception) {
        }
    }

    private fun refreshHudSnapshot() {
        val handle = sessionHandle
        if (handle == 0L) return
        val raw = AkagiCore.nativeGetHudJson(handle)
        if (raw.isNotEmpty()) {
            publishHudJson(raw)
        }
    }

    private fun loadAutoPlayConfig(): AutoPlayConfig {
        val prefs = getSharedPreferences("akagi_prefs", Context.MODE_PRIVATE)
        return AutoPlayConfig(
            enabled = prefs.getBoolean("autoplay_enabled", false),
            minDelaySec = prefs.getFloat("autoplay_min_sec", 0.8f),
            maxDelaySec = prefs.getFloat("autoplay_max_sec", 2.5f),
            autoNextMatch = prefs.getBoolean("auto_next_match", false),
            rankedRoom = MajsoulRankedRoom.fromModeId(prefs.getInt("ranked_mode_id", 9))
        )
    }

    private fun saveAutoPlayConfig(cfg: AutoPlayConfig) {
        getSharedPreferences("akagi_prefs", Context.MODE_PRIVATE)
            .edit()
            .putBoolean("autoplay_enabled", cfg.enabled)
            .putFloat("autoplay_min_sec", cfg.minDelaySec)
            .putFloat("autoplay_max_sec", cfg.maxDelaySec)
            .putBoolean("auto_next_match", cfg.autoNextMatch)
            .putInt("ranked_mode_id", cfg.rankedRoom.modeId)
            .apply()
    }

    override fun onDestroy() {
        super.onDestroy()
        autoPlayer.cancelAll()
        jsBridge.shutdown()
        mortalRunner?.close()
        mortalRunner = null
        gameWebView?.destroy()
        gameWebView = null
        if (sessionHandle != 0L) {
            AkagiCore.nativeDestroySession(sessionHandle)
            sessionHandle = 0L
        }
    }
}
