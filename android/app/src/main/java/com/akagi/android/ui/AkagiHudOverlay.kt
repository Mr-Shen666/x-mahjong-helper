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
import com.akagi.android.model.BotCandidateUi
import com.akagi.android.model.GamePlatform
import com.akagi.android.model.HudPayload
import kotlin.math.roundToInt

private fun actionLabel(action: String): String = when (action) {
    "dahai" -> "切"
    "reach" -> "立直"
    "pon" -> "碰"
    "chi" -> "吃"
    "daiminkan" -> "大明杠"
    "ankan" -> "暗杠"
    "kakan" -> "加杠"
    "hora" -> "和牌"
    "kyushu" -> "九种九牌"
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
    platform: GamePlatform,
    hudAlpha: Float,
    onOpenSettings: () -> Unit,
    onReload: () -> Unit,
    modifier: Modifier = Modifier
) {
    var offsetX by remember { mutableFloatStateOf(16f) }
    var offsetY by remember { mutableFloatStateOf(16f) }
    var collapsed by remember { mutableStateOf(false) }

    val bgColor = Color(0xFF0F172A).copy(alpha = hudAlpha)
    val borderColor = Color(0xFF38BDF8).copy(alpha = 0.45f)
    val shape = RoundedCornerShape(12.dp)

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
            .widthIn(min = 190.dp, max = 270.dp)
            .padding(horizontal = 10.dp, vertical = 7.dp)
    ) {
        Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
            // Top bar (draggable handle + quick status + actions)
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.SpaceBetween,
                modifier = Modifier.fillMaxWidth()
            ) {
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(5.dp),
                    modifier = Modifier.clickable { collapsed = !collapsed }
                ) {
                    Box(
                        modifier = Modifier
                            .size(8.dp)
                            .clip(CircleShape)
                            .background(
                                when {
                                    hud.botReady && hud.inGame -> Color(0xFF22C55E)
                                    hud.framesSeen > 0 -> Color(0xFFF59E0B)
                                    else -> Color(0xFF64748B)
                                }
                            )
                    )
                    Text(
                        text = if (hud.inGame) {
                            "${windLabel(hud.bakaze)}${hud.kyoku}局 ${hud.honba}本"
                        } else {
                            "Akagi · ${platform.displayName}"
                        },
                        color = Color.White,
                        fontSize = 12.sp,
                        fontWeight = FontWeight.Bold
                    )
                }

                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(6.dp)
                ) {
                    Icon(
                        imageVector = Icons.Default.Refresh,
                        contentDescription = "刷新",
                        tint = Color(0xFF94A3B8),
                        modifier = Modifier
                            .size(16.dp)
                            .clickable { onReload() }
                    )
                    Icon(
                        imageVector = Icons.Default.Settings,
                        contentDescription = "设置与平台",
                        tint = Color(0xFF94A3B8),
                        modifier = Modifier
                            .size(16.dp)
                            .clickable { onOpenSettings() }
                    )
                    Icon(
                        imageVector = if (collapsed) Icons.Default.ExpandMore else Icons.Default.ExpandLess,
                        contentDescription = "折叠",
                        tint = Color(0xFFCBD5E1),
                        modifier = Modifier
                            .size(18.dp)
                            .clickable { collapsed = !collapsed }
                    )
                }
            }

            if (collapsed) {
                // Compact single-line summary when collapsed
                val top = hud.botCandidates.firstOrNull()
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(6.dp)
                ) {
                    if (top != null) {
                        Text(
                            text = "AI: ${actionLabel(top.action)}",
                            color = Color(0xFF38BDF8),
                            fontSize = 12.sp,
                            fontWeight = FontWeight.Bold
                        )
                        if (top.tile != null) {
                            TileView(tile = top.tile, width = 20.dp, height = 28.dp)
                        }
                        Text(
                            text = "${top.probPct.roundToInt()}%",
                            color = Color(0xFFE2E8F0),
                            fontSize = 11.sp
                        )
                    } else {
                        Text(
                            text = hud.shanten?.let { shantenLabel(it) } ?: hud.status,
                            color = Color(0xFFCBD5E1),
                            fontSize = 11.sp
                        )
                    }
                }
            } else {
                // Expanded full HUD
                if (!hud.inGame) {
                    Text(
                        text = hud.status,
                        color = Color(0xFFCBD5E1),
                        fontSize = 11.sp
                    )
                    Text(
                        text = "已捕获 WS 帧: ${hud.framesSeen} · 事件: ${hud.eventsSeen}",
                        color = Color(0xFF64748B),
                        fontSize = 10.sp
                    )
                } else {
                    // Dora + Shanten + Agari rate strip
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(6.dp),
                        modifier = Modifier.fillMaxWidth()
                    ) {
                        hud.shanten?.let { s ->
                            val badgeBg = if (s <= 0) Color(0xFF16A34A) else Color(0xFF1E293B)
                            Text(
                                text = shantenLabel(s),
                                color = Color.White,
                                fontSize = 11.sp,
                                fontWeight = FontWeight.Bold,
                                modifier = Modifier
                                    .clip(RoundedCornerShape(4.dp))
                                    .background(badgeBg)
                                    .padding(horizontal = 6.dp, vertical = 2.dp)
                            )
                        }
                        if (hud.isFuriten) {
                            Text(
                                text = "振听",
                                color = Color.White,
                                fontSize = 10.sp,
                                fontWeight = FontWeight.Bold,
                                modifier = Modifier
                                    .clip(RoundedCornerShape(4.dp))
                                    .background(Color(0xFFDC2626))
                                    .padding(horizontal = 5.dp, vertical = 2.dp)
                            )
                        }
                        hud.avgAgariRate?.let { rate ->
                            if (rate > 0.1) {
                                Text(
                                    text = "和率 ${rate.roundToInt()}%",
                                    color = Color(0xFFFDE047),
                                    fontSize = 11.sp,
                                    fontWeight = FontWeight.SemiBold
                                )
                            }
                        }
                        Spacer(modifier = Modifier.weight(1f))
                        if (hud.doraMarkers.isNotEmpty()) {
                            Row(horizontalArrangement = Arrangement.spacedBy(2.dp)) {
                                hud.doraMarkers.take(3).forEach { d ->
                                    TileView(tile = d, width = 18.dp, height = 25.dp)
                                }
                            }
                        }
                    }

                    // AI Recommendations (Top-3 from embedded native_bot)
                    if (hud.botCandidates.isNotEmpty()) {
                        HorizontalDivider(color = Color(0xFF334155), thickness = 0.5.dp)
                        Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                            hud.botCandidates.take(3).forEachIndexed { idx, cand ->
                                BotCandidateRow(cand = cand, isTop = idx == 0)
                            }
                        }
                    }

                    // Waits row
                    if (hud.waits.isNotEmpty()) {
                        HorizontalDivider(color = Color(0xFF334155), thickness = 0.5.dp)
                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(4.dp)
                        ) {
                            Text(
                                text = "待${hud.waitsTotal ?: 0}枚",
                                color = Color(0xFF94A3B8),
                                fontSize = 10.sp
                            )
                            hud.waits.take(6).forEach { w ->
                                TileView(tile = w.tile, width = 20.dp, height = 28.dp)
                            }
                        }
                    }

                    // Attack / Defence quick hint
                    if (hud.bestAttackDiscard != null || hud.bestDefenceDiscard != null) {
                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(8.dp)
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

                    // Opponents tenpai / riichi strip
                    if (hud.opponents.isNotEmpty()) {
                        HorizontalDivider(color = Color(0xFF334155), thickness = 0.5.dp)
                        Row(
                            horizontalArrangement = Arrangement.SpaceBetween,
                            modifier = Modifier.fillMaxWidth()
                        ) {
                            hud.opponents.forEach { opp ->
                                Row(
                                    verticalAlignment = Alignment.CenterVertically,
                                    horizontalArrangement = Arrangement.spacedBy(2.dp)
                                ) {
                                    Text(
                                        text = "座${opp.seat}",
                                        color = Color(0xFF94A3B8),
                                        fontSize = 10.sp
                                    )
                                    Text(
                                        text = if (opp.isRiichi) "立直" else "${opp.tenpaiRate.roundToInt()}%",
                                        color = if (opp.isRiichi) Color(0xFFF87171) else Color(0xFFE2E8F0),
                                        fontSize = 10.sp,
                                        fontWeight = if (opp.isRiichi) FontWeight.Bold else FontWeight.Normal
                                    )
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun BotCandidateRow(cand: BotCandidateUi, isTop: Boolean) {
    val barColor = if (isTop) Color(0xFF38BDF8) else Color(0xFF64748B)
    val fraction = (cand.probPct / 100f).coerceIn(0.05f, 1f)

    Row(
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(6.dp),
        modifier = Modifier.fillMaxWidth()
    ) {
        Text(
            text = actionLabel(cand.action),
            color = if (isTop) Color(0xFF38BDF8) else Color(0xFFCBD5E1),
            fontSize = if (isTop) 13.sp else 11.sp,
            fontWeight = if (isTop) FontWeight.ExtraBold else FontWeight.Medium,
            modifier = Modifier.width(34.dp)
        )
        if (cand.tile != null) {
            TileView(
                tile = cand.tile,
                width = if (isTop) 24.dp else 20.dp,
                height = if (isTop) 33.dp else 27.dp
            )
        }
        Column(modifier = Modifier.weight(1f)) {
            Box(
                modifier = Modifier
                    .fillMaxWidth()
                    .height(6.dp)
                    .clip(RoundedCornerShape(3.dp))
                    .background(Color(0xFF1E293B))
            ) {
                Box(
                    modifier = Modifier
                        .fillMaxWidth(fraction)
                        .height(6.dp)
                        .clip(RoundedCornerShape(3.dp))
                        .background(barColor)
                )
            }
        }
        Text(
            text = "${cand.probPct.roundToInt()}%",
            color = if (isTop) Color.White else Color(0xFF94A3B8),
            fontSize = 11.sp,
            fontWeight = if (isTop) FontWeight.Bold else FontWeight.Normal,
            modifier = Modifier.width(34.dp)
        )
    }
}
