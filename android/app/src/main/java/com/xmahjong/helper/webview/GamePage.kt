package com.xmahjong.helper.webview

import android.webkit.WebView
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue

sealed interface GamePageState {
    data object Loading : GamePageState
    data object Loaded : GamePageState
    data class Error(
        val message: String,
        val rendererGone: Boolean = false,
        val diagnostics: String? = null
    ) : GamePageState
}

/** Compose owns disposal, the Activity only forwards lifecycle events. */
internal class GamePage {
    var state by mutableStateOf<GamePageState>(GamePageState.Loading)
    var view: WebView? = null

    fun release(released: WebView) {
        if (view === released) view = null
        released.destroy()
    }
}
