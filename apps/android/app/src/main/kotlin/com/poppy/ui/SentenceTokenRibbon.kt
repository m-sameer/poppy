package com.poppy.ui

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.snapshots.SnapshotStateMap
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.layout.LayoutCoordinates
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.text.TextMeasurer
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.drawText
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.poppy.bridge.generated.Language
import com.poppy.bridge.generated.TokenAnalysis
import kotlin.math.abs

/**
 * Interactive RTL/LTR word ribbon for sentence-level analysis with the S1
 * dependency arc band (`SPEC.md §8.4`).
 *
 * Every token is wrapped in Unicode `FSI` (`U+2068`) … `PDI` (`U+2069`). When
 * [arcs] is non-empty, a [ArcBandHeight] band is reserved above the chips:
 * every dependency is drawn as a faint quadratic Bézier from the dependent
 * chip to its head; the selected token's arc is highlighted in the theme
 * primary with its UD relation label at the curve midpoint, and root tokens
 * get a tick (labeled when selected). Tapping a chip swaps in its parses.
 *
 * Chip centers are measured in the arc band's coordinate space (physical
 * coordinates), so the geometry is direction-agnostic: RTL ribbons scroll and
 * draw without special-casing.
 */
@Composable
fun SentenceTokenRibbon(
    tokens: List<TokenAnalysis>,
    arcs: List<DependencyArc>,
    selectedIndex: Int,
    language: Language,
    sentenceText: String,
    onSelectToken: (Int) -> Unit,
    modifier: Modifier = Modifier,
) {
    if (tokens.isEmpty()) return
    val direction = BiDiFormatting.layoutDirectionFor(language, sentenceText)
    val fontFamily = ScriptTypography.fontFamilyFor(language)
    val showArcs = arcs.isNotEmpty()
    val selectedArc = arcs.getOrNull(selectedIndex)

    // Measured chip centers (x, in arc-band coordinates) keyed by token index.
    val bandCoordinates = remember { mutableStateOf<LayoutCoordinates?>(null) }
    val centers = remember { mutableStateMapOf<Int, Float>() }

    CompositionLocalProvider(LocalLayoutDirection provides direction) {
        Column(modifier) {
            if (showArcs) {
                DependencyArcBand(
                    arcs = arcs,
                    selectedIndex = selectedIndex,
                    centers = centers,
                    modifier = Modifier
                        .fillMaxWidth()
                        .height(ArcBandHeight)
                        .onGloballyPositioned { bandCoordinates.value = it },
                )
            }
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .horizontalScroll(rememberScrollState())
                    .padding(top = if (showArcs) 0.dp else 2.dp, bottom = 2.dp),
                horizontalArrangement = Arrangement.spacedBy(6.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                tokens.forEachIndexed { idx, tok ->
                    val isSelected = idx == selectedIndex
                    val isHeadOfSelected =
                        selectedArc != null && !selectedArc.isRoot && selectedArc.headIndex == idx
                    Surface(
                        modifier = Modifier.onGloballyPositioned { coords ->
                            val band = bandCoordinates.value ?: return@onGloballyPositioned
                            val x = band.localPositionOf(coords, Offset.Zero).x + coords.size.width / 2f
                            val prev = centers[idx]
                            if (prev == null || abs(prev - x) >= 0.5f) {
                                centers[idx] = x
                            }
                        },
                        onClick = { onSelectToken(idx) },
                        shape = RoundedCornerShape(8.dp),
                        color = if (isSelected) {
                            MaterialTheme.colorScheme.primary
                        } else {
                            MaterialTheme.colorScheme.surfaceVariant.copy(alpha = 0.7f)
                        },
                        border = when {
                            isSelected -> null
                            isHeadOfSelected -> BorderStroke(
                                1.5.dp,
                                MaterialTheme.colorScheme.primary,
                            )
                            else -> BorderStroke(
                                0.5.dp,
                                MaterialTheme.colorScheme.outline.copy(alpha = 0.4f),
                            )
                        },
                    ) {
                        Text(
                            text = BiDiFormatting.isolate(tok.surface),
                            fontFamily = fontFamily,
                            fontSize = 14.sp,
                            fontWeight = if (isSelected) FontWeight.Bold else FontWeight.Medium,
                            color = if (isSelected) {
                                MaterialTheme.colorScheme.onPrimary
                            } else {
                                MaterialTheme.colorScheme.onSurface
                            },
                            modifier = Modifier.padding(horizontal = 10.dp, vertical = 5.dp),
                        )
                    }
                }
            }
            if (showArcs) {
                CompositionLocalProvider(LocalLayoutDirection provides LayoutDirection.Ltr) {
                    Text(
                        text = ARC_CAUTION,
                        style = MaterialTheme.typography.labelSmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                        modifier = Modifier.padding(top = 2.dp),
                    )
                }
            }
        }
    }
}

/** Shown under every arc band (`SPEC.md §8.4`). */
internal const val ARC_CAUTION =
    "Sentence links are automatic and can be wrong. Check them before citing."

/** Reserved vertical space for the dependency arc band (`SPEC.md §8.4`). */
private val ArcBandHeight = 52.dp

/**
 * The arc band: a static `Canvas` above the chip row that draws every
 * dependency edge using the measured chip centers. The canvas does not scroll
 * with the row — `onGloballyPositioned` on the chips keeps [centers] current
 * as the row scrolls, so the drawn arcs follow.
 */
@Composable
private fun DependencyArcBand(
    arcs: List<DependencyArc>,
    selectedIndex: Int,
    centers: SnapshotStateMap<Int, Float>,
    modifier: Modifier = Modifier,
) {
    val textMeasurer = rememberTextMeasurer()
    val colorScheme = MaterialTheme.colorScheme
    val baseColor = colorScheme.outline.copy(alpha = 0.4f)
    val selectedColor = colorScheme.primary
    val labelStyle = TextStyle(
        fontFamily = FontFamily.Monospace,
        fontSize = 10.sp,
        fontWeight = FontWeight.Medium,
        color = colorScheme.onPrimary,
    )

    Canvas(
        modifier = modifier.clipToBounds(),
    ) {
        val bandHeight = size.height
        val baseline = bandHeight - 1f
        val measured = centers.toMap()
        if (measured.isEmpty()) return@Canvas

        for (arc in arcs) {
            val xd = measured[arc.dependentIndex] ?: continue
            val isSel = arc.dependentIndex == selectedIndex

            if (arc.isRoot) {
                val tickTop = baseline - 10.dp.toPx()
                drawPath(
                    Path().apply {
                        moveTo(xd, baseline)
                        lineTo(xd, tickTop)
                    },
                    if (isSel) selectedColor else baseColor,
                    style = Stroke(width = if (isSel) 2.dp.toPx() else 1.2.dp.toPx()),
                )
                if (isSel) {
                    drawArcLabel(
                        textMeasurer, labelStyle, selectedColor, "root",
                        xd, tickTop - 4.dp.toPx(),
                    )
                }
                continue
            }

            val xh = measured[arc.headIndex] ?: continue
            val dx = xh - xd
            val control = minOf(bandHeight * 0.92f, 16.dp.toPx() + 0.55f * abs(dx))
            val midX = (xd + xh) / 2f
            val midY = baseline - control / 2f
            drawPath(
                Path().apply {
                    moveTo(xd, baseline)
                    quadraticBezierTo(midX, baseline - control, xh, baseline)
                },
                if (isSel) selectedColor else baseColor,
                style = Stroke(width = if (isSel) 2.dp.toPx() else 1.2.dp.toPx()),
            )
            if (isSel) {
                // Quadratic Bézier point at t = 0.5: 0.25·P0 + 0.5·C + 0.25·P2.
                val labelX = 0.25f * xd + 0.5f * midX + 0.25f * xh
                drawArcLabel(textMeasurer, labelStyle, selectedColor, arc.label, labelX, midY)
            }
        }
    }
}

/**
 * Draws a relation label centered at (x, y) on a filled pill for legibility
 * over the arc strokes.
 */
private fun DrawScope.drawArcLabel(
    textMeasurer: TextMeasurer,
    style: TextStyle,
    pillColor: Color,
    text: String,
    x: Float,
    y: Float,
) {
    val layout = textMeasurer.measure(text, style)
    val padH = 4.dp.toPx()
    val padV = 2.dp.toPx()
    val w = layout.size.width + 2 * padH
    val h = layout.size.height + 2 * padV
    drawRoundRect(
        color = pillColor,
        topLeft = Offset(x - w / 2f, y - h / 2f),
        size = Size(w, h),
        cornerRadius = CornerRadius(h / 2f),
    )
    drawText(layout, topLeft = Offset(x - w / 2f + padH, y - h / 2f + padV))
}
