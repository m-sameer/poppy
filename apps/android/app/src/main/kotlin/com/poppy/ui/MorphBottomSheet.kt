package com.poppy.ui

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.BottomSheetDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.poppy.bridge.generated.AnalysisResponse
import com.poppy.bridge.generated.CandidateParse
import com.poppy.bridge.generated.Evidence
import com.poppy.bridge.generated.SentenceAnalysisResponse
import java.util.Locale

/**
 * UI state driving [MorphBottomSheet] and the companion test-lookup view.
 */
sealed interface MorphLookupUiState {
    data class Loading(val surface: String) : MorphLookupUiState
    data class Loaded(
        val response: AnalysisResponse,
        val selectedParseIndex: Int = 0,
        val sentence: SentenceAnalysisResponse? = null,
        val arcs: List<DependencyArc> = emptyList(),
        val selectedTokenIndex: Int = 0,
        val sentenceError: String? = null,
    ) : MorphLookupUiState
    data class Error(
        val title: String,
        val detail: String,
    ) : MorphLookupUiState
}

/**
 * Swaps a loaded state to the parses of the ribbon token at [index]
 * (`SPEC.md §8.4`), resetting the ranked-parse selection. Pure state
 * transformation so the selection logic is unit-testable; a no-op when no
 * sentence is attached or the index is out of range.
 */
fun MorphLookupUiState.Loaded.selectToken(index: Int): MorphLookupUiState.Loaded {
    val sent = sentence ?: return this
    val token = sent.tokens.getOrNull(index) ?: return this
    return copy(
        response = DependencyArcs.responseForToken(sent, token, response.elapsedUs),
        selectedParseIndex = 0,
        selectedTokenIndex = index,
    )
}

/**
 * Jetpack Compose `ModalBottomSheet` displaying ranked morphological parses,
 * BiDi-isolated morpheme chips, lemma/gloss, and UniMorph 4.0 tags (`SPEC.md §8.2`, `§8.3`).
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun MorphBottomSheet(
    state: MorphLookupUiState,
    onSelectParse: (Int) -> Unit,
    onDismiss: () -> Unit,
    onSelectToken: (Int) -> Unit = {},
    showUniMorphTags: Boolean = true,
    showLatency: Boolean = true,
) {
    // Phase 5.1: keep the partially-expanded (peek/half) anchor so the sheet
    // has native peek <-> expanded states instead of only expanded <-> hidden.
    // Drag/fling velocity handling (1:1 finger tracking, velocity-aware snap)
    // is provided by Material3's anchored-draggable sheet; predictive back
    // (Android 14+) is automatic with Material3 >= 1.3 once
    // android:enableOnBackInvokedCallback is set in the manifest.
    val sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = false)

    ModalBottomSheet(
        onDismissRequest = onDismiss,
        sheetState = sheetState,
        containerColor = MaterialTheme.colorScheme.surface,
        contentColor = MaterialTheme.colorScheme.onSurface,
        scrimColor = MaterialTheme.colorScheme.scrim,
        dragHandle = { BottomSheetDefaults.DragHandle(modifier = Modifier.padding(top = 4.dp)) },
    ) {
        MorphAnalysisContent(
            state = state,
            onSelectParse = onSelectParse,
            onSelectToken = onSelectToken,
            scrollable = true,
            showUniMorphTags = showUniMorphTags,
            showLatency = showLatency,
            modifier = Modifier
                .fillMaxWidth()
                .navigationBarsPadding()
                .padding(horizontal = 20.dp)
                .padding(bottom = 24.dp),
        )
    }
}

/**
 * Reusable analysis body rendered inside [MorphBottomSheet] or [com.poppy.MainActivity].
 *
 * Set [scrollable] to `false` when embedding inside an already vertically scrollable container
 * (such as [com.poppy.MainActivity]) to avoid Jetpack Compose infinite-height scroll crashes.
 */
@Composable
fun MorphAnalysisContent(
    state: MorphLookupUiState,
    onSelectParse: (Int) -> Unit,
    onSelectToken: (Int) -> Unit = {},
    modifier: Modifier = Modifier,
    scrollable: Boolean = true,
    showUniMorphTags: Boolean = true,
    showLatency: Boolean = true,
) {
    // Phase 5.1 nested scrolling: ModalBottomSheet's internal nested-scroll
    // connection sits on the sheet container above this content, so the
    // inner verticalScroll dispatches unconsumed deltas to it automatically:
    // an upward swipe expands the sheet before scrolling content, and a
    // downward swipe from the top of the list collapses the sheet — in one
    // continuous gesture. (SheetState.nestedScrollConnection is internal in
    // Material3 1.3.1, verified against the AAR; no manual wiring needed.)
    val columnModifier = if (scrollable) {
        modifier.verticalScroll(rememberScrollState())
    } else {
        modifier
    }

    Column(
        modifier = columnModifier,
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        when (state) {
            is MorphLookupUiState.Loading -> {
                Row(
                    modifier = Modifier.padding(vertical = 16.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    CircularProgressIndicator(
                        modifier = Modifier.size(20.dp),
                        strokeWidth = 2.dp,
                    )
                    Spacer(modifier = Modifier.width(12.dp))
                    Text(
                        text = "Analyzing ${BiDiFormatting.isolate(state.surface)}…",
                        style = MaterialTheme.typography.bodyMedium,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
            }

            is MorphLookupUiState.Error -> {
                Text(
                    text = state.title,
                    style = MaterialTheme.typography.titleMedium,
                    color = MaterialTheme.colorScheme.error,
                    fontWeight = FontWeight.SemiBold,
                )
                Text(
                    text = state.detail,
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }

            is MorphLookupUiState.Loaded -> {
                LoadedAnalysisBody(
                    response = state.response,
                    selectedParseIndex = state.selectedParseIndex,
                    onSelectParse = onSelectParse,
                    sentence = state.sentence,
                    arcs = state.arcs,
                    selectedTokenIndex = state.selectedTokenIndex,
                    sentenceError = state.sentenceError,
                    onSelectToken = onSelectToken,
                    showUniMorphTags = showUniMorphTags,
                    showLatency = showLatency,
                )
            }
        }
    }
}

@Composable
private fun LoadedAnalysisBody(
    response: AnalysisResponse,
    selectedParseIndex: Int,
    onSelectParse: (Int) -> Unit,
    sentence: SentenceAnalysisResponse? = null,
    arcs: List<DependencyArc> = emptyList(),
    selectedTokenIndex: Int = 0,
    sentenceError: String? = null,
    onSelectToken: (Int) -> Unit = {},
    showUniMorphTags: Boolean,
    showLatency: Boolean,
) {
    val parses = response.parses
    val safeIndex = if (parses.isEmpty()) 0 else selectedParseIndex.coerceIn(0, parses.lastIndex)
    val active: CandidateParse? = parses.getOrNull(safeIndex)
    val headerLang = active?.language ?: response.languageCandidates.firstOrNull()?.language

    // Header bar: surface word, language badge, latency
    Row(
        modifier = Modifier.fillMaxWidth(),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(
            text = BiDiFormatting.isolate(response.querySurface),
            fontFamily = headerLang?.let { ScriptTypography.fontFamilyFor(it) } ?: FontFamily.Default,
            fontSize = 20.sp,
            fontWeight = FontWeight.Bold,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
            modifier = Modifier.weight(1f, fill = false),
        )

        if (headerLang != null) {
            Spacer(modifier = Modifier.width(8.dp))
            Surface(
                shape = RoundedCornerShape(50),
                color = MaterialTheme.colorScheme.primaryContainer,
            ) {
                Text(
                    text = BiDiFormatting.languageBadgeCode(headerLang),
                    color = MaterialTheme.colorScheme.onPrimaryContainer,
                    fontSize = 11.sp,
                    fontWeight = FontWeight.Bold,
                    modifier = Modifier.padding(horizontal = 8.dp, vertical = 2.dp),
                )
            }
        }

        Spacer(modifier = Modifier.weight(1f))

        if (showLatency) {
            Text(
                text = BiDiFormatting.formatLatency(response.elapsedUs),
                fontFamily = FontFamily.Monospace,
                fontSize = 11.sp,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
    }

    HorizontalDivider(color = MaterialTheme.colorScheme.outline.copy(alpha = 0.4f))

    // Sentence ribbon with dependency arcs (`SPEC.md §8.4`): attached for
    // multi-word selections; tapping a word swaps in its parses.
    sentence?.let { sent ->
        val ribbonLang = sent.dominantLanguage ?: sent.languageCandidates.firstOrNull()?.language
        if (ribbonLang != null && sent.tokens.isNotEmpty()) {
            SentenceTokenRibbon(
                tokens = sent.tokens,
                arcs = arcs,
                selectedIndex = selectedTokenIndex,
                language = ribbonLang,
                sentenceText = sent.text,
                onSelectToken = onSelectToken,
            )
        }
    }

    if (sentenceError != null) {
        Text(
            text = sentenceError,
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
    }

    if (active == null) {
        Text(
            text = "No morphological parses found",
            style = MaterialTheme.typography.titleMedium,
            fontWeight = FontWeight.SemiBold,
        )
        Text(
            text = "Normalized token: ${BiDiFormatting.isolate(response.normalizedSurface)}",
            style = MaterialTheme.typography.bodyMedium,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        return
    }

    // Ranked parse switcher when multiple candidates exist
    if (parses.size > 1) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .horizontalScroll(rememberScrollState()),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            parses.forEachIndexed { index, parse ->
                val isSelected = index == safeIndex
                Surface(
                    onClick = { onSelectParse(index) },
                    shape = RoundedCornerShape(8.dp),
                    color = if (isSelected) {
                        MaterialTheme.colorScheme.primary
                    } else {
                        MaterialTheme.colorScheme.surfaceVariant
                    },
                ) {
                    Row(
                        modifier = Modifier.padding(horizontal = 10.dp, vertical = 6.dp),
                        horizontalArrangement = Arrangement.spacedBy(5.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Text(
                            text = "#${parse.rank}",
                            fontFamily = FontFamily.Monospace,
                            fontSize = 11.sp,
                            fontWeight = FontWeight.Bold,
                            color = if (isSelected) {
                                MaterialTheme.colorScheme.onPrimary
                            } else {
                                MaterialTheme.colorScheme.onSurfaceVariant
                            },
                        )
                        Text(
                            text = BiDiFormatting.isolate(parse.lemma),
                            fontSize = 13.sp,
                            fontWeight = if (isSelected) FontWeight.SemiBold else FontWeight.Normal,
                            color = if (isSelected) {
                                MaterialTheme.colorScheme.onPrimary
                            } else {
                                MaterialTheme.colorScheme.onSurface
                            },
                        )
                        Text(
                            text = BiDiFormatting.posShortName(parse.pos),
                            fontSize = 10.sp,
                            color = if (isSelected) {
                                MaterialTheme.colorScheme.onPrimary.copy(alpha = 0.85f)
                            } else {
                                MaterialTheme.colorScheme.onSurfaceVariant
                            },
                        )
                    }
                }
            }
        }
    }

    // Lemma + unvocalized form + POS + score + gloss
    Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            Text(
                text = BiDiFormatting.isolate(active.lemma),
                fontFamily = ScriptTypography.fontFamilyFor(active.language),
                fontSize = 20.sp,
                lineHeight = (20f * BiDiFormatting.lineHeightMultiplierFor(active.language, active.lemma)).sp,
                fontWeight = FontWeight.Bold,
            )

            val unvoc = active.lemmaUnvocalized
            if (!unvoc.isNullOrBlank() && unvoc != active.lemma) {
                Text(
                    text = "(${BiDiFormatting.isolate(unvoc)})",
                    fontFamily = ScriptTypography.fontFamilyFor(active.language),
                    fontSize = 14.sp,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }

            Surface(
                shape = RoundedCornerShape(6.dp),
                color = MaterialTheme.colorScheme.surfaceVariant,
            ) {
                Text(
                    text = BiDiFormatting.posShortName(active.pos),
                    fontFamily = FontFamily.Monospace,
                    fontSize = 11.sp,
                    fontWeight = FontWeight.SemiBold,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    modifier = Modifier.padding(horizontal = 6.dp, vertical = 2.dp),
                )
            }

            Spacer(modifier = Modifier.weight(1f))

            Text(
                text = String.format(Locale.US, "%.0f%%", active.score * 100f),
                fontFamily = FontFamily.Monospace,
                fontSize = 11.sp,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }

        if (active.gloss.isNotBlank()) {
            Text(
                text = active.gloss,
                style = MaterialTheme.typography.bodyLarge,
                color = MaterialTheme.colorScheme.onSurface,
            )
        }
    }

    // BiDi-isolated morpheme chip row (RTL for AR/FA/UR, LTR for DE/EN)
    MorphemeChipRow(
        morphemes = active.morphemes,
        language = active.language,
    )

    // UniMorph 4.0 feature tags
    if (showUniMorphTags && active.unimorphTags.isNotEmpty()) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .horizontalScroll(rememberScrollState()),
            horizontalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            active.unimorphTags.forEach { tag ->
                Surface(
                    shape = RoundedCornerShape(6.dp),
                    color = MaterialTheme.colorScheme.surfaceVariant,
                    border = BorderStroke(0.5.dp, MaterialTheme.colorScheme.outline.copy(alpha = 0.6f)),
                ) {
                    Text(
                        text = tag,
                        fontFamily = FontFamily.Monospace,
                        fontSize = 11.sp,
                        fontWeight = FontWeight.Medium,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                        modifier = Modifier.padding(horizontal = 7.dp, vertical = 3.dp),
                    )
                }
            }
        }
    }

    // Optional linguistic notes
    val notes = active.notes
    if (!notes.isNullOrBlank()) {
        Spacer(modifier = Modifier.height(2.dp))
        Text(
            text = notes,
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
    }

    readingLine(active)?.let { reading ->
        Text(
            text = reading,
            style = MaterialTheme.typography.bodyMedium,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
    }

    Text(
        text = evidenceLine(active),
        style = MaterialTheme.typography.labelSmall,
        color = MaterialTheme.colorScheme.onSurfaceVariant,
    )

    // Offline etymology card (schema 1.1.0)
    active.etymology?.let { etym ->
        EtymologyCard(etymology = etym)
    }

    // Offline literary example / couplet / idiom card (schema 1.1.0)
    active.literaryExamples.firstOrNull()?.let { ex ->
        LiteraryExampleCard(
            example = ex,
            language = active.language,
        )
    }
}

/** Plain-language support label plus source datasets (`SPEC.md §3.3`). */
internal fun evidenceLine(parse: CandidateParse): String {
    val label = when (parse.evidence) {
        Evidence.ATTESTED -> "Listed in the source"
        Evidence.DERIVED -> "Built by rule from a listed word"
        Evidence.CONJECTURED -> "Guess from the word’s parts"
    }
    return (listOf(label) + parse.sources).joinToString(" · ")
}

/** Vocalized form and romanization, isolated so mixed directions do not reorder. */
internal fun readingLine(parse: CandidateParse): String? =
    listOfNotNull(parse.vocalized, parse.translit)
        .takeIf { it.isNotEmpty() }
        ?.joinToString(" · ") { "\u2068$it\u2069" }
