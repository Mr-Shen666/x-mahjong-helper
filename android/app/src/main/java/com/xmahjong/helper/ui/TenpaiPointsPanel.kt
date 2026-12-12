package com.xmahjong.helper.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.xmahjong.helper.model.WaitUi

@Composable
internal fun CollapsedTenpaiPointsPanel(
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
