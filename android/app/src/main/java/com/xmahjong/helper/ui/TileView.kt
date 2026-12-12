package com.xmahjong.helper.ui

import android.content.Context
import android.graphics.BitmapFactory
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import java.util.concurrent.ConcurrentHashMap

private object TileBitmapCache {
    private val cache = ConcurrentHashMap<String, ImageBitmap>()

    fun get(context: Context, mjai: String): ImageBitmap? {
        cache[mjai]?.let { return it }
        return runCatching {
            context.assets.open("tiles/$mjai.png").use { stream ->
                BitmapFactory.decodeStream(stream)?.asImageBitmap()
            }
        }.getOrNull()?.also { bmp ->
            cache[mjai] = bmp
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

/**
 * Renders a Mahjong tile in authentic Mahjong Soul CN MAKA analysis style:
 * clean porcelain-white face + subtle 3D bottom lip + ink-black wind glyphs.
 */
@Composable
fun TileView(
    tile: String,
    modifier: Modifier = Modifier,
    width: Dp = 26.dp,
    height: Dp = 36.dp,
    highlighted: Boolean = false
) {
    val context = LocalContext.current
    val bitmap = remember(tile) { TileBitmapCache.get(context, tile) }
    val isRed = tile.endsWith("r")
    val isWind = tile == "E" || tile == "S" || tile == "W" || tile == "N"
    val isHaku = tile == "P"
    val isCompact = height <= 30.dp
    val outerShape = RoundedCornerShape(if (isCompact) 2.5.dp else 4.dp)
    val faceShape = RoundedCornerShape(if (isCompact) 2.dp else 3.5.dp)

    Box(
        modifier = modifier
            .width(width)
            .height(height)
            .clip(outerShape)
            .background(Color(0xFFC2C9D4))
            .border(
                width = if (highlighted) 0.8.dp else 0.6.dp,
                color = if (highlighted) Color(0xFFFACC15) else Color(0xFFB4BCC9),
                shape = outerShape
            )
            .padding(
                start = 0.5.dp,
                end = 0.5.dp,
                top = 0.5.dp,
                bottom = if (isCompact) 1.dp else 1.8.dp
            )
    ) {
        Box(
            modifier = Modifier
                .fillMaxSize()
                .clip(faceShape)
                .background(
                    Brush.verticalGradient(
                        colors = listOf(
                            Color(0xFFF8F9FB),
                            Color(0xFFECEEF2)
                        )
                    )
                )
                .padding(horizontal = if (isCompact) 1.dp else 2.dp, vertical = if (isCompact) 1.dp else 2.dp),
            contentAlignment = Alignment.Center
        ) {
            if (isHaku) {
                Box(
                    modifier = Modifier
                        .fillMaxSize()
                        .padding(2.dp)
                        .border(0.7.dp, Color(0xFFDCE1EA), RoundedCornerShape(2.dp))
                )
            } else if (bitmap != null) {
                Image(
                    bitmap = bitmap,
                    contentDescription = tileDisplayName(tile),
                    contentScale = ContentScale.Fit,
                    colorFilter = if (isWind) ColorFilter.tint(Color(0xFF14181F)) else null,
                    modifier = Modifier.fillMaxSize()
                )
            } else {
                Text(
                    text = tileDisplayName(tile),
                    color = if (isRed) Color(0xFFDC2626) else Color(0xFF14181F),
                    fontSize = 10.sp,
                    fontWeight = FontWeight.Bold
                )
            }
        }
    }
}
