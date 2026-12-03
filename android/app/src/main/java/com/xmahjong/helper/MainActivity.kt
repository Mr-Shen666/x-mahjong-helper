package com.xmahjong.helper

import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Bundle
import android.view.WindowManager
import android.webkit.WebView
import android.widget.Toast
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import com.xmahjong.helper.ai.MortalOnnxRunner
import com.xmahjong.helper.autoplay.MajsoulAutoPlayer
import com.xmahjong.helper.jni.MahjongCore
import com.xmahjong.helper.model.AutoPlayConfig
import com.xmahjong.helper.model.GamePlatform
import com.xmahjong.helper.model.HudPayload
import com.xmahjong.helper.model.MajsoulRankedRoom
import com.xmahjong.helper.ui.HelperHudOverlay
import com.xmahjong.helper.ui.PlatformSettingsDialog
import com.xmahjong.helper.webview.HelperJsBridge
import com.xmahjong.helper.webview.GamePageState
import com.xmahjong.helper.webview.createConfiguredGameWebView
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.serialization.json.Json

class MainActivity : ComponentActivity() {

    private val json = Json {
        ignoreUnknownKeys = true
        isLenient = true
    }

    @Volatile private var sessionHandle: Long = 0L
    private var gameWebView: WebView? = null
    @Volatile private var mortalRunner: MortalOnnxRunner? = null
    private lateinit var jsBridge: HelperJsBridge
    private lateinit var autoPlayer: MajsoulAutoPlayer

    private val hudFlow = MutableStateFlow(HudPayload())
    private val pageStateFlow = MutableStateFlow<GamePageState>(GamePageState.Loading)
    private val platformFlow = MutableStateFlow(GamePlatform.MAJSOUL_CN)
    private val autoPlayFlow = MutableStateFlow(AutoPlayConfig())

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)

        // Restore persisted AutoPlay & ranked room preferences
        autoPlayFlow.value = loadAutoPlayConfig()
        autoPlayer = MajsoulAutoPlayer(
            webViewProvider = { gameWebView },
            buildMatchGameFrame = { modeId, msgId, fallbackVer ->
                val handle = sessionHandle
                if (handle != 0L) {
                    MahjongCore.nativeBuildMatchGameFrame(handle, modeId, msgId, fallbackVer)
                } else {
                    null
                }
            }
        )

        // Keep screen on and enter immersive fullscreen landscape mode
        window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        WindowCompat.setDecorFitsSystemWindows(window, false)
        WindowInsetsControllerCompat(window, window.decorView).apply {
            hide(WindowInsetsCompat.Type.systemBars())
            systemBarsBehavior =
                WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
        }

        val coreVersion = MahjongCore.nativeGetVersion()
        sessionHandle = MahjongCore.nativeCreateSession(platformFlow.value.bridgeId)

        jsBridge = HelperJsBridge { wsId, direction, bytes ->
            val handle = sessionHandle
            if (handle == 0L) return@HelperJsBridge
            val updatedJson = MahjongCore.nativeFeedFrame(handle, wsId, direction, bytes)
            if (updatedJson.isNotEmpty()) {
                val runner = mortalRunner
                val pendingObs = if (runner != null && runner.isReady) {
                    MahjongCore.nativeTakeMortalObs(handle)
                } else {
                    null
                }

                if (pendingObs != null && runner != null) {
                    // Run Mortal v4 ONNX inference BEFORE publishing HUD to avoid flicker
                    val va = runner.infer(pendingObs)
                    if (va != null) {
                        var finalJson = MahjongCore.nativeSubmitMortalOutput(handle, va)
                        // True 2-pass Mortal v4 inference for optimal Riichi declaration discard
                        val reachObs = MahjongCore.nativeTakeReachObs(handle)
                        if (reachObs != null) {
                            val reachVa = runner.infer(reachObs)
                            if (reachVa != null) {
                                finalJson = MahjongCore.nativeSubmitReachOutput(handle, reachVa)
                            }
                        }
                        if (finalJson.isNotEmpty()) {
                            publishHudJson(finalJson)
                        }
                    } else {
                        publishHudJson(updatedJson)
                    }
                } else {
                    publishHudJson(updatedJson)
                }
            }
        }

        // Load style_reach_high.onnx on a background thread so startup stays instant
        Thread({
            val runner = MortalOnnxRunner(applicationContext)
            mortalRunner = runner
            jsBridge.execute {
                val handle = sessionHandle
                if (handle != 0L) {
                    MahjongCore.nativeSetMortalEnabled(handle, runner.isReady)
                    refreshHudSnapshot()
                }
            }
        }, "MortalModelLoader").start()

        setContent {
            MaterialTheme(colorScheme = darkColorScheme()) {
                val hud by hudFlow.collectAsState()
                val pageState by pageStateFlow.collectAsState()
                val platform by platformFlow.collectAsState()
                val autoPlayCfg by autoPlayFlow.collectAsState()
                var showSettings by remember { mutableStateOf(false) }
                var hudAlpha by remember { mutableFloatStateOf(0.82f) }
                var webViewKey by remember { mutableIntStateOf(0) }

                Box(
                    modifier = Modifier
                        .fillMaxSize()
                        .background(Color.Black)
                ) {
                    key(webViewKey) {
                        AndroidView(
                            modifier = Modifier.fillMaxSize(),
                            factory = { ctx ->
                                createConfiguredGameWebView(
                                    context = ctx,
                                    jsBridge = jsBridge,
                                    onPageStateChanged = { state -> pageStateFlow.value = state }
                                ).also { webView ->
                                    gameWebView = webView
                                    webView.loadUrl(platform.url)
                                }
                            }
                        )
                    }

                    if (pageState is GamePageState.Loading) {
                        LinearProgressIndicator(
                            modifier = Modifier
                                .fillMaxWidth()
                                .align(Alignment.TopCenter),
                            color = Color(0xFF38BDF8),
                            trackColor = Color.Transparent
                        )
                    }

                    val errState = pageState as? GamePageState.Error
                    if (errState != null) {
                        Box(
                            modifier = Modifier
                                .fillMaxSize()
                                .background(Color.Black.copy(alpha = 0.85f)),
                            contentAlignment = Alignment.Center
                        ) {
                            Column(
                                verticalArrangement = Arrangement.spacedBy(10.dp),
                                modifier = Modifier
                                    .widthIn(max = 420.dp)
                                    .clip(RoundedCornerShape(12.dp))
                                    .background(Color(0xFF0F172A))
                                    .padding(16.dp)
                            ) {
                                Text(
                                    text = errState.message,
                                    color = Color.White,
                                    fontSize = 14.sp,
                                    fontWeight = FontWeight.Bold
                                )
                                errState.diagnostics?.let { diag ->
                                    Text(
                                        text = diag,
                                        color = Color(0xFF94A3B8),
                                        fontSize = 11.sp,
                                        lineHeight = 15.sp
                                    )
                                }
                                Row(
                                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                                    modifier = Modifier.fillMaxWidth()
                                ) {
                                    Button(
                                        onClick = {
                                            pageStateFlow.value = GamePageState.Loading
                                            if (errState.rendererGone) {
                                                gameWebView?.destroy()
                                                gameWebView = null
                                                webViewKey++
                                            } else {
                                                gameWebView?.loadUrl(platform.url)
                                            }
                                        },
                                        colors = ButtonDefaults.buttonColors(
                                            containerColor = Color(0xFF0284C7)
                                        )
                                    ) {
                                        Text("重新加载", fontSize = 12.sp)
                                    }
                                    OutlinedButton(
                                        onClick = {
                                            errState.diagnostics?.let { diag ->
                                                val cm = getSystemService(Context.CLIPBOARD_SERVICE)
                                                    as? ClipboardManager
                                                cm?.setPrimaryClip(
                                                    ClipData.newPlainText("X麻将助手诊断", diag)
                                                )
                                                Toast.makeText(
                                                    this@MainActivity,
                                                    "已复制诊断信息",
                                                    Toast.LENGTH_SHORT
                                                ).show()
                                            }
                                        }
                                    ) {
                                        Text("复制诊断", fontSize = 12.sp, color = Color.White)
                                    }
                                    OutlinedButton(
                                        onClick = {
                                            runCatching {
                                                startActivity(
                                                    Intent(
                                                        Intent.ACTION_VIEW,
                                                        Uri.parse(platform.url)
                                                    )
                                                )
                                            }
                                        }
                                    ) {
                                        Text("浏览器打开", fontSize = 12.sp, color = Color.White)
                                    }
                                }
                            }
                        }
                    }

                    HelperHudOverlay(
                        hud = hud,
                        autoPlayConfig = autoPlayCfg,
                        hudAlpha = hudAlpha,
                        onOpenSettings = { showSettings = true },
                        onReload = {
                            pageStateFlow.value = GamePageState.Loading
                            gameWebView?.reload()
                        }
                    )

                    if (showSettings) {
                        PlatformSettingsDialog(
                            currentPlatform = platform,
                            autoPlayConfig = autoPlayCfg,
                            hudAlpha = hudAlpha,
                            coreVersion = coreVersion,
                            onSelectPlatform = { next ->
                                platformFlow.value = next
                                pageStateFlow.value = GamePageState.Loading
                                autoPlayer.cancelAll()
                                jsBridge.execute {
                                    val handle = sessionHandle
                                    if (handle != 0L) {
                                        MahjongCore.nativeSwitchPlatform(handle, next.bridgeId)
                                        refreshHudSnapshot()
                                    }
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
                                jsBridge.execute {
                                    val handle = sessionHandle
                                    if (handle != 0L) {
                                        MahjongCore.nativeReset(handle)
                                        refreshHudSnapshot()
                                    }
                                }
                            },
                            onDismiss = { showSettings = false }
                        )
                    }
                }
            }
        }
    }

    override fun onResume() {
        super.onResume()
        gameWebView?.onResume()
        gameWebView?.resumeTimers()
    }

    override fun onPause() {
        gameWebView?.onPause()
        super.onPause()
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
        val raw = MahjongCore.nativeGetHudJson(handle)
        if (raw.isNotEmpty()) {
            publishHudJson(raw)
        }
    }

    private fun loadAutoPlayConfig(): AutoPlayConfig {
        val prefs = getSharedPreferences("xmahjong_prefs", Context.MODE_PRIVATE)
        return AutoPlayConfig(
            enabled = prefs.getBoolean("autoplay_enabled", false),
            minDelaySec = prefs.getFloat("autoplay_min_sec", 0.8f),
            maxDelaySec = prefs.getFloat("autoplay_max_sec", 2.5f),
            autoNextMatch = prefs.getBoolean("auto_next_match", false),
            rankedRoom = MajsoulRankedRoom.fromModeId(prefs.getInt("ranked_mode_id", 9))
        )
    }

    private fun saveAutoPlayConfig(cfg: AutoPlayConfig) {
        getSharedPreferences("xmahjong_prefs", Context.MODE_PRIVATE)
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
        gameWebView?.destroy()
        gameWebView = null
        val handleToDestroy = sessionHandle
        sessionHandle = 0L
        val runnerToClose = mortalRunner
        mortalRunner = null
        jsBridge.shutdown {
            runnerToClose?.close()
            if (handleToDestroy != 0L) {
                MahjongCore.nativeDestroySession(handleToDestroy)
            }
        }
    }
}
