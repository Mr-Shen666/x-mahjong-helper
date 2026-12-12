package com.xmahjong.helper.ui

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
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
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.xmahjong.helper.model.BotCandidateUi
import java.util.Locale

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

/**
 * Renders one MAKA-style recommendation card:
 * - Top pill badge with action text and recommendation weight, plus the cat-ears mascot
 * - #1 choice highlighted with golden-yellow badge + warm glow; secondary choices in MAKA sky-blue
 * - Body displays full-width tile (for 打 / 立直 / 杠 / 荣 / 自摸), 2-tile meld pair (for 吃 / 碰),
 *   or aligned MAKA emblem card (for 跳过 / 流局).
 */
@Composable
internal fun MakaCandidateCard(
    cand: BotCandidateUi,
    availableOps: List<String>,
    isTop: Boolean
) {
    val label = makaActionLabel(cand.action, availableOps)
    val weight = cand.probPct.coerceIn(0f, 100f)
    val weightLabel = if (weight > 0f && weight < 0.005f) {
        "<0.01"
    } else {
        String.format(Locale.ROOT, "%.2f", weight).trimEnd('0').trimEnd('.')
    }
    val isPairCall = (cand.action == "chi" || cand.action == "pon") && cand.consumed.size >= 2
    val cardWidth = if (isPairCall) 32.dp else 30.dp
    val bodyHeight = 28.dp
    val tagShape = RoundedCornerShape(2.5.dp)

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
            .padding(top = 3.dp)
    ) {
        Column(
            verticalArrangement = Arrangement.spacedBy(0.5.dp),
            modifier = Modifier.fillMaxWidth()
        ) {
            Box(
                modifier = Modifier
                    .fillMaxWidth()
                    .height(11.dp)
                    .then(
                        if (isTop) {
                            Modifier.shadow(
                                elevation = 2.dp,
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
                    .border(if (isTop) 0.7.dp else 0.5.dp, tagBorder, tagShape)
                    .padding(horizontal = 1.5.dp),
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
                        fontSize = if (label.length >= 2) 5.5.sp else 6.5.sp,
                        fontWeight = FontWeight.ExtraBold,
                        maxLines = 1,
                        softWrap = false,
                        style = TextStyle(
                            shadow = Shadow(
                                color = textShadowColor,
                                offset = Offset.Zero,
                                blurRadius = 1.5f
                            )
                        )
                    )
                    Text(
                        text = weightLabel,
                        color = textColor,
                        fontSize = if (weightLabel.length > 3) 5.5.sp else 6.5.sp,
                        fontWeight = FontWeight.ExtraBold,
                        maxLines = 1,
                        softWrap = false,
                        style = TextStyle(
                            shadow = Shadow(
                                color = textShadowColor,
                                offset = Offset.Zero,
                                blurRadius = 1.5f
                            )
                        )
                    )
                }
            }

            if (isPairCall) {
                val bodyShape = RoundedCornerShape(2.5.dp)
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
                            width = if (isTop) 0.7.dp else 0.5.dp,
                            color = if (isTop) Color(0xFFFACC15) else Color(0xFF3A5F94),
                            shape = bodyShape
                        ),
                    contentAlignment = Alignment.Center
                ) {
                    Row(
                        horizontalArrangement = Arrangement.spacedBy(1.5.dp),
                        verticalAlignment = Alignment.CenterVertically
                    ) {
                        cand.consumed.take(2).forEach { t ->
                            TileView(
                                tile = t,
                                width = 13.dp,
                                height = 19.dp,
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
                val bodyShape = RoundedCornerShape(2.5.dp)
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
                            width = if (isTop) 0.7.dp else 0.5.dp,
                            color = if (isTop) Color(0xFFFACC15) else Color(0xFF3E669C),
                            shape = bodyShape
                        ),
                    contentAlignment = Alignment.Center
                ) {
                    Box(
                        modifier = Modifier
                            .size(18.dp)
                            .clip(CircleShape)
                            .background(
                                if (isTop) {
                                    Color(0xFFFACC15).copy(alpha = 0.16f)
                                } else {
                                    Color(0xFF38BDF8).copy(alpha = 0.14f)
                                }
                            )
                            .border(
                                width = 0.7.dp,
                                color = if (isTop) Color(0xFFFDE047) else Color(0xFF60A5FA),
                                shape = CircleShape
                            ),
                        contentAlignment = Alignment.Center
                    ) {
                        Text(
                            text = badgeText,
                            color = if (isTop) Color(0xFFFEF08A) else Color(0xFFE0F2FE),
                            fontSize = 6.sp,
                            fontWeight = FontWeight.ExtraBold,
                            textAlign = TextAlign.Center,
                            maxLines = 1,
                            softWrap = false
                        )
                    }
                }
            }
        }

        MakaCatBadge(
            isTop = isTop,
            modifier = Modifier
                .align(Alignment.TopEnd)
                .offset(x = (-1).dp, y = (-3).dp)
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
            .width(8.dp)
            .height(5.dp)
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
            style = Stroke(width = 0.7.dp.toPx(), join = StrokeJoin.Round)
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
