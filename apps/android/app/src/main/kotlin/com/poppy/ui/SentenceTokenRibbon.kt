package com.poppy.ui

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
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
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.poppy.bridge.generated.Language
import com.poppy.bridge.generated.TokenAnalysis

/**
 * Interactive RTL/LTR word ribbon for sentence-level analysis.
 * Every token is wrapped in Unicode `FSI` (`U+2068`) … `PDI` (`U+2069`).
 */
@Composable
fun SentenceTokenRibbon(
    tokens: List<TokenAnalysis>,
    selectedIndex: Int,
    language: Language,
    sentenceText: String,
    onSelectToken: (Int) -> Unit,
    modifier: Modifier = Modifier,
) {
    if (tokens.isEmpty()) return
    val direction = BiDiFormatting.layoutDirectionFor(language, sentenceText)
    val fontFamily = ScriptTypography.fontFamilyFor(language)

    CompositionLocalProvider(LocalLayoutDirection provides direction) {
        Row(
            modifier = modifier
                .fillMaxWidth()
                .horizontalScroll(rememberScrollState())
                .padding(vertical = 2.dp),
            horizontalArrangement = Arrangement.spacedBy(6.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            tokens.forEachIndexed { idx, tok ->
                val isSelected = idx == selectedIndex
                Surface(
                    onClick = { onSelectToken(idx) },
                    shape = RoundedCornerShape(8.dp),
                    color = if (isSelected) {
                        MaterialTheme.colorScheme.primary
                    } else {
                        MaterialTheme.colorScheme.surfaceVariant.copy(alpha = 0.7f)
                    },
                    border = if (isSelected) {
                        null
                    } else {
                        BorderStroke(0.5.dp, MaterialTheme.colorScheme.outline.copy(alpha = 0.4f))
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
    }
}
