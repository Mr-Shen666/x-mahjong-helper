package com.xmahjong.helper.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.viewinterop.AndroidView
import com.xmahjong.helper.autoplay.MajsoulAutoPlayer
import com.xmahjong.helper.core.HelperSessionController
import com.xmahjong.helper.model.MAJSOUL_CN_URL
import com.xmahjong.helper.webview.GamePage
import com.xmahjong.helper.webview.GamePageState
import com.xmahjong.helper.webview.createConfiguredGameWebView

@Composable
internal fun GameScreen(
    page: GamePage,
    sessionController: HelperSessionController,
    autoPlayer: MajsoulAutoPlayer,
    onCopyDiagnostics: (String) -> Unit,
    onOpenExternalBrowser: () -> Unit,
    onSettingsClosed: () -> Unit
) {
    MaterialTheme(colorScheme = darkColorScheme()) {
        val hud by sessionController.hudState.collectAsState()
        val autoPlayCfg by sessionController.autoPlayConfig.collectAsState()
        val hudAlpha by sessionController.hudAlpha.collectAsState()
        val pageState = page.state
        var showSettings by remember { mutableStateOf(false) }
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
                            jsBridge = sessionController.jsBridge,
                            onPageStateChanged = { state -> page.state = state }
                        ).also { webView ->
                            page.view = webView
                            webView.loadUrl(MAJSOUL_CN_URL)
                        }
                    },
                    onReset = null,
                    onRelease = page::release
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
                GameErrorOverlay(
                    error = errState,
                    onRetry = {
                        page.state = GamePageState.Loading
                        if (errState.rendererGone) {
                            webViewKey++
                        } else {
                            page.view?.loadUrl(MAJSOUL_CN_URL)
                        }
                    },
                    onCopyDiagnostics = onCopyDiagnostics,
                    onOpenExternalBrowser = onOpenExternalBrowser
                )
            }

            HelperHudOverlay(
                requeueStatus = autoPlayer.requeueStatus.value,
                hud = hud,
                autoPlayConfig = autoPlayCfg,
                hudAlpha = hudAlpha,
                onOpenSettings = { showSettings = true }
            )

            if (showSettings) {
                HelperSettingsDialog(
                    autoPlayConfig = autoPlayCfg,
                    hudAlpha = hudAlpha,
                    coreVersion = sessionController.coreVersion,
                    onUpdateAutoPlay = { nextCfg ->
                        sessionController.updateAutoPlayConfig(nextCfg)
                        autoPlayer.onConfigUpdate(sessionController.hudState.value, nextCfg)
                    },
                    onHudAlphaChange = sessionController::updateHudAlpha,
                    onRestart = {
                        autoPlayer.cancelAll()
                        page.state = GamePageState.Loading
                        sessionController.resetSession()
                        val wv = page.view
                        if (wv != null) {
                            wv.reload()
                        } else {
                            webViewKey++
                        }
                        showSettings = false
                    },
                    onResetSession = {
                        autoPlayer.cancelAll()
                        sessionController.resetSession()
                    },
                    onDismiss = {
                        showSettings = false
                        onSettingsClosed()
                    }
                )
            }
        }
    }
}
