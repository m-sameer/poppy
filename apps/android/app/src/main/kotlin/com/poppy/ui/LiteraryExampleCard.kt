package com.poppy.ui

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.poppy.bridge.generated.ExampleKind
import com.poppy.bridge.generated.Language
import com.poppy.bridge.generated.LiteraryExample

/**
 * BiDi-isolated literary example / couplet / idiom / proverb card.
 */
@Composable
fun LiteraryExampleCard(
    example: LiteraryExample,
    language: Language,
    onAnalyzeWords: ((String) -> Unit)? = null,
    modifier: Modifier = Modifier,
) {
    val direction = BiDiFormatting.layoutDirectionFor(language, example.text)
    val lineHeightMult = BiDiFormatting.lineHeightMultiplierFor(language, example.text)
    val fontFamily = ScriptTypography.fontFamilyFor(language)
    val kindLabel = when (example.kind) {
        ExampleKind.COUPLET -> "COUPLET"
        ExampleKind.QUOTE -> "QUOTE"
        ExampleKind.IDIOM -> "IDIOM"
        ExampleKind.PROVERB -> "PROVERB"
        ExampleKind.USAGE -> "USAGE"
    }

    Surface(
        shape = RoundedCornerShape(10.dp),
        color = MaterialTheme.colorScheme.surfaceVariant.copy(alpha = 0.5f),
        border = BorderStroke(0.6.dp, MaterialTheme.colorScheme.outline.copy(alpha = 0.35f)),
        modifier = modifier.fillMaxWidth(),
    ) {
        Column(
            modifier = Modifier.padding(10.dp),
            verticalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Surface(
                    shape = RoundedCornerShape(50),
                    color = MaterialTheme.colorScheme.primaryContainer.copy(alpha = 0.7f),
                ) {
                    Text(
                        text = kindLabel,
                        fontSize = 10.sp,
                        fontWeight = FontWeight.Bold,
                        color = MaterialTheme.colorScheme.onPrimaryContainer,
                        modifier = Modifier.padding(horizontal = 7.dp, vertical = 2.dp),
                    )
                }
                if (onAnalyzeWords != null) {
                    TextButton(onClick = { onAnalyzeWords(example.text) }) {
                        Text(
                            text = "Analyze words →",
                            fontSize = 11.sp,
                            fontWeight = FontWeight.SemiBold,
                        )
                    }
                }
            }

            CompositionLocalProvider(LocalLayoutDirection provides direction) {
                Column(
                    modifier = Modifier.fillMaxWidth(),
                    verticalArrangement = Arrangement.spacedBy(2.dp),
                ) {
                    example.text.lines().forEach { line ->
                        if (line.isNotBlank()) {
                            Text(
                                text = BiDiFormatting.isolate(line),
                                fontFamily = fontFamily,
                                fontSize = 15.sp,
                                lineHeight = (15f * lineHeightMult).sp,
                                color = MaterialTheme.colorScheme.onSurface,
                                modifier = Modifier.fillMaxWidth(),
                            )
                        }
                    }
                }
            }

            example.translation?.takeIf { it.isNotBlank() }?.let { tr ->
                Text(
                    text = tr,
                    style = MaterialTheme.typography.bodySmall,
                    fontStyle = FontStyle.Italic,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }

            example.attribution?.takeIf { it.isNotBlank() }?.let { attr ->
                Text(
                    text = "— $attr",
                    fontSize = 11.sp,
                    color = MaterialTheme.colorScheme.onSurfaceVariant.copy(alpha = 0.85f),
                )
            }
        }
    }
}
