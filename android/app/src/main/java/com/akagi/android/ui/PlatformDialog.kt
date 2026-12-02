package com.akagi.android.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Slider
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.akagi.android.model.GamePlatform
import kotlin.math.roundToInt

@Composable
fun PlatformSettingsDialog(
    currentPlatform: GamePlatform,
    hudAlpha: Float,
    coreVersion: String,
    onSelectPlatform: (GamePlatform) -> Unit,
    onHudAlphaChange: (Float) -> Unit,
    analysisEnabled: Boolean,
    onAnalysisEnabledChange: (Boolean) -> Unit,
    onResetSession: () -> Unit,
    onDismiss: () -> Unit
) {
    AlertDialog(
        onDismissRequest = onDismiss,
        containerColor = Color(0xFF0F172A),
        titleContentColor = Color.White,
        textContentColor = Color(0xFFCBD5E1),
        title = {
            Text(
                text = "Akagi Android 设置",
                fontWeight = FontWeight.Bold,
                fontSize = 16.sp
            )
        },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                Text("选择雀魂服务器", fontSize = 13.sp, color = Color(0xFF94A3B8))

                Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                    GamePlatform.entries.chunked(2).forEach { pair ->
                        Row(
                            horizontalArrangement = Arrangement.spacedBy(8.dp),
                            modifier = Modifier.fillMaxWidth()
                        ) {
                            pair.forEach { plat ->
                                val selected = plat == currentPlatform
                                if (selected) {
                                    Button(
                                        onClick = { onSelectPlatform(plat) },
                                        colors = ButtonDefaults.buttonColors(
                                            containerColor = Color(0xFF0284C7)
                                        ),
                                        modifier = Modifier.weight(1f)
                                    ) {
                                        Text(plat.displayName, fontSize = 12.sp)
                                    }
                                } else {
                                    OutlinedButton(
                                        onClick = { onSelectPlatform(plat) },
                                        modifier = Modifier.weight(1f)
                                    ) {
                                        Text(plat.displayName, fontSize = 12.sp, color = Color.White)
                                    }
                                }
                            }
                        }
                    }
                }

                Column {
                    Text(
                        text = "HUD 面板透明度: ${(hudAlpha * 100).roundToInt()}%",
                        fontSize = 12.sp,
                        color = Color(0xFFCBD5E1)
                    )
                    Slider(
                        value = hudAlpha,
                        onValueChange = onHudAlphaChange,
                        valueRange = 0.45f..0.95f
                    )
                }

                OutlinedButton(onClick = {
                    onAnalysisEnabledChange(!analysisEnabled)
                    onDismiss()
                }) {
                    Text(if (analysisEnabled) "仅加载网页" else "恢复牌局分析")
                }

                Text(
                    text = "引擎: Akagi Rust Core v$coreVersion\n4麻模型: Mortal v4 style_reach_high（爱立直 · ONNX 离线推理）\n3麻模型: Akagi 内置 native_bot 3p",
                    fontSize = 11.sp,
                    color = Color(0xFF64748B)
                )
            }
        },
        confirmButton = {
            TextButton(onClick = onDismiss) {
                Text("关闭", color = Color(0xFF38BDF8))
            }
        },
        dismissButton = {
            TextButton(onClick = {
                onResetSession()
                onDismiss()
            }) {
                Text("重置牌局状态", color = Color(0xFFF59E0B))
            }
        }
    )
}
