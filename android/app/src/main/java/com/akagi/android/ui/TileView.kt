package com.akagi.android.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

private data class TileVisual(
    val top: String,
    val bottom: String,
    val color: Color,
    val isRed: Boolean = false
)

private fun parseTileVisual(mjai: String): TileVisual {
    val isRed = mjai.endsWith("r")
    val base = if (isRed) mjai.dropLast(1) else mjai
    return when (base) {
        "E" -> TileVisual("東", "", Color(0xFF1E293B))
        "S" -> TileVisual("南", "", Color(0xFF1E293B))
        "W" -> TileVisual("西", "", Color(0xFF1E293B))
        "N" -> TileVisual("北", "", Color(0xFF1E293B))
        "P" -> TileVisual("白", "", Color(0xFF475569))
        "F" -> TileVisual("發", "", Color(0xFF15803D))
        "C" -> TileVisual("中", "", Color(0xFFDC2626))
        else -> {
            if (base.length == 2) {
                val num = base[0].toString()
                when (base[1]) {
                    'm' -> TileVisual(
                        num,
                        "萬",
                        if (isRed) Color(0xFFEF4444) else Color(0xFFB91C1C),
                        isRed
                    )
                    'p' -> TileVisual(
                        num,
                        "筒",
                        if (isRed) Color(0xFFEF4444) else Color(0xFF1D4ED8),
                        isRed
                    )
                    's' -> TileVisual(
                        num,
                        "索",
                        if (isRed) Color(0xFFEF4444) else Color(0xFF15803D),
                        isRed
                    )
                    else -> TileVisual(mjai, "", Color(0xFF1E293B))
                }
            } else {
                TileVisual(mjai, "", Color(0xFF1E293B))
            }
        }
    }
}

fun tileDisplayName(mjai: String): String {
    val isRed = mjai.endsWith("r")
    val base = if (isRed) mjai.dropLast(1) else mjai
    val prefix = if (isRed) "赤" else ""
    return when (base) {
        "E" -> "東"
        "S" -> "南"
        "W" -> "西"
        "N" -> "北"
        "P" -> "白"
        "F" -> "發"
        "C" -> "中"
        else -> if (base.length == 2) {
            val suit = when (base[1]) {
                'm' -> "万"
                'p' -> "筒"
                's' -> "索"
                else -> base[1].toString()
            }
            "$prefix${base[0]}$suit"
        } else mjai
    }
}

@Composable
fun TileView(
    tile: String,
    modifier: Modifier = Modifier,
    width: Dp = 26.dp,
    height: Dp = 36.dp
) {
    val v = parseTileVisual(tile)
    val shape = RoundedCornerShape(4.dp)
    val bg = if (v.isRed) Color(0xFFFFF1F2) else Color(0xFFFAF8F2)
    val border = if (v.isRed) Color(0xFFEF4444) else Color(0xFFCBD5E1)

    Box(
        modifier = modifier
            .width(width)
            .height(height)
            .clip(shape)
            .background(bg)
            .border(1.dp, border, shape)
            .padding(vertical = 1.dp),
        contentAlignment = Alignment.Center
    ) {
        if (v.bottom.isEmpty()) {
            Text(
                text = v.top,
                color = v.color,
                fontSize = 14.sp,
                fontWeight = FontWeight.Bold,
                lineHeight = 14.sp
            )
        } else {
            Column(horizontalAlignment = Alignment.CenterHorizontally) {
                Text(
                    text = v.top,
                    color = v.color,
                    fontSize = 12.sp,
                    fontWeight = FontWeight.ExtraBold,
                    lineHeight = 12.sp
                )
                Text(
                    text = v.bottom,
                    color = v.color,
                    fontSize = 9.sp,
                    fontWeight = FontWeight.Bold,
                    lineHeight = 10.sp
                )
            }
        }
    }
}
