package com.xmahjong.helper.ui

import androidx.compose.foundation.Canvas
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
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.ExpandLess
import androidx.compose.material.icons.filled.ExpandMore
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
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.Shadow
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.Fill
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.xmahjong.helper.model.AutoPlayConfig
import com.xmahjong.helper.model.BotCandidateUi
import com.xmahjong.helper.model.HudPayload
import com.xmahjong.helper.model.WaitUi
import kotlin.math.roundToInt

private fun makaActionLabel(action: String, availableOps: List<String>): String = when (action) {
    "dahai" -> "打"
    "reach" -> "立直"
    "pon" -> "碰"
    "chi" -> "吃"
    "daiminkan", "ankan", "kakan" -> "杠"
    "hora" -> when {
        "zimo" in availableOps && "ron" !in availableOps -> "自摸"
        "ron" in availableOps -> "荣"
        else -> "和"
    }
    "kyushu" -> "流局"
    "pass" -> "跳过"
    else -> action
}

private fun makaActionBadgeGlyph(action: String, availableOps: List<String>): String = when (action) {
    "pass" -> "跳过"
    "kyushu" -> "流局"
    "reach" -> "立直"
    "hora" -> if ("zimo" in availableOps && "ron" !in availableOps) "自摸" else "荣和"
    else -> makaActionLabel(action, availableOps)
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
fun HelperHudOverlay(
    hud: HudPayload,
    autoPlayConfig: AutoPlayConfig,
    hudAlpha: Float,
    onOpenSettings: () -> Unit,
    modifier: Modifier = Modifier
) {
    var offsetX by remember { mutableFloatStateOf(12f) }
    var offsetY by remember { mutableFloatStateOf(12f) }
    var collapsed by remember { mutableStateOf(true) }

    // Authentic Mahjong Soul CN MAKA deep navy-blue panel palette
    val bgColor = Color(0xFF132644).copy(alpha = hudAlpha)
    val borderColor = Color(0xFF4B7BB6).copy(alpha = 0.55f)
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
            .widthIn(min = 168.dp, max = 224.dp)
            .padding(horizontal = 8.dp, vertical = 6.dp)
    ) {
        Column(verticalArrangement = Arrangement.spacedBy(5.dp)) {
            // 1. Compact Header (Restart button moved into Settings per requirement 6)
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
                    } else {
                        Text(
                            text = "X麻将助手",
                            color = Color(0xFFE2E8F0),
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

            // 2. MAKA-Style Model Action Prompts (Horizontal cards matching Mahjong Soul CN MAKA UI)
            val showCollapsedTenpai = collapsed && hud.inGame && hud.waits.isNotEmpty()
            if (hud.botCandidates.isNotEmpty()) {
                Row(
                    horizontalArrangement = Arrangement.spacedBy(5.dp),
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
                    text = if (hud.inGame) {
                        hud.shanten?.let { shantenLabel(it) } ?: "等待出牌"
                    } else {
                        "等待对局"
                    },
                    color = Color(0xFF94A3B8),
                    fontSize = 11.sp
                )
            }

            // 3. Collapsed Mode: Real-time Ron & Tsumo Winning Points per Wait Tile (Requirement 4)
            if (showCollapsedTenpai) {
                if (hud.botCandidates.isNotEmpty()) {
                    HorizontalDivider(color = Color(0xFF2B4870), thickness = 0.5.dp)
                }
                CollapsedTenpaiPointsPanel(
                    waits = hud.waits,
                    isFuriten = hud.isFuriten
                )
            }

            // 4. Streamlined Expanded Details (Requirement 2: no 待/攻/守, no agari rate, no opponent points)
            if (!collapsed && hud.inGame) {
                HorizontalDivider(color = Color(0xFF2B4870), thickness = 0.5.dp)

                // Own Tenpai/Shanten + Furiten + Dora Indicators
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

                // Other 3 Players: Tenpai Rate ONLY
                if (hud.opponents.isNotEmpty()) {
                    HorizontalDivider(color = Color(0xFF2B4870), thickness = 0.5.dp)
                    Column(verticalArrangement = Arrangement.spacedBy(3.dp)) {
                        Row(
                            horizontalArrangement = Arrangement.SpaceBetween,
                            modifier = Modifier.fillMaxWidth()
                        ) {
                            Text(
                                text = "他家",
                                color = Color(0xFF94A3B8),
                                fontSize = 9.sp,
                                fontWeight = FontWeight.SemiBold
                            )
                            Text(
                                text = "听牌率",
                                color = Color(0xFF94A3B8),
                                fontSize = 9.sp,
                                fontWeight = FontWeight.SemiBold
                            )
                        }
                        hud.opponents.forEach { opp ->
                            val seatName = opp.relativeSeat.ifEmpty { "座${opp.seat}" }
                            val rateText = if (opp.isRiichi) {
                                "100% (立直)"
                            } else {
                                "${opp.tenpaiRate.roundToInt()}%"
                            }
                            Row(
                                verticalAlignment = Alignment.CenterVertically,
                                horizontalArrangement = Arrangement.SpaceBetween,
                                modifier = Modifier.fillMaxWidth()
                            ) {
                                Text(
                                    text = seatName,
                                    color = Color(0xFFE2E8F0),
                                    fontSize = 10.sp,
                                    fontWeight = FontWeight.Medium
                                )
                                Text(
                                    text = rateText,
                                    color = if (opp.isRiichi) Color(0xFFF87171) else Color(0xFF38BDF8),
                                    fontSize = 10.sp,
                                    fontWeight = FontWeight.Bold
                                )
                            }
                        }
                    }
                }
            }
        }
    }
}

/**
 * Renders one MAKA-style recommendation card:
 * - Top pill badge with action text + integer weight (no `%`) + MAKA cat-ears mascot on top-right
 * - #1 choice highlighted with golden-yellow badge + warm glow; secondary choices in MAKA sky-blue
 * - Body displays full-width tile (for 打 / 立直 / 杠 / 荣 / 自摸), 2-tile meld pair (for 吃 / 碰),
 *   or aligned MAKA emblem card (for 跳过 / 流局).
 */
@Composable
private fun MakaCandidateCard(
    cand: BotCandidateUi,
    availableOps: List<String>,
    isTop: Boolean
) {
    val label = makaActionLabel(cand.action, availableOps)
    val weightInt = cand.probPct.roundToInt().coerceIn(0, 100)
    val isPairCall = (cand.action == "chi" || cand.action == "pon") && cand.consumed.size >= 2
    val cardWidth = if (isPairCall) 58.dp else 46.dp
    val bodyHeight = 56.dp
    val tagShape = RoundedCornerShape(4.dp)

    val tagBrush = if (isTop) {
        Brush.verticalGradient(listOf(Color(0xFFFFE66D), Color(0xFFF6C02A)))
    } else {
        Brush.verticalGradient(listOf(Color(0xFF3B8CE0), Color(0xFF286EC0)))
    }
    val tagBorder = if (isTop) Color(0xFFFFFBEB) else Color(0xFF6EB0F2)
    val textColor = if (isTop) Color(0xFF241404) else Color.White
    val textShadowColor = if (isTop) Color.White else Color(0xFF102E5A)

    Box(
        modifier = Modifier
            .width(cardWidth)
            .padding(top = 5.dp)
    ) {
        Column(
            verticalArrangement = Arrangement.spacedBy(1.dp),
            modifier = Modifier.fillMaxWidth()
        ) {
            // MAKA Top Header Pill
            Box(
                modifier = Modifier
                    .fillMaxWidth()
                    .height(19.dp)
                    .then(
                        if (isTop) {
                            Modifier.shadow(
                                elevation = 4.dp,
                                shape = tagShape,
                                ambientColor = Color(0xFFFDE047),
                                spotColor = Color(0xFFFDE047)
                            )
                        } else {
                            Modifier
                        }
                    )
                    .clip(tagShape)
                    .background(tagBrush)
                    .border(if (isTop) 1.dp else 0.8.dp, tagBorder, tagShape)
                    .padding(horizontal = 3.5.dp),
                contentAlignment = Alignment.Center
            ) {
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.SpaceBetween,
                    modifier = Modifier.fillMaxWidth()
                ) {
                    Text(
                        text = label,
                        color = textColor,
                        fontSize = if (label.length >= 2) 9.5.sp else 10.5.sp,
                        fontWeight = FontWeight.ExtraBold,
                        maxLines = 1,
                        softWrap = false,
                        style = TextStyle(
                            shadow = Shadow(
                                color = textShadowColor,
                                offset = Offset.Zero,
                                blurRadius = 2.5f
                            )
                        )
                    )
                    Text(
                        text = "$weightInt",
                        color = textColor,
                        fontSize = 10.5.sp,
                        fontWeight = FontWeight.ExtraBold,
                        maxLines = 1,
                        softWrap = false,
                        style = TextStyle(
                            shadow = Shadow(
                                color = textShadowColor,
                                offset = Offset.Zero,
                                blurRadius = 2f
                            )
                        )
                    )
                }
            }

            // MAKA Card Body
            if (isPairCall) {
                val bodyShape = RoundedCornerShape(4.dp)
                Box(
                    modifier = Modifier
                        .width(cardWidth)
                        .height(bodyHeight)
                        .clip(bodyShape)
                        .background(
                            Brush.verticalGradient(
                                listOf(Color(0xFF1D355B), Color(0xFF142744))
                            )
                        )
                        .border(
                            width = if (isTop) 1.dp else 0.8.dp,
                            color = if (isTop) Color(0xFFFACC15) else Color(0xFF3A5F94),
                            shape = bodyShape
                        ),
                    contentAlignment = Alignment.Center
                ) {
                    Row(
                        horizontalArrangement = Arrangement.spacedBy(2.dp),
                        verticalAlignment = Alignment.CenterVertically
                    ) {
                        cand.consumed.take(2).forEach { t ->
                            TileView(
                                tile = t,
                                width = 25.dp,
                                height = 36.dp,
                                highlighted = isTop
                            )
                        }
                    }
                }
            } else if (cand.tile != null) {
                TileView(
                    tile = cand.tile,
                    width = cardWidth,
                    height = bodyHeight,
                    highlighted = isTop
                )
            } else {
                val bodyShape = RoundedCornerShape(4.dp)
                val badgeText = makaActionBadgeGlyph(cand.action, availableOps)
                Box(
                    modifier = Modifier
                        .width(cardWidth)
                        .height(bodyHeight)
                        .clip(bodyShape)
                        .background(
                            Brush.verticalGradient(
                                listOf(Color(0xFF1E3860), Color(0xFF132542))
                            )
                        )
                        .border(
                            width = if (isTop) 1.dp else 0.8.dp,
                            color = if (isTop) Color(0xFFFACC15) else Color(0xFF3E669C),
                            shape = bodyShape
                        ),
                    contentAlignment = Alignment.Center
                ) {
                    Box(
                        modifier = Modifier
                            .size(34.dp)
                            .clip(CircleShape)
                            .background(
                                if (isTop) {
                                    Color(0xFFFACC15).copy(alpha = 0.16f)
                                } else {
                                    Color(0xFF38BDF8).copy(alpha = 0.14f)
                                }
                            )
                            .border(
                                width = 1.dp,
                                color = if (isTop) Color(0xFFFDE047) else Color(0xFF60A5FA),
                                shape = CircleShape
                            ),
                        contentAlignment = Alignment.Center
                    ) {
                        Text(
                            text = badgeText,
                            color = if (isTop) Color(0xFFFEF08A) else Color(0xFFE0F2FE),
                            fontSize = 10.sp,
                            fontWeight = FontWeight.ExtraBold,
                            textAlign = TextAlign.Center,
                            maxLines = 1,
                            softWrap = false
                        )
                    }
                }
            }
        }

        // MAKA Cat-Head Silhouette perched on top-right of the header pill
        MakaCatBadge(
            isTop = isTop,
            modifier = Modifier
                .align(Alignment.TopEnd)
                .offset(x = (-2).dp, y = (-5).dp)
        )
    }
}

@Composable
private fun MakaCatBadge(
    isTop: Boolean,
    modifier: Modifier = Modifier
) {
    val fillColor = if (isTop) Color(0xFFF5A623) else Color(0xFF2E73C2)
    val outlineColor = if (isTop) Color(0xFFFFFBEB) else Color(0xFF6EB0F2)
    val eyeColor = if (isTop) Color.White else Color(0xFF8CC5FA)

    Canvas(
        modifier = modifier
            .width(14.dp)
            .height(9.dp)
    ) {
        val w = size.width
        val h = size.height
        val path = Path().apply {
            moveTo(w * 0.08f, h * 0.92f)
            lineTo(w * 0.19f, h * 0.10f)
            lineTo(w * 0.39f, h * 0.36f)
            lineTo(w * 0.61f, h * 0.36f)
            lineTo(w * 0.81f, h * 0.10f)
            lineTo(w * 0.92f, h * 0.92f)
            close()
        }
        drawPath(
            path = path,
            color = outlineColor,
            style = Stroke(width = 1.1.dp.toPx(), join = StrokeJoin.Round)
        )
        drawPath(
            path = path,
            color = fillColor,
            style = Fill
        )
        val eyeW = w * 0.11f
        val eyeH = h * 0.24f
        drawOval(
            color = eyeColor,
            topLeft = Offset(w * 0.31f, h * 0.52f),
            size = Size(eyeW, eyeH)
        )
        drawOval(
            color = eyeColor,
            topLeft = Offset(w * 0.58f, h * 0.52f),
            size = Size(eyeW, eyeH)
        )
    }
}

@Composable
private fun CollapsedTenpaiPointsPanel(
    waits: List<WaitUi>,
    isFuriten: Boolean
) {
    val maxRon = remember(waits) { waits.mapNotNull { it.ronPoints }.maxOrNull() }
    val minRon = remember(waits) { waits.mapNotNull { it.ronPoints }.minOrNull() }
    val hasRonDiff = maxRon != null && (minRon != maxRon || waits.any { it.ronPoints == null })

    val maxTsumo = remember(waits) { waits.mapNotNull { it.tsumoPoints }.maxOrNull() }
    val minTsumo = remember(waits) { waits.mapNotNull { it.tsumoPoints }.minOrNull() }
    val hasTsumoDiff = maxTsumo != null && (minTsumo != maxTsumo || waits.any { it.tsumoPoints == null })

    Column(
        verticalArrangement = Arrangement.spacedBy(3.dp),
        modifier = Modifier.fillMaxWidth()
    ) {
        Row(
            verticalAlignment = Alignment.CenterVertically,
            modifier = Modifier.fillMaxWidth()
        ) {
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(4.dp),
                modifier = Modifier.weight(1f)
            ) {
                Text(
                    text = "听牌",
                    color = Color.White,
                    fontSize = 9.sp,
                    fontWeight = FontWeight.Bold,
                    modifier = Modifier
                        .clip(RoundedCornerShape(3.dp))
                        .background(Color(0xFF16A34A))
                        .padding(horizontal = 4.dp, vertical = 1.dp)
                )
                if (isFuriten) {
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
            }
            Text(
                text = "荣和",
                color = Color(0xFF94A3B8),
                fontSize = 9.sp,
                fontWeight = FontWeight.SemiBold,
                textAlign = TextAlign.End,
                modifier = Modifier.width(50.dp)
            )
            Text(
                text = "自摸合计",
                color = Color(0xFF94A3B8),
                fontSize = 9.sp,
                fontWeight = FontWeight.SemiBold,
                textAlign = TextAlign.End,
                modifier = Modifier.width(52.dp)
            )
        }

        Column(
            verticalArrangement = Arrangement.spacedBy(2.5.dp),
            modifier = Modifier
                .fillMaxWidth()
                .heightIn(max = 165.dp)
                .verticalScroll(rememberScrollState())
        ) {
            waits.forEach { w ->
                val isHighRon = hasRonDiff && !isFuriten && w.ronPoints != null && w.ronPoints == maxRon
                val isHighTsumo = hasTsumoDiff && w.tsumoPoints != null && w.tsumoPoints == maxTsumo

                val (ronText, ronColor) = when {
                    isFuriten -> "振听" to Color(0xFFF87171)
                    w.ronPoints == null -> "无役" to Color(0xFF64748B)
                    isHighRon -> "${w.ronPoints}" to Color(0xFFFDE047)
                    else -> "${w.ronPoints}" to Color(0xFFE2E8F0)
                }

                val (tsumoText, tsumoColor) = when {
                    w.tsumoPoints == null -> "无役" to Color(0xFF64748B)
                    isHighTsumo -> "${w.tsumoPoints}" to Color(0xFFFDE047)
                    else -> "${w.tsumoPoints}" to Color(0xFFBAE6FD)
                }

                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    modifier = Modifier.fillMaxWidth()
                ) {
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(3.dp),
                        modifier = Modifier.weight(1f)
                    ) {
                        TileView(
                            tile = w.tile,
                            width = 18.dp,
                            height = 24.dp,
                            highlighted = isHighRon || isHighTsumo
                        )
                        Text(
                            text = "×${w.left}",
                            color = if (w.left > 0) Color(0xFF94A3B8) else Color(0xFF475569),
                            fontSize = 9.sp,
                            maxLines = 1,
                            softWrap = false
                        )
                    }
                    Text(
                        text = ronText,
                        color = ronColor,
                        fontSize = 10.sp,
                        fontWeight = if (isHighRon || isFuriten) FontWeight.ExtraBold else FontWeight.SemiBold,
                        textAlign = TextAlign.End,
                        maxLines = 1,
                        softWrap = false,
                        modifier = Modifier.width(50.dp)
                    )
                    Text(
                        text = tsumoText,
                        color = tsumoColor,
                        fontSize = 10.sp,
                        fontWeight = if (isHighTsumo) FontWeight.ExtraBold else FontWeight.SemiBold,
                        textAlign = TextAlign.End,
                        maxLines = 1,
                        softWrap = false,
                        modifier = Modifier.width(52.dp)
                    )
                }
            }
        }
    }
}
