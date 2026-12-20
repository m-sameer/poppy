package com.poppy.ui

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.poppy.bridge.generated.Language
import com.poppy.bridge.generated.Morpheme
import com.poppy.bridge.generated.MorphemeType

/**
 * BiDi-safe morpheme chip row supporting LTR (`de`, `en`) and RTL (`ar`, `fa`, `ur`) flow
 * plus stacked non-concatenative `Root` + `Pattern` pairs (`SPEC.md §8.3`, `AGENTS.md §6.2`).
 */
@Composable
fun MorphemeChipRow(
    morphemes: List<Morpheme>,
    language: Language,
    modifier: Modifier = Modifier,
) {
    val slots = MorphemeChipLayout.buildSlots(morphemes)
    val sampleSurface = morphemes.firstOrNull { it.surface.isNotEmpty() }?.surface
    val direction = BiDiFormatting.layoutDirectionFor(language, sampleSurface)
    val darkTheme = isSystemInDarkTheme()

    CompositionLocalProvider(LocalLayoutDirection provides direction) {
        Row(
            modifier = modifier
                .fillMaxWidth()
                .horizontalScroll(rememberScrollState())
                .padding(vertical = 4.dp),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            slots.forEach { slot ->
                when (slot) {
                    is MorphemeChipSlot.Single -> {
                        SingleMorphemeChip(
                            morpheme = slot.morpheme,
                            language = language,
                            darkTheme = darkTheme,
                        )
                    }
                    is MorphemeChipSlot.StackedRootPattern -> {
                        StackedRootPatternChip(
                            root = slot.root,
                            pattern = slot.pattern,
                            language = language,
                            darkTheme = darkTheme,
                        )
                    }
                }
            }
        }
    }
}

@Composable
private fun SingleMorphemeChip(
    morpheme: Morpheme,
    language: Language,
    darkTheme: Boolean,
) {
    val style = MorphemeChipPalette.styleFor(morpheme.morphemeType, darkTheme)
    val baseFontSizeSp = 16f
    val lineHeightSp = (baseFontSizeSp * BiDiFormatting.lineHeightMultiplierFor(language, morpheme.surface)).sp
    val fontFamily = ScriptTypography.fontFamilyFor(language)

    Surface(
        shape = RoundedCornerShape(10.dp),
        color = style.background,
        border = BorderStroke(1.dp, style.border),
        modifier = Modifier.semantics(mergeDescendants = true) {
            contentDescription = "${style.roleLabel}: ${morpheme.surface}, ${morpheme.gloss}"
        },
    ) {
        Column(
            modifier = Modifier.padding(horizontal = 10.dp, vertical = 6.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.spacedBy(2.dp),
        ) {
            Text(
                text = MorphemeChipLayout.formattedSurface(morpheme),
                color = style.foreground,
                fontFamily = fontFamily,
                fontSize = baseFontSizeSp.sp,
                lineHeight = lineHeightSp,
                fontWeight = FontWeight.SemiBold,
                maxLines = 1,
            )
            if (morpheme.gloss.isNotBlank()) {
                Text(
                    text = BiDiFormatting.isolate(morpheme.gloss),
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    fontSize = 11.sp,
                    fontWeight = FontWeight.Medium,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
    }
}

@Composable
private fun StackedRootPatternChip(
    root: Morpheme,
    pattern: Morpheme,
    language: Language,
    darkTheme: Boolean,
) {
    val rootStyle = MorphemeChipPalette.styleFor(MorphemeType.ROOT, darkTheme)
    val patternStyle = MorphemeChipPalette.styleFor(MorphemeType.PATTERN, darkTheme)
    val fontFamily = ScriptTypography.fontFamilyFor(language)
    val rootLineHeight = (15f * BiDiFormatting.lineHeightMultiplierFor(language, root.surface)).sp
    val patternLineHeight = (14f * BiDiFormatting.lineHeightMultiplierFor(language, pattern.surface)).sp

    Surface(
        shape = RoundedCornerShape(12.dp),
        color = MaterialTheme.colorScheme.surfaceVariant.copy(alpha = 0.55f),
        border = BorderStroke(1.dp, MaterialTheme.colorScheme.outline.copy(alpha = 0.5f)),
        modifier = Modifier.semantics(mergeDescendants = true) {
            contentDescription = "Root ${root.surface}, Pattern ${pattern.surface}, ${root.gloss}"
        },
    ) {
        Column(
            modifier = Modifier.padding(horizontal = 6.dp, vertical = 5.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.spacedBy(4.dp),
        ) {
            // Top badge: Consonantal Root
            Surface(
                shape = RoundedCornerShape(7.dp),
                color = rootStyle.background,
                border = BorderStroke(1.dp, rootStyle.border),
                modifier = Modifier.widthIn(min = 82.dp),
            ) {
                Text(
                    text = MorphemeChipLayout.formattedSurface(root),
                    color = rootStyle.foreground,
                    fontFamily = fontFamily,
                    fontSize = 15.sp,
                    lineHeight = rootLineHeight,
                    fontWeight = FontWeight.Bold,
                    maxLines = 1,
                    modifier = Modifier.padding(horizontal = 8.dp, vertical = 3.dp),
                )
            }

            // Bottom badge: Morphological Pattern / Wazn
            Surface(
                shape = RoundedCornerShape(7.dp),
                color = patternStyle.background,
                border = BorderStroke(1.dp, patternStyle.border),
                modifier = Modifier.widthIn(min = 82.dp),
            ) {
                Text(
                    text = MorphemeChipLayout.formattedSurface(pattern),
                    color = patternStyle.foreground,
                    fontFamily = fontFamily,
                    fontSize = 14.sp,
                    lineHeight = patternLineHeight,
                    fontWeight = FontWeight.SemiBold,
                    maxLines = 1,
                    modifier = Modifier.padding(horizontal = 8.dp, vertical = 3.dp),
                )
            }

            if (root.gloss.isNotBlank()) {
                Text(
                    text = BiDiFormatting.isolate(root.gloss),
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    fontSize = 11.sp,
                    fontWeight = FontWeight.Medium,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
    }
}
