package com.akagi.android.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.ExpandLess
import androidx.compose.material.icons.filled.ExpandMore
import androidx.compose.material.icons.filled.Refresh
import androidx.compose.material.icons.filled.Settings
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.akagi.android.model.AutoPlayConfig
import com.akagi.android.model.BotCandidateUi
import com.akagi.android.model.HudPayload
import kotlin.math.roundToInt

private fun actionLabel(action: String): String = when (action) {
    "dahai" -> "切"
    "reach" -> "立直"
    "pon" -> "碰"
    "chi" -> "吃"
    "daiminkan" -> "明杠"
    "ankan" -> "暗杠"
    "kakan" -> "加杠"
    "hora" -> "和牌"
    "kyushu" -> "九种"
    "kita" -> "拔北"
    "pass" -> "跳过"
    else -> action
}

private fun windLabel(bakaze: String): String = when (bakaze) {
    "E" -> "东"
    "S" -> "南"
    "W" -> "西"
    "N" -> "北"
    else -> bakaze
}

private fun shantenLabel(shanten: Int): String = when {
    shanten < 0 -> "和牌形"
    shanten == 0 -> "听牌"
    else -> "${shanten}向听"
}

@Composable
fun AkagiHudOverlay(
    hud: HudPayload,
    autoPlayConfig: AutoPlayConfig,
    hudAlpha: Float,
    onOpenSettings: () -> Unit,
    onReload: () -> Unit,
    modifier: Modifier = Modifier
) {
    var offsetX by remember { mutableFloatStateOf(12f) }
    var offsetY by remember { mutableFloatStateOf(12f) }
    var collapsed by remember { mutableStateOf(true) }

    val bgColor = Color(0xFF0F172A).copy(alpha = hudAlpha)
    val borderColor = Color(0xFF38BDF8).copy(alpha = 0.45f)
    val shape = RoundedCornerShape(10.dp)

    Box(
        modifier = modifier
            .offset { IntOffset(offsetX.roundToInt(), offsetY.roundToInt()) }
            .pointerInput(Unit) {
                detectDragGestures { change, dragAmount ->
                    change.consume()
                    offsetX = (offsetX + dragAmount.x).coerceAtLeast(0f)
                    offsetY = (offsetY + dragAmount.y).coerceAtLeast(0f)
                }
            }
            .clip(shape)
            .background(bgColor)
            .border(1.dp, borderColor, shape)
            .widthIn(min = 156.dp, max = 196.dp)
            .padding(horizontal = 8.dp, vertical = 6.dp)
    ) {
        Column(verticalArrangement = Arrangement.spacedBy(5.dp)) {
            // Compact Header (no "Akagi · 雀魂国服" text)
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.SpaceBetween,
                modifier = Modifier.fillMaxWidth()
            ) {
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(4.dp),
                    modifier = Modifier.clickable { collapsed = !collapsed }
                ) {
                    Box(
                        modifier = Modifier
                            .size(7.dp)
                            .clip(CircleShape)
                            .background(
                                when {
                                    hud.botReady && hud.inGame -> Color(0xFF22C55E)
                                    hud.framesSeen > 0 -> Color(0xFFF59E0B)
                                    else -> Color(0xFF64748B)
                                }
                            )
                    )
                    if (hud.inGame) {
                        Text(
                            text = "${windLabel(hud.bakaze)}${hud.kyoku}局 ${hud.honba}本",
                            color = Color.White,
                            fontSize = 11.sp,
                            fontWeight = FontWeight.Bold
                        )
                    }
                    if (autoPlayConfig.enabled) {
                        Text(
                            text = "自动",
                            color = Color(0xFF0F172A),
                            fontSize = 9.sp,
                            fontWeight = FontWeight.ExtraBold,
                            modifier = Modifier
                                .clip(RoundedCornerShape(3.dp))
                                .background(Color(0xFF4ADE80))
                                .padding(horizontal = 4.dp, vertical = 1.dp)
                        )
                    }
                }

                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(5.dp)
                ) {
                    Icon(
                        imageVector = Icons.Default.Refresh,
                        contentDescription = "刷新",
                        tint = Color(0xFF94A3B8),
                        modifier = Modifier
                            .size(15.dp)
                            .clickable { onReload() }
                    )
                    Icon(
                        imageVector = Icons.Default.Settings,
                        contentDescription = "设置",
                        tint = Color(0xFF94A3B8),
                        modifier = Modifier
                            .size(15.dp)
                            .clickable { onOpenSettings() }
                    )
                    Icon(
                        imageVector = if (collapsed) Icons.Default.ExpandMore else Icons.Default.ExpandLess,
                        contentDescription = "展开/缩小",
                        tint = Color(0xFFCBD5E1),
                        modifier = Modifier
                            .size(16.dp)
                            .clickable { collapsed = !collapsed }
                    )
                }
            }

            // Top-3 AI Recommendations (shown in BOTH collapsed and expanded modes)
            if (hud.botCandidates.isNotEmpty()) {
                Column(verticalArrangement = Arrangement.spacedBy(3.dp)) {
                    hud.botCandidates.take(3).forEachIndexed { idx, cand ->
                        CompactCandidateRow(cand = cand, isTop = idx == 0)
                    }
                }
            } else {
                Text(
                    text = if (hud.inGame) {
                        hud.shanten?.let { shantenLabel(it) } ?: "等待出牌"
                    } else {
                        "等待对局"
                    },
                    color = Color(0xFF94A3B8),
                    fontSize = 11.sp
                )
            }

            // Expanded Details: Expected Points + Live Tenpai Rate + Shanten / Waits / Dora
            if (!collapsed && hud.inGame) {
                HorizontalDivider(color = Color(0xFF334155), thickness = 0.5.dp)

                // Shanten + Furiten + Agari Rate + Dora
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(4.dp),
                    modifier = Modifier.fillMaxWidth()
                ) {
                    hud.shanten?.let { s ->
                        Text(
                            text = shantenLabel(s),
                            color = Color.White,
                            fontSize = 10.sp,
                            fontWeight = FontWeight.Bold,
                            modifier = Modifier
                                .clip(RoundedCornerShape(3.dp))
                                .background(if (s <= 0) Color(0xFF16A34A) else Color(0xFF1E293B))
                                .padding(horizontal = 4.dp, vertical = 1.dp)
                        )
                    }
                    if (hud.isFuriten) {
                        Text(
                            text = "振听",
                            color = Color.White,
                            fontSize = 9.sp,
                            fontWeight = FontWeight.Bold,
                            modifier = Modifier
                                .clip(RoundedCornerShape(3.dp))
                                .background(Color(0xFFDC2626))
                                .padding(horizontal = 4.dp, vertical = 1.dp)
                        )
                    }
                    hud.avgAgariRate?.let { rate ->
                        if (rate > 0.1) {
                            Text(
                                text = "和${rate.roundToInt()}%",
                                color = Color(0xFFFDE047),
                                fontSize = 10.sp,
                                fontWeight = FontWeight.SemiBold
                            )
                        }
                    }
                    Spacer(modifier = Modifier.weight(1f))
                    if (hud.doraMarkers.isNotEmpty()) {
                        Row(horizontalArrangement = Arrangement.spacedBy(2.dp)) {
                            hud.doraMarkers.take(2).forEach { d ->
                                TileView(tile = d, width = 16.dp, height = 22.dp)
                            }
                        }
                    }
                }

                // Expected Points (预计点数)
                val dama = hud.damaPoint?.roundToInt() ?: 0
                val riichi = hud.riichiPoint?.roundToInt() ?: 0
                val expected = hud.mixedRoundPoint?.roundToInt()
                if (dama > 0 || riichi > 0 || expected != null) {
                    Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
                        Text(
                            text = "预计点数",
                            color = Color(0xFF94A3B8),
                            fontSize = 9.sp,
                            fontWeight = FontWeight.SemiBold
                        )
                        Row(
                            horizontalArrangement = Arrangement.spacedBy(6.dp),
                            modifier = Modifier.fillMaxWidth()
                        ) {
                            if (dama > 0) {
                                Text(
                                    text = "默 $dama",
                                    color = Color(0xFFE2E8F0),
                                    fontSize = 10.sp
                                )
                            }
                            if (riichi > 0) {
                                Text(
                                    text = "立 $riichi",
                                    color = Color(0xFFFDE047),
                                    fontSize = 10.sp,
                                    fontWeight = FontWeight.Bold
                                )
                            }
                            if (expected != null && (dama == 0 && riichi == 0 || expected != 0)) {
                                val sign = if (expected > 0) "+" else ""
                                Text(
                                    text = "期望 $sign$expected",
                                    color = if (expected >= 0) Color(0xFF4ADE80) else Color(0xFFF87171),
                                    fontSize = 10.sp
                                )
                            }
                        }
                    }
                }

                // Live Opponents Tenpai Rate (实时听牌率)
                if (hud.opponents.isNotEmpty()) {
                    HorizontalDivider(color = Color(0xFF334155), thickness = 0.5.dp)
                    Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
                        Text(
                            text = "实时听牌率",
                            color = Color(0xFF94A3B8),
                            fontSize = 9.sp,
                            fontWeight = FontWeight.SemiBold
                        )
                        Row(
                            horizontalArrangement = Arrangement.SpaceBetween,
                            modifier = Modifier.fillMaxWidth()
                        ) {
                            hud.opponents.forEach { opp ->
                                Column(horizontalAlignment = Alignment.CenterHorizontally) {
                                    Text(
                                        text = "座${opp.seat}",
                                        color = Color(0xFF94A3B8),
                                        fontSize = 9.sp
                                    )
                                    Text(
                                        text = if (opp.isRiichi) "立直" else "${opp.tenpaiRate.roundToInt()}%",
                                        color = if (opp.isRiichi) Color(0xFFF87171) else Color(0xFF38BDF8),
                                        fontSize = 10.sp,
                                        fontWeight = FontWeight.Bold
                                    )
                                }
                            }
                        }
                    }
                }

                // Waits & Attack/Defence hint
                if (hud.waits.isNotEmpty()) {
                    HorizontalDivider(color = Color(0xFF334155), thickness = 0.5.dp)
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(3.dp)
                    ) {
                        Text(
                            text = "待${hud.waitsTotal ?: 0}",
                            color = Color(0xFF94A3B8),
                            fontSize = 9.sp
                        )
                        hud.waits.take(5).forEach { w ->
                            TileView(tile = w.tile, width = 18.dp, height = 25.dp)
                        }
                    }
                }

                if (hud.bestAttackDiscard != null || hud.bestDefenceDiscard != null) {
                    Row(
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                        modifier = Modifier.fillMaxWidth()
                    ) {
                        hud.bestAttackDiscard?.let { atk ->
                            Text(
                                text = "攻:${tileDisplayName(atk)}",
                                color = Color(0xFFFB923C),
                                fontSize = 10.sp,
                                fontWeight = FontWeight.SemiBold
                            )
                        }
                        hud.bestDefenceDiscard?.let { def ->
                            Text(
                                text = "守:${tileDisplayName(def)}",
                                color = Color(0xFF34D399),
                                fontSize = 10.sp,
                                fontWeight = FontWeight.SemiBold
                            )
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun CompactCandidateRow(cand: BotCandidateUi, isTop: Boolean) {
    val barColor = if (isTop) Color(0xFF38BDF8) else Color(0xFF64748B)
    val fraction = (cand.probPct / 100f).coerceIn(0.06f, 1f)

    Row(
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(4.dp),
        modifier = Modifier.fillMaxWidth()
    ) {
        Text(
            text = actionLabel(cand.action),
            color = if (isTop) Color(0xFF38BDF8) else Color(0xFFCBD5E1),
            fontSize = if (isTop) 11.sp else 10.sp,
            fontWeight = if (isTop) FontWeight.ExtraBold else FontWeight.Medium,
            modifier = Modifier.width(26.dp)
        )
        if (cand.tile != null) {
            TileView(
                tile = cand.tile,
                width = if (isTop) 21.dp else 18.dp,
                height = if (isTop) 29.dp else 25.dp
            )
        }
        Box(
            modifier = Modifier
                .weight(1f)
                .height(5.dp)
                .clip(RoundedCornerShape(3.dp))
                .background(Color(0xFF1E293B))
        ) {
            Box(
                modifier = Modifier
                    .fillMaxWidth(fraction)
                    .height(5.dp)
                    .clip(RoundedCornerShape(3.dp))
                    .background(barColor)
            )
        }
        Text(
            text = "${cand.probPct.roundToInt()}%",
            color = if (isTop) Color.White else Color(0xFF94A3B8),
            fontSize = 10.sp,
            fontWeight = if (isTop) FontWeight.Bold else FontWeight.Normal,
            modifier = Modifier.width(28.dp)
        )
    }
}
