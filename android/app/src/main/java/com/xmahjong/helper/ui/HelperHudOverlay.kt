package com.xmahjong.helper.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.displayCutout
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.ExpandLess
import androidx.compose.material.icons.filled.ExpandMore
import androidx.compose.material.icons.filled.Settings
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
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
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.xmahjong.helper.model.AutoPlayConfig
import com.xmahjong.helper.model.HudPayload
import kotlin.math.max
import kotlin.math.roundToInt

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
fun HelperHudOverlay(
    requeueStatus: String?,
    hud: HudPayload,
    autoPlayConfig: AutoPlayConfig,
    hudAlpha: Float,
    onOpenSettings: () -> Unit,
    modifier: Modifier = Modifier
) {
    BoxWithConstraints(modifier = modifier.fillMaxSize()) {
        val density = LocalDensity.current
        val layoutDirection = LocalLayoutDirection.current
        val cutout = WindowInsets.displayCutout

        val marginPx = with(density) { 8.dp.toPx() }
        val minX = cutout.getLeft(density, layoutDirection).toFloat() + marginPx
        val minY = cutout.getTop(density).toFloat() + marginPx
        val rightSafePx = cutout.getRight(density, layoutDirection).toFloat() + marginPx
        val bottomSafePx = cutout.getBottom(density).toFloat() + marginPx

        val containerW = constraints.maxWidth.toFloat()
        val containerH = constraints.maxHeight.toFloat()

        var hudSize by remember { mutableStateOf(IntSize.Zero) }
        var initialized by remember { mutableStateOf(false) }
        var offsetX by remember { mutableFloatStateOf(minX) }
        var offsetY by remember { mutableFloatStateOf(minY) }
        var collapsed by remember { mutableStateOf(true) }

        val maxX = max(minX, containerW - hudSize.width - rightSafePx)
        val maxY = max(minY, containerH - hudSize.height - bottomSafePx)

        // Ensure initial placement and any rotation/size/cutout changes stay inside safe bounds
        LaunchedEffect(minX, minY, maxX, maxY, initialized) {
            if (!initialized) {
                offsetX = minX
                offsetY = minY
                initialized = true
            } else {
                offsetX = offsetX.coerceIn(minX, maxX)
                offsetY = offsetY.coerceIn(minY, maxY)
            }
        }

        val bgColor = Color(0xFF132644).copy(alpha = hudAlpha)
        val borderColor = Color(0xFF4B7BB6).copy(alpha = 0.55f)
        val shape = RoundedCornerShape(10.dp)

        Box(
            modifier = Modifier
                .offset { IntOffset(offsetX.roundToInt(), offsetY.roundToInt()) }
                .onSizeChanged { hudSize = it }
                .pointerInput(minX, minY, maxX, maxY) {
                    detectDragGestures { change, dragAmount ->
                        change.consume()
                        offsetX = (offsetX + dragAmount.x).coerceIn(minX, maxX)
                        offsetY = (offsetY + dragAmount.y).coerceIn(minY, maxY)
                    }
                }
                .clip(shape)
                .background(bgColor)
                .border(1.dp, borderColor, shape)
                .widthIn(min = 104.dp, max = 186.dp)
                .padding(horizontal = 7.dp, vertical = 5.dp)
        ) {
            Column(verticalArrangement = Arrangement.spacedBy(5.dp)) {
                // 1. Compact Header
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
                        Text(
                            text = if (hud.inGame) {
                                "${windLabel(hud.bakaze)}${hud.kyoku}局 ${hud.honba}本"
                            } else {
                                "X麻将助手"
                            },
                            color = if (hud.inGame) Color.White else Color(0xFFE2E8F0),
                            fontSize = 11.sp,
                            fontWeight = FontWeight.Bold
                        )
                        if (autoPlayConfig.enabled) {
                            HudBadge(text = "自动", background = Color(0xFF4ADE80))
                        }
                        if (autoPlayConfig.autoNextMatch) {
                            HudBadge(text = "续局", background = Color(0xFF38BDF8))
                        }
                    }

                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(6.dp)
                    ) {
                        Icon(
                            imageVector = Icons.Default.Settings,
                            contentDescription = "设置",
                            tint = Color(0xFFCBD5E1),
                            modifier = Modifier
                                .size(15.dp)
                                .clickable { onOpenSettings() }
                        )
                        Icon(
                            imageVector = if (collapsed) Icons.Default.ExpandMore else Icons.Default.ExpandLess,
                            contentDescription = "展开/收起",
                            tint = Color(0xFFE2E8F0),
                            modifier = Modifier
                                .size(16.dp)
                                .clickable { collapsed = !collapsed }
                        )
                    }
                }

                // 2. MAKA-Style Model Action Prompts
                val showCollapsedTenpai = collapsed && hud.inGame && hud.waits.isNotEmpty()
                if (hud.botCandidates.isNotEmpty()) {
                    Row(
                        horizontalArrangement = Arrangement.spacedBy(3.dp),
                        verticalAlignment = Alignment.Bottom
                    ) {
                        hud.botCandidates.take(3).forEachIndexed { idx, cand ->
                            MakaCandidateCard(
                                cand = cand,
                                availableOps = hud.availableOps,
                                isTop = idx == 0
                            )
                        }
                    }
                } else if (!showCollapsedTenpai) {
                    Text(
                        text = when {
                            hud.inGame -> hud.shanten?.let(::shantenLabel) ?: "等待出牌"
                            hud.matchQueuing -> "正在匹配下一把…"
                            requeueStatus != null -> requeueStatus
                            hud.matchPending -> "匹配请求已发送，状态未确认"
                            hud.status.startsWith("匹配失败") -> hud.status
                            hud.gameEnded -> "对局已结束"
                            else -> "等待对局"
                        },
                        color = Color(0xFF94A3B8),
                        fontSize = 11.sp
                    )
                }

                // 3. Collapsed Mode: Real-time Ron & Tsumo Winning Points per Wait Tile
                if (showCollapsedTenpai) {
                    if (hud.botCandidates.isNotEmpty()) {
                        HorizontalDivider(color = Color(0xFF2B4870), thickness = 0.5.dp)
                    }
                    CollapsedTenpaiPointsPanel(
                        waits = hud.waits,
                        isFuriten = hud.isFuriten
                    )
                }

                // 4. Expanded Details: Shanten + Furiten + Dora Indicators
                if (!collapsed && hud.inGame) {
                    HorizontalDivider(color = Color(0xFF2B4870), thickness = 0.5.dp)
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
                                    .background(if (s <= 0) Color(0xFF16A34A) else Color(0xFF1E3A5F))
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
                        Spacer(modifier = Modifier.weight(1f))
                        if (hud.doraMarkers.isNotEmpty()) {
                            Row(horizontalArrangement = Arrangement.spacedBy(2.dp)) {
                                hud.doraMarkers.take(5).forEach { d ->
                                    TileView(tile = d, width = 15.dp, height = 21.dp)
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
private fun HudBadge(text: String, background: Color) {
    Text(
        text = text,
        color = Color(0xFF0F172A),
        fontSize = 9.sp,
        fontWeight = FontWeight.ExtraBold,
        modifier = Modifier
            .clip(RoundedCornerShape(3.dp))
            .background(background)
            .padding(horizontal = 4.dp, vertical = 1.dp)
    )
}
