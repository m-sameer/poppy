package com.poppy.ui

import com.poppy.bridge.generated.AnalysisResponse
import com.poppy.bridge.generated.SentenceAnalysisResponse
import com.poppy.bridge.generated.SentenceSplit
import com.poppy.bridge.generated.TokenAnalysis
import com.poppy.bridge.generated.TokenSyntax

/**
 * One drawable dependency edge in the sentence ribbon (`SPEC.md §8.4`).
 *
 * [dependentIndex] and [headIndex] are **global** token indices into the token
 * list. For root tokens [isRoot] is `true` and [headIndex] == [dependentIndex];
 * the UI keys off [isRoot] structurally, never off [label] (the model is not
 * required to emit the literal label "root").
 */
data class DependencyArc(
    val dependentIndex: Int,
    val headIndex: Int,
    val label: String,
    val isRoot: Boolean,
)

/**
 * Maps engine sentence analysis into drawable arcs (`SPEC.md §8.4`).
 *
 * `TokenSyntax.head` is a 0-based index **within the token's own sentence**
 * (root tokens point at themselves); this builder resolves it to a global
 * token index using the sentence spans, mirroring the engine's own token/sentence
 * overlap test (`morph-core` `attach_syntax`).
 *
 * Pure index arithmetic — zero morphological logic (`AGENTS.md §2`). Tokens
 * without [TokenSyntax] (non-syntax pack, single-token sentence, tokens beyond
 * the model length cap) simply produce no arc; a head index outside the
 * sentence is skipped defensively.
 */
object DependencyArcs {
    fun build(tokens: List<TokenAnalysis>, sentences: List<SentenceSplit>): List<DependencyArc> {
        val arcs = mutableListOf<DependencyArc>()
        for (sent in sentences) {
            val start = sent.span.utf16Start.toInt()
            val end = sent.span.utf16End.toInt()
            val idxs = tokens
                .mapIndexed { i, _ -> i }
                .filter { i ->
                    val t = tokens[i].span.utf16Start.toInt()
                    t >= start && t < end
                }
            if (idxs.size < 2) continue
            idxs.forEachIndexed { k, ti ->
                val syntax = tokens[ti].syntax ?: return@forEachIndexed
                val head = syntax.head.toInt()
                if (head !in idxs.indices) return@forEachIndexed
                arcs += DependencyArc(ti, idxs[head], syntax.relation, isRoot = head == k)
            }
        }
        return arcs
    }

    /**
     * Ribbon preselection: first token whose surface (or normalized surface)
     * equals the looked-up word, else the first token.
     */
    fun preselectedTokenIndex(tokens: List<TokenAnalysis>, surface: String): Int {
        if (tokens.isEmpty()) return 0
        return tokens.indexOfFirst { it.surface == surface || it.normalizedSurface == surface }
            .coerceAtLeast(0)
    }

    /**
     * Single-word [AnalysisResponse] for a ribbon token, mirroring the macOS
     * `selectToken` swap (same language candidates and the original
     * single-word lookup's [baseElapsedUs]).
     */
    fun responseForToken(
        sentence: SentenceAnalysisResponse,
        token: TokenAnalysis,
        baseElapsedUs: ULong,
    ): AnalysisResponse =
        AnalysisResponse(
            querySurface = token.surface,
            normalizedSurface = token.normalizedSurface,
            detectedScript = token.detectedScript,
            languageCandidates = sentence.languageCandidates,
            parses = token.parses,
            elapsedUs = baseElapsedUs,
        )
}
