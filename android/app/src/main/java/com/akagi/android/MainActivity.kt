package com.akagi.android

import android.os.Bundle
import android.view.WindowManager
import android.webkit.WebView
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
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
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import com.akagi.android.ai.MortalOnnxRunner
import com.akagi.android.jni.AkagiCore
import com.akagi.android.model.GamePlatform
import com.akagi.android.model.HudPayload
import com.akagi.android.ui.AkagiHudOverlay
import com.akagi.android.ui.PlatformSettingsDialog
import com.akagi.android.webview.AkagiJsBridge
import com.akagi.android.webview.GamePageState
import com.akagi.android.webview.createConfiguredGameWebView
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.serialization.json.Json

class MainActivity : ComponentActivity() {

    private val json = Json {
        ignoreUnknownKeys = true
        isLenient = true
    }

    // The bridge worker owns the native session and the ONNX runner.
    private var sessionHandle: Long = 0L
    private var gameWebView: WebView? = null
    private var mortalRunner: MortalOnnxRunner? = null
    private lateinit var jsBridge: AkagiJsBridge

    private val hudFlow = MutableStateFlow(HudPayload())
    private val gamePage = MutableStateFlow<GamePageState>(GamePageState.Loading)
    private val readyFlow = MutableStateFlow(false)
    private val platformFlow = MutableStateFlow(GamePlatform.MAJSOUL_CN)

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)

        // Keep screen on and enter immersive fullscreen landscape mode
        window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        WindowCompat.setDecorFitsSystemWindows(window, false)
        WindowInsetsControllerCompat(window, window.decorView).apply {
            hide(WindowInsetsCompat.Type.systemBars())
            systemBarsBehavior =
                WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
        }

        val coreVersion = AkagiCore.nativeGetVersion()

        jsBridge = AkagiJsBridge { direction, bytes ->
            val handle = sessionHandle
            if (handle == 0L) return@AkagiJsBridge
            val updatedJson = AkagiCore.nativeFeedFrame(handle, direction, bytes)
            if (updatedJson.isNotEmpty()) {
                try {
                    hudFlow.value = json.decodeFromString<HudPayload>(updatedJson)
                } catch (_: Exception) {
                }

                // If 4p Mortal v4 has a pending observation, run style_reach_high.onnx
                val runner = mortalRunner
                if (runner != null && runner.isReady) {
                    val obs = AkagiCore.nativeTakeMortalObs(handle)
                    if (obs != null) {
                        val va = runner.infer(obs)
                        if (va != null) {
                            val afterMortalJson = AkagiCore.nativeSubmitMortalOutput(handle, va)
                            if (afterMortalJson.isNotEmpty()) {
                                try {
                                    hudFlow.value = json.decodeFromString<HudPayload>(afterMortalJson)
                                } catch (_: Exception) {
                                }
                            }
                        }
                    }
                }
            } else if (hudFlow.value.framesSeen % 20L == 0L) {
                // Periodically refresh frame counter while waiting in lobby
                refreshHudSnapshot()
            }
        }

        jsBridge.execute {
            val runner = MortalOnnxRunner(applicationContext)
            mortalRunner = runner
            val handle = AkagiCore.nativeCreateSession()
            sessionHandle = handle
            if (handle != 0L) {
                AkagiCore.nativeSetMortalEnabled(handle, runner.isReady)
                refreshHudSnapshot()
            } else {
                hudFlow.value = HudPayload(status = "无法初始化分析引擎")
            }
            readyFlow.value = true
        }

        setContent {
            MaterialTheme(colorScheme = darkColorScheme()) {
                val hud by hudFlow.collectAsState()
                val pageState by gamePage.collectAsState()
                val pageError = pageState as? GamePageState.Error
                val ready by readyFlow.collectAsState()
                val platform by platformFlow.collectAsState()
                var showSettings by remember { mutableStateOf(false) }
                var hudAlpha by remember { mutableFloatStateOf(0.82f) }

                Box(
                    modifier = Modifier
                        .fillMaxSize()
                        .background(Color.Black)
                ) {
                    if (ready && pageError?.rendererGone != true) {
                        AndroidView(
                            modifier = Modifier.fillMaxSize(),
                            factory = { ctx ->
                                createConfiguredGameWebView(
                                    context = ctx,
                                    jsBridge = jsBridge,
                                    onPageStateChanged = { gamePage.value = it }
                                ).also { webView ->
                                    gameWebView = webView
                                    webView.loadUrl(platform.url)
                                }
                            },
                            onRelease = { webView ->
                                if (gameWebView === webView) gameWebView = null
                                webView.destroy()
                            }
                        )
                    }

                    if (pageState == GamePageState.Loading) {
                        LinearProgressIndicator(
                            modifier = Modifier
                                .fillMaxWidth()
                                .align(Alignment.TopCenter),
                            color = Color(0xFF38BDF8),
                            trackColor = Color.Transparent
                        )
                    }

                    if (pageError != null) {
                        Card(
                            modifier = Modifier.align(Alignment.Center).padding(24.dp)
                        ) {
                            Column(modifier = Modifier.padding(16.dp)) {
                                Text(pageError.message)
                                Button(
                                    onClick = ::reloadGamePage,
                                    modifier = Modifier.padding(top = 8.dp)
                                ) {
                                    Text("重新加载")
                                }
                            }
                        }
                    }

                    AkagiHudOverlay(
                        hud = hud,
                        platform = platform,
                        hudAlpha = hudAlpha,
                        onOpenSettings = { showSettings = true },
                        onReload = ::reloadGamePage
                    )

                    if (showSettings) {
                        PlatformSettingsDialog(
                            currentPlatform = platform,
                            hudAlpha = hudAlpha,
                            coreVersion = coreVersion,
                            onSelectPlatform = { next ->
                                resetSession()
                                platformFlow.value = next
                                reloadGamePage()
                                showSettings = false
                            },
                            onHudAlphaChange = { hudAlpha = it },
                            onResetSession = ::resetSession,
                            onDismiss = { showSettings = false }
                        )
                    }
                }
            }
        }
    }

    private fun reloadGamePage() {
        val rendererGone = (gamePage.value as? GamePageState.Error)?.rendererGone == true
        gamePage.value = GamePageState.Loading
        if (!rendererGone) gameWebView?.loadUrl(platformFlow.value.url)
    }

    private fun resetSession() {
        jsBridge.execute {
            if (sessionHandle != 0L) {
                AkagiCore.nativeReset(sessionHandle)
                refreshHudSnapshot()
            }
        }
    }

    private fun refreshHudSnapshot() {
        val handle = sessionHandle
        if (handle == 0L) return
        val raw = AkagiCore.nativeGetHudJson(handle)
        if (raw.isNotEmpty()) {
            try {
                hudFlow.value = json.decodeFromString<HudPayload>(raw)
            } catch (_: Exception) {
            }
        }
    }

    override fun onDestroy() {
        jsBridge.shutdown {
            try {
                mortalRunner?.close()
            } finally {
                mortalRunner = null
                if (sessionHandle != 0L) {
                    AkagiCore.nativeDestroySession(sessionHandle)
                    sessionHandle = 0L
                }
            }
        }
        super.onDestroy()
    }
}
