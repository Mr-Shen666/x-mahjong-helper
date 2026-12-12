package com.xmahjong.helper.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Refresh
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Slider
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.xmahjong.helper.model.AutoPlayConfig
import com.xmahjong.helper.model.HudOpacity
import java.util.Locale
import kotlin.math.max
import kotlin.math.roundToInt

@Composable
fun HelperSettingsDialog(
    autoPlayConfig: AutoPlayConfig,
    hudAlpha: Float,
    coreVersion: String,
    onUpdateAutoPlay: (AutoPlayConfig) -> Unit,
    onHudAlphaChange: (Float) -> Unit,
    onRestart: () -> Unit,
    onResetSession: () -> Unit,
    onDismiss: () -> Unit
) {
    // Adapt scrollable content height cleanly to compact landscape phones (e.g. 360dp tall)
    val screenHeightDp = LocalConfiguration.current.screenHeightDp
    val maxBodyHeight = (screenHeightDp * 0.56f).dp.coerceIn(170.dp, 300.dp)

    AlertDialog(
        onDismissRequest = onDismiss,
        containerColor = Color(0xFF0F172A),
        titleContentColor = Color.White,
        textContentColor = Color(0xFFCBD5E1),
        title = {
            Text(
                text = "X麻将助手 设置",
                fontWeight = FontWeight.Bold,
                fontSize = 15.sp
            )
        },
        text = {
            Column(
                verticalArrangement = Arrangement.spacedBy(10.dp),
                modifier = Modifier
                    .heightIn(max = maxBodyHeight)
                    .verticalScroll(rememberScrollState())
            ) {
                // 1. AutoPlay toggle + min/max delay
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.SpaceBetween,
                    modifier = Modifier.fillMaxWidth()
                ) {
                    Text(
                        text = "自动下牌（雀魂国服）",
                        fontSize = 13.sp,
                        color = Color.White,
                        fontWeight = FontWeight.SemiBold
                    )
                    Switch(
                        checked = autoPlayConfig.enabled,
                        onCheckedChange = { onUpdateAutoPlay(autoPlayConfig.copy(enabled = it)) }
                    )
                }

                Column {
                    Text(
                        text = String.format(Locale.US, "最快下牌时间: %.1f 秒", autoPlayConfig.minDelaySec),
                        fontSize = 12.sp,
                        color = Color(0xFFCBD5E1)
                    )
                    Slider(
                        value = autoPlayConfig.minDelaySec,
                        onValueChange = { v ->
                            val rounded = (v * 10f).roundToInt() / 10f
                            val newMax = max(autoPlayConfig.maxDelaySec, rounded)
                            onUpdateAutoPlay(
                                autoPlayConfig.copy(minDelaySec = rounded, maxDelaySec = newMax)
                            )
                        },
                        valueRange = 0.2f..5.0f
                    )
                }

                Column {
                    Text(
                        text = String.format(Locale.US, "最慢下牌时间: %.1f 秒", autoPlayConfig.maxDelaySec),
                        fontSize = 12.sp,
                        color = Color(0xFFCBD5E1)
                    )
                    Slider(
                        value = autoPlayConfig.maxDelaySec,
                        onValueChange = { v ->
                            val rounded = (v * 10f).roundToInt() / 10f
                            val newMin = autoPlayConfig.minDelaySec.coerceAtMost(rounded)
                            onUpdateAutoPlay(
                                autoPlayConfig.copy(minDelaySec = newMin, maxDelaySec = rounded)
                            )
                        },
                        valueRange = 0.3f..8.0f
                    )
                }

                HorizontalDivider(color = Color(0xFF334155), thickness = 0.5.dp)

                // 2. Auto Next Match
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.SpaceBetween,
                    modifier = Modifier.fillMaxWidth()
                ) {
                    Text(
                        text = "对局结束自动下一把",
                        fontSize = 13.sp,
                        color = Color.White,
                        fontWeight = FontWeight.SemiBold
                    )
                    Switch(
                        checked = autoPlayConfig.autoNextMatch,
                        onCheckedChange = { onUpdateAutoPlay(autoPlayConfig.copy(autoNextMatch = it)) }
                    )
                }

                Text(
                    text = "识别结算页按钮，按原场次续局。手动触屏将停止本次续局。",
                    fontSize = 12.sp,
                    color = Color(0xFF38BDF8)
                )

                HorizontalDivider(color = Color(0xFF334155), thickness = 0.5.dp)

                // 3. HUD Opacity (persisted across restarts)
                Column {
                    Text(
                        text = "悬浮窗透明度: ${(hudAlpha * 100).roundToInt()}%",
                        fontSize = 12.sp,
                        color = Color(0xFFCBD5E1)
                    )
                    Slider(
                        value = hudAlpha,
                        onValueChange = onHudAlphaChange,
                        valueRange = HudOpacity.range
                    )
                }

                HorizontalDivider(color = Color(0xFF334155), thickness = 0.5.dp)

                // 4. Restart & Session Controls
                Row(
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                    modifier = Modifier.fillMaxWidth()
                ) {
                    Button(
                        onClick = onRestart,
                        colors = ButtonDefaults.buttonColors(
                            containerColor = Color(0xFF0284C7)
                        ),
                        modifier = Modifier.weight(1f)
                    ) {
                        Icon(
                            imageVector = Icons.Default.Refresh,
                            contentDescription = "重启",
                            tint = Color.White,
                            modifier = Modifier.size(15.dp)
                        )
                        Spacer(modifier = Modifier.width(4.dp))
                        Text("重启", fontSize = 12.sp, color = Color.White)
                    }
                    OutlinedButton(
                        onClick = {
                            onResetSession()
                            onDismiss()
                        },
                        modifier = Modifier.weight(1f)
                    ) {
                        Text("重置状态", fontSize = 12.sp, color = Color(0xFFF59E0B))
                    }
                }

                Text(
                    text = "X麻将助手 v$coreVersion · 雀魂国服 · 四人麻将 (Epsilon-Prism v760)",
                    fontSize = 10.sp,
                    color = Color(0xFF64748B)
                )
            }
        },
        confirmButton = {
            TextButton(onClick = onDismiss) {
                Text("完成", color = Color(0xFF38BDF8))
            }
        }
    )
}
