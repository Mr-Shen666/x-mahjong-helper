package com.akagi.android

import android.content.ActivityNotFoundException
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Intent
import android.net.Uri
import android.os.Bundle
import android.view.View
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
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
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
    private val analysisEnabledFlow = MutableStateFlow(true)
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
            if (!analysisEnabledFlow.value) return@AkagiJsBridge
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
                val analysisEnabled by analysisEnabledFlow.collectAsState()
                var showSettings by remember { mutableStateOf(false) }
                var hudAlpha by remember { mutableFloatStateOf(0.82f) }

                Box(
                    modifier = Modifier
                        .fillMaxSize()
                        .background(Color.Black)
                ) {
                    if (ready && pageError?.rendererGone != true) {
                        val useAnalysis = analysisEnabled
                        key(useAnalysis) {
                            AndroidView(
                                modifier = Modifier.fillMaxSize(),
                                factory = { ctx ->
                                    createConfiguredGameWebView(
                                        context = ctx,
                                        jsBridge = jsBridge,
                                        analysisEnabled = useAnalysis,
                                        onPageStateChanged = {
                                            if (analysisEnabledFlow.value == useAnalysis) {
                                                gamePage.value = it
                                            }
                                        }
                                    ).also { webView ->
                                        gameWebView = webView
                                        openGameAfterLayout(webView)
                                    }
                                },
                                onRelease = { webView ->
                                    if (gameWebView === webView) gameWebView = null
                                    webView.destroy()
                                }
                            )
                        }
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
                                Row(
                                    modifier = Modifier.padding(top = 8.dp),
                                    horizontalArrangement = Arrangement.spacedBy(8.dp)
                                ) {
                                    Button(onClick = ::reloadGamePage) { Text("重新加载") }
                                    if (analysisEnabled) {
                                        TextButton(onClick = { setAnalysisEnabled(false) }) {
                                            Text("仅加载网页")
                                        }
                                    }
                                    TextButton(onClick = ::openGameInBrowser) {
                                        Text("在 Chrome 打开")
                                    }
                                }
                                pageError.diagnostics?.let { report ->
                                    TextButton(onClick = { copyStartupDiagnostics(report) }) {
                                        Text("复制诊断")
                                    }
                                }
                            }
                        }
                    }

                    AkagiHudOverlay(
                        hud = if (analysisEnabled) hud else HudPayload(status = "纯网页模式 · 分析暂停"),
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
                            analysisEnabled = analysisEnabled,
                            onAnalysisEnabledChange = ::setAnalysisEnabled,
                            onResetSession = ::resetSession,
                            onDismiss = { showSettings = false }
                        )
                    }
                }
            }
        }
    }

    private fun setAnalysisEnabled(enabled: Boolean) {
        if (analysisEnabledFlow.value == enabled) return
        resetSession()
        gamePage.value = GamePageState.Loading
        analysisEnabledFlow.value = enabled
    }

    private fun copyStartupDiagnostics(report: String) {
        val clipboard = getSystemService(ClipboardManager::class.java)
        clipboard.setPrimaryClip(ClipData.newPlainText("Akagi 启动诊断", report))
        Toast.makeText(this, "诊断已复制", Toast.LENGTH_SHORT).show()
    }

    private fun openGameInBrowser() {
        val intent = Intent(Intent.ACTION_VIEW, Uri.parse(platformFlow.value.url))
        try {
            startActivity(Intent(intent).setPackage("com.android.chrome"))
        } catch (_: ActivityNotFoundException) {
            try {
                startActivity(intent)
            } catch (_: ActivityNotFoundException) {
                Toast.makeText(this, "未找到可打开雀魂网页的浏览器", Toast.LENGTH_SHORT).show()
            }
        }
    }

    private fun openGameAfterLayout(webView: WebView) {
        if (webView.width > 0 && webView.height > 0) {
            webView.loadUrl(platformFlow.value.url)
            return
        }
        webView.addOnLayoutChangeListener(object : View.OnLayoutChangeListener {
            override fun onLayoutChange(
                view: View, left: Int, top: Int, right: Int, bottom: Int,
                oldLeft: Int, oldTop: Int, oldRight: Int, oldBottom: Int
            ) {
                if (right <= left || bottom <= top) return
                view.removeOnLayoutChangeListener(this)
                if (gameWebView === webView) webView.loadUrl(platformFlow.value.url)
            }
        })
    }

    private fun reloadGamePage() {
        val rendererGone = (gamePage.value as? GamePageState.Error)?.rendererGone == true
        gamePage.value = GamePageState.Loading
        val view = gameWebView
        if (!rendererGone && view != null && view.width > 0 && view.height > 0) {
            view.loadUrl(platformFlow.value.url)
        }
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
