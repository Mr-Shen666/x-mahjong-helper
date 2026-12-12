package com.xmahjong.helper

import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.view.WindowManager
import android.widget.Toast
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import com.xmahjong.helper.autoplay.MajsoulAutoPlayer
import com.xmahjong.helper.core.HelperSessionController
import com.xmahjong.helper.model.MAJSOUL_CN_URL
import com.xmahjong.helper.ui.GameScreen
import com.xmahjong.helper.webview.GamePage

class MainActivity : ComponentActivity() {

    private val page = GamePage()
    private lateinit var sessionController: HelperSessionController
    private lateinit var autoPlayer: MajsoulAutoPlayer

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        configureImmersiveFullscreen()

        sessionController = HelperSessionController(
            context = applicationContext,
            onHudUpdated = { payload, config ->
                if (::autoPlayer.isInitialized) {
                    autoPlayer.onHudUpdate(payload, config)
                }
            }
        )
        autoPlayer = MajsoulAutoPlayer(
            window = window,
            webViewProvider = { page.view }
        )

        setContent {
            GameScreen(
                page, sessionController, autoPlayer,
                onCopyDiagnostics = ::copyDiagnosticsToClipboard,
                onOpenExternalBrowser = ::openGameInExternalBrowser,
                onSettingsClosed = ::hideSystemBars
            )
        }
    }

    override fun onWindowFocusChanged(hasFocus: Boolean) {
        super.onWindowFocusChanged(hasFocus)
        if (hasFocus) {
            hideSystemBars()
        }
    }

    override fun onResume() {
        super.onResume()
        hideSystemBars()
        page.view?.onResume()
        page.view?.resumeTimers()
    }

    override fun dispatchTouchEvent(event: android.view.MotionEvent): Boolean {
        // Real touches go through the Activity. Helper taps go directly to the WebView.
        if (event.actionMasked == android.view.MotionEvent.ACTION_DOWN && ::autoPlayer.isInitialized) {
            autoPlayer.onManualInteraction()
        }
        return super.dispatchTouchEvent(event)
    }

    override fun onPause() {
        autoPlayer.onManualInteraction()
        page.view?.onPause()
        super.onPause()
    }

    override fun onDestroy() {
        super.onDestroy()
        autoPlayer.close()
        sessionController.close()
    }

    private fun configureImmersiveFullscreen() {
        window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        WindowCompat.setDecorFitsSystemWindows(window, false)
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            window.attributes = window.attributes.apply {
                layoutInDisplayCutoutMode =
                    WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_ALWAYS
            }
        } else if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
            window.attributes = window.attributes.apply {
                layoutInDisplayCutoutMode =
                    WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_SHORT_EDGES
            }
        }
        hideSystemBars()
    }

    private fun hideSystemBars() {
        WindowInsetsControllerCompat(window, window.decorView).apply {
            hide(WindowInsetsCompat.Type.systemBars())
            systemBarsBehavior =
                WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
        }
    }

    private fun copyDiagnosticsToClipboard(diagnostics: String) {
        val cm = getSystemService(Context.CLIPBOARD_SERVICE) as? ClipboardManager
        cm?.setPrimaryClip(ClipData.newPlainText("X麻将助手诊断", diagnostics))
        Toast.makeText(this, "已复制诊断信息", Toast.LENGTH_SHORT).show()
    }

    private fun openGameInExternalBrowser() {
        runCatching {
            startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(MAJSOUL_CN_URL)))
        }
    }
}
