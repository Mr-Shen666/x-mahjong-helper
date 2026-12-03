package com.xmahjong.helper.ui

import android.content.Context
import android.graphics.BitmapFactory
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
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
 * Renders a Mahjong tile in authentic Mahjong Soul 3D style:
 * golden-amber tile backing edge + ivory porcelain face + real Riichi Mahjong tile art.
 */
@Composable
fun TileView(
    tile: String,
    modifier: Modifier = Modifier,
    width: Dp = 26.dp,
    height: Dp = 36.dp
) {
    val context = LocalContext.current
    val bitmap = remember(tile) { TileBitmapCache.get(context, tile) }
    val isRed = tile.endsWith("r")
    val outerShape = RoundedCornerShape(4.dp)
    val faceShape = RoundedCornerShape(topStart = 3.dp, topEnd = 3.dp, bottomStart = 3.dp, bottomEnd = 3.dp)

    // Mahjong Soul golden-amber tile back rim
    Box(
        modifier = modifier
            .width(width)
            .height(height)
            .clip(outerShape)
            .background(
                Brush.verticalGradient(
                    colors = listOf(
                        Color(0xFFF5B742),
                        Color(0xFFD98218)
                    )
                )
            )
            .border(
                width = if (isRed) 1.dp else 0.7.dp,
                color = if (isRed) Color(0xFFEF4444) else Color(0xFF8A520B),
                shape = outerShape
            )
            .padding(top = 2.dp, start = 0.5.dp, end = 0.5.dp, bottom = 0.8.dp)
    ) {
        // Ivory-white porcelain tile face
        Box(
            modifier = Modifier
                .fillMaxSize()
                .clip(faceShape)
                .background(
                    Brush.verticalGradient(
                        colors = listOf(
                            Color(0xFFFFFEFA),
                            Color(0xFFF2EFE6)
                        )
                    )
                )
                .padding(1.5.dp),
            contentAlignment = Alignment.Center
        ) {
            if (bitmap != null) {
                Image(
                    bitmap = bitmap,
                    contentDescription = tileDisplayName(tile),
                    contentScale = ContentScale.Fit,
                    modifier = Modifier.fillMaxSize()
                )
            } else {
                Column(
                    horizontalAlignment = Alignment.CenterHorizontally,
                    modifier = Modifier.fillMaxWidth()
                ) {
                    Text(
                        text = tileDisplayName(tile),
                        color = if (isRed) Color(0xFFDC2626) else Color(0xFF1E293B),
                        fontSize = 10.sp,
                        fontWeight = FontWeight.Bold
                    )
                }
            }
        }
    }
}
