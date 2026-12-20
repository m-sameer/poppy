package com.poppy.ui

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Card
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.poppy.bridge.generated.MorphemeType

/**
 * Beginner-friendly guide explaining how to use Poppy and how to read morphological
 * breakdowns without prior linguistics training.
 */
@Composable
fun QuickGuideContent(
    modifier: Modifier = Modifier,
) {
    val darkTheme = isSystemInDarkTheme()

    Column(
        modifier = modifier,
        verticalArrangement = Arrangement.spacedBy(16.dp),
    ) {
        // 1. How to use Poppy
        Card(modifier = Modifier.fillMaxWidth()) {
            Column(
                modifier = Modifier.padding(16.dp),
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                Text(
                    text = "How to Use Poppy",
                    style = MaterialTheme.typography.titleMedium,
                    fontWeight = FontWeight.Bold,
                )
                GuideStepRow(
                    number = "1",
                    text = "Highlight any word in Chrome, Notes, PDFs, or messaging apps.",
                )
                GuideStepRow(
                    number = "2",
                    text = "Tap \"Poppy\" in Android's text-selection bar (you may need to tap ⋮ first).",
                )
                GuideStepRow(
                    number = "3",
                    text = "Poppy opens a quick bottom sheet with the word's building blocks and meaning—100% offline.",
                )
                Text(
                    text = "Tip: You can adjust how soon the popup appears in the Settings tab.",
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
        }

        // 2. Color-coded word pieces
        Card(modifier = Modifier.fillMaxWidth()) {
            Column(
                modifier = Modifier.padding(16.dp),
                verticalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                Text(
                    text = "Reading the Color-Coded Word Pieces",
                    style = MaterialTheme.typography.titleMedium,
                    fontWeight = FontWeight.Bold,
                )
                Text(
                    text = "Long words are built like LEGO bricks. Poppy splits a word into its meaningful pieces (called morphemes) and color-codes what each piece does:",
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )

                LegendRow(
                    type = MorphemeType.PREFIX,
                    sampleSurface = "un- / و",
                    title = "Prefix / Attached Starter",
                    description = "Added to the front of a word to change meaning or join clauses (e.g., un- \"not\", Arabic ${BiDiFormatting.isolate("و")} \"and\").",
                    darkTheme = darkTheme,
                )
                LegendRow(
                    type = MorphemeType.STEM,
                    sampleSurface = "Arbeit",
                    title = "Stem (Core Word)",
                    description = "The main dictionary piece carrying the core meaning (e.g., ${BiDiFormatting.isolate("Arbeit")} \"work\", ${BiDiFormatting.isolate("کتاب")} \"book\").",
                    darkTheme = darkTheme,
                )
                LegendRow(
                    type = MorphemeType.LINKING_ELEMENT,
                    sampleSurface = "-s-",
                    title = "Linking Glue",
                    description = "A small connector letter between joined compound words (like German ${BiDiFormatting.isolate("-s-")} in Arbeitsvertrag).",
                    darkTheme = darkTheme,
                )
                LegendRow(
                    type = MorphemeType.ROOT,
                    sampleSurface = "√ ك-ت-ب",
                    title = "Root (Semitic: Arabic & Hebrew)",
                    description = "A 3-letter core idea woven through Arabic and Hebrew words (e.g., ${BiDiFormatting.isolate("ك-ت-ب")} / ${BiDiFormatting.isolate("כ-ת-ב")} relates to writing).",
                    darkTheme = darkTheme,
                )
                LegendRow(
                    type = MorphemeType.PATTERN,
                    sampleSurface = "فِعَال",
                    title = "Pattern / Template (Semitic)",
                    description = "The vowel mold or binyan combined with a Root to form a specific word—shown stacked right below the Root.",
                    darkTheme = darkTheme,
                )
                LegendRow(
                    type = MorphemeType.SUFFIX,
                    sampleSurface = "-ly / -ler / ها",
                    title = "Suffix / Ending",
                    description = "Added to the end for plural, tense, case, postpositions, or classifiers: e.g., English -ly, Turkic agglutinative chains (Turkish/Azerbaijani ${BiDiFormatting.isolate("-ler")}, ${BiDiFormatting.isolate("-imiz")}), Indic case endings and classifiers (Hindi ${BiDiFormatting.isolate("-ों")}, Bengali ${BiDiFormatting.isolate("-গুলো")}, Punjabi ${BiDiFormatting.isolate("-ਾਂ")}), Persian ${BiDiFormatting.isolate("ها")}, and Arabic ${BiDiFormatting.isolate("هم")}.",
                    darkTheme = darkTheme,
                )
            }
        }

        // 3. Plain-English glossary
        Card(modifier = Modifier.fillMaxWidth()) {
            Column(
                modifier = Modifier.padding(16.dp),
                verticalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                Text(
                    text = "Quick Glossary (No Linguistics Degree Needed)",
                    style = MaterialTheme.typography.titleMedium,
                    fontWeight = FontWeight.Bold,
                )

                GlossaryItem(
                    term = "Base Word (Lemma)",
                    explanation = "The dictionary form you would look up—for example, \"went\" maps to \"go\", and German \"aufgemacht\" maps to \"aufmachen\".",
                )
                HorizontalDivider(color = MaterialTheme.colorScheme.outline.copy(alpha = 0.25f))
                GlossaryItem(
                    term = "Ranked Parses (#1, #2, …)",
                    explanation = "Some words have more than one valid reading—especially unvocalized Arabic like ${BiDiFormatting.isolate("كتب")} (\"books\" or \"he wrote\"). Tap #1, #2, etc. to compare them.",
                )
                HorizontalDivider(color = MaterialTheme.colorScheme.outline.copy(alpha = 0.25f))
                GlossaryItem(
                    term = "Grammar Tags (UniMorph)",
                    explanation = "Short labels summarizing grammar: N (Noun), V (Verb), SG/PL (Singular/Plural), PST/PRS (Past/Present), GEN/DAT (Case). You can hide these in Settings if you prefer a simpler view.",
                )
                HorizontalDivider(color = MaterialTheme.colorScheme.outline.copy(alpha = 0.25f))
                GlossaryItem(
                    term = "Reading Direction",
                    explanation = "German, English, Turkish, Azerbaijani, Hindi, and Bengali flow left-to-right; Arabic, Persian, Urdu, Hebrew, and Sindhi flow right-to-left. Punjabi switches automatically: Gurmukhi flows left-to-right and Shahmukhi flows right-to-left.",
                )
            }
        }
    }
}

@Composable
private fun GuideStepRow(
    number: String,
    text: String,
) {
    Row(
        modifier = Modifier.fillMaxWidth(),
        horizontalArrangement = Arrangement.spacedBy(10.dp),
        verticalAlignment = Alignment.Top,
    ) {
        Surface(
            shape = RoundedCornerShape(50),
            color = MaterialTheme.colorScheme.primaryContainer,
        ) {
            Text(
                text = number,
                color = MaterialTheme.colorScheme.onPrimaryContainer,
                fontSize = 12.sp,
                fontWeight = FontWeight.Bold,
                modifier = Modifier.padding(horizontal = 8.dp, vertical = 2.dp),
            )
        }
        Text(
            text = text,
            style = MaterialTheme.typography.bodyMedium,
            color = MaterialTheme.colorScheme.onSurface,
        )
    }
}

@Composable
private fun LegendRow(
    type: MorphemeType,
    sampleSurface: String,
    title: String,
    description: String,
    darkTheme: Boolean,
) {
    val style = MorphemeChipPalette.styleFor(type, darkTheme)
    Row(
        modifier = Modifier.fillMaxWidth(),
        horizontalArrangement = Arrangement.spacedBy(12.dp),
        verticalAlignment = Alignment.Top,
    ) {
        Surface(
            shape = RoundedCornerShape(8.dp),
            color = style.background,
            border = BorderStroke(1.dp, style.border),
        ) {
            Text(
                text = BiDiFormatting.isolate(sampleSurface),
                color = style.foreground,
                fontSize = 12.sp,
                fontWeight = FontWeight.SemiBold,
                fontFamily = FontFamily.SansSerif,
                modifier = Modifier.padding(horizontal = 8.dp, vertical = 4.dp),
            )
        }
        Column(
            modifier = Modifier.weight(1f),
            verticalArrangement = Arrangement.spacedBy(2.dp),
        ) {
            Text(
                text = title,
                style = MaterialTheme.typography.titleSmall,
                fontWeight = FontWeight.SemiBold,
            )
            Text(
                text = description,
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
    }
}

@Composable
private fun GlossaryItem(
    term: String,
    explanation: String,
) {
    Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
        Text(
            text = term,
            style = MaterialTheme.typography.titleSmall,
            fontWeight = FontWeight.SemiBold,
        )
        Text(
            text = explanation,
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
    }
}
