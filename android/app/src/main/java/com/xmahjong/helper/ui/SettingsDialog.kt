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
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.xmahjong.helper.model.AutoPlayConfig
import com.xmahjong.helper.model.MajsoulRankedRoom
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
                    .heightIn(max = 280.dp)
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

                // 2. Auto Next Match + 4-Player Ranked Room Selector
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
                    text = "续打段位场：${autoPlayConfig.rankedRoom.label}",
                    fontSize = 12.sp,
                    color = Color(0xFF38BDF8),
                    fontWeight = FontWeight.SemiBold
                )

                Column(verticalArrangement = Arrangement.spacedBy(5.dp)) {
                    MajsoulRankedRoom.entries.chunked(2).forEach { pair ->
                        Row(
                            horizontalArrangement = Arrangement.spacedBy(6.dp),
                            modifier = Modifier.fillMaxWidth()
                        ) {
                            pair.forEach { room ->
                                val selected = room == autoPlayConfig.rankedRoom
                                if (selected) {
                                    Button(
                                        onClick = {
                                            onUpdateAutoPlay(autoPlayConfig.copy(rankedRoom = room))
                                        },
                                        colors = ButtonDefaults.buttonColors(
                                            containerColor = Color(0xFF0284C7)
                                        ),
                                        modifier = Modifier.weight(1f)
                                    ) {
                                        Text(room.label, fontSize = 11.sp)
                                    }
                                } else {
                                    OutlinedButton(
                                        onClick = {
                                            onUpdateAutoPlay(autoPlayConfig.copy(rankedRoom = room))
                                        },
                                        modifier = Modifier.weight(1f)
                                    ) {
                                        Text(room.label, fontSize = 11.sp, color = Color(0xFFCBD5E1))
                                    }
                                }
                            }
                        }
                    }
                }

                HorizontalDivider(color = Color(0xFF334155), thickness = 0.5.dp)

                // 3. HUD Opacity
                Column {
                    Text(
                        text = "悬浮窗透明度: ${(hudAlpha * 100).roundToInt()}%",
                        fontSize = 12.sp,
                        color = Color(0xFFCBD5E1)
                    )
                    Slider(
                        value = hudAlpha,
                        onValueChange = onHudAlphaChange,
                        valueRange = 0.45f..0.95f
                    )
                }

                HorizontalDivider(color = Color(0xFF334155), thickness = 0.5.dp)

                // 4. Restart & Session Controls (moved from HUD header per requirement 6)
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
                    text = "X麻将助手 v$coreVersion · 雀魂国服 · 四人麻将 (style_reach_high)",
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
