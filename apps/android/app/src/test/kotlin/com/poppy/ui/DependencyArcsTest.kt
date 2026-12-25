package com.poppy.ui

import com.poppy.bridge.generated.CandidateParse
import com.poppy.bridge.generated.Evidence
import com.poppy.bridge.generated.Language
import com.poppy.bridge.generated.LanguageScore
import com.poppy.bridge.generated.PartOfSpeech
import com.poppy.bridge.generated.SentenceAnalysisResponse
import com.poppy.bridge.generated.SentenceSplit
import com.poppy.bridge.generated.Script
import com.poppy.bridge.generated.TokenAnalysis
import com.poppy.bridge.generated.Vocalization
import com.poppy.bridge.generated.TokenSyntax
import com.poppy.bridge.generated.TextSpan
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * Unit tests for the pure arc builder (`SPEC.md §8.4`).
 *
 * Fixtures mirror the macOS suite (`apps/macos/Tests/DependencyArcsTests.swift`)
 * 1:1; both encode the engine contract from `crates/morph-core`: `head` is a
 * 0-based index within the token's own sentence, root points at itself.
 */
class DependencyArcsTest {

    private fun token(index: Int, start: Int, syntax: TokenSyntax? = null): TokenAnalysis =
        TokenAnalysis(
            index = index.toUInt(),
            surface = "t$index",
            normalizedSurface = "t$index",
            span = TextSpan(
                byteStart = start.toUInt(),
                byteEnd = (start + 1).toUInt(),
                utf16Start = start.toUInt(),
                utf16End = (start + 1).toUInt(),
            ),
            detectedScript = Script.LATIN,
            parses = emptyList(),
            syntax = syntax,
            vocalization = null,
        )

    private fun syntax(head: Int, relation: String = "dep"): TokenSyntax =
        TokenSyntax(head.toUInt(), relation, PartOfSpeech.UNKNOWN, 1f)

    private fun sentence(start: Int, end: Int): SentenceSplit =
        SentenceSplit(
            text = "s",
            span = TextSpan(
                byteStart = start.toUInt(),
                byteEnd = end.toUInt(),
                utf16Start = start.toUInt(),
                utf16End = end.toUInt(),
            ),
        )

    /**
     * Pinned golden case `de-sent-01`: "Ich hatte Gelegenheit eines seiner
     * Seminare zu besuchen" — 8 tokens, one sentence, heads (0-based,
     * per-sentence) 1,1,1,1,7,7,7,2. The root (hatte, position 1) points at
     * itself but carries a non-"root" label in the pinned parse — the UI must
     * treat it as root structurally.
     */
    @Test
    fun goldenSentenceArcs() {
        val heads = intArrayOf(1, 1, 1, 1, 7, 7, 7, 2)
        val relations = arrayOf("nsubj", "xcomp", "obj", "conj", "obj", "nsubj", "advmod", "acl")
        val tokens = (0 until 8).map { i -> token(i, i, syntax(heads[i], relations[i])) }

        val arcs = DependencyArcs.build(tokens, listOf(sentence(0, 8)))

        assertEquals(8, arcs.size)
        arcs.forEachIndexed { i, arc ->
            assertEquals(i, arc.dependentIndex)
            assertEquals(heads[i], arc.headIndex)
            assertEquals(relations[i], arc.label)
        }
        val root = arcs[1]
        assertTrue("root token must flag isRoot despite non-'root' label", root.isRoot)
        assertEquals(1, root.headIndex)
        assertEquals(1, arcs.count { it.isRoot })
    }

    /**
     * Two sentences: heads in the second sentence are per-sentence positions
     * and must resolve to global indices 4+head.
     * "Der Mann ist groß. Die Frau ist klein."
     */
    @Test
    fun multiSentenceHeadMapping() {
        // Token starts: sentence 1 at 0,4,8,12 (span [0,18)); sentence 2 at
        // 18,22,26,30 (span [18,36)).
        val starts = intArrayOf(0, 4, 8, 12, 18, 22, 26, 30)
        val tokens = starts.mapIndexed { i, s -> token(i, s, syntax(1)) }

        val arcs = DependencyArcs.build(tokens, listOf(sentence(0, 18), sentence(18, 36)))

        assertEquals(8, arcs.size)
        assertEquals(1, arcs[0].headIndex)
        assertEquals(1, arcs[3].headIndex)
        // Second sentence: sentence position 1 -> global index 5.
        assertEquals(5, arcs[4].headIndex)
        assertEquals(5, arcs[7].headIndex)
        assertTrue(arcs[1].isRoot)
        assertTrue(arcs[5].isRoot)
    }

    /** Single-token sentence: the engine attaches no syntax; no arcs. */
    @Test
    fun singleTokenSentenceHasNoArcs() {
        val tokens = listOf(token(0, 0))
        val arcs = DependencyArcs.build(tokens, listOf(sentence(0, 5)))
        assertTrue(arcs.isEmpty())
    }

    /** A token without syntax contributes no arc; the rest are intact. */
    @Test
    fun tokenWithoutSyntaxSkipped() {
        // Token 0 is the root (head == itself); token 1 has no syntax.
        val tokens = listOf(token(0, 0, syntax(0)), token(1, 4, null))
        val arcs = DependencyArcs.build(tokens, listOf(sentence(0, 8)))
        assertEquals(1, arcs.size)
        assertEquals(0, arcs[0].dependentIndex)
        assertEquals(0, arcs[0].headIndex)
        assertTrue(arcs[0].isRoot)
    }

    /** Defensive: an out-of-range head is skipped, the rest intact. */
    @Test
    fun outOfRangeHeadSkipped() {
        val tokens = listOf(token(0, 0, syntax(7)), token(1, 4, syntax(1, "root")))
        val arcs = DependencyArcs.build(tokens, listOf(sentence(0, 8)))
        assertEquals(1, arcs.size)
        assertEquals(1, arcs[0].dependentIndex)
        assertTrue(arcs[0].isRoot)
    }

    /** Empty inputs: no arcs, no crash. */
    @Test
    fun emptyInputs() {
        assertTrue(DependencyArcs.build(emptyList(), emptyList()).isEmpty())
        assertTrue(DependencyArcs.build(listOf(token(0, 0, syntax(0))), emptyList()).isEmpty())
    }

    @Test
    fun preselectedTokenIndexMatchesSurfaceOrNormalized() {
        val tokens = listOf(
            token(0, 0).let { it.copy(surface = "Der", normalizedSurface = "der") },
            token(1, 4).let { it.copy(surface = "Mann", normalizedSurface = "mann") },
            token(2, 9).let { it.copy(surface = "ist", normalizedSurface = "ist") },
        )
        assertEquals(2, DependencyArcs.preselectedTokenIndex(tokens, "ist"))
        assertEquals(0, DependencyArcs.preselectedTokenIndex(tokens, "der"))
        assertEquals(0, DependencyArcs.preselectedTokenIndex(tokens, "unbekannt"))
        assertEquals(0, DependencyArcs.preselectedTokenIndex(emptyList(), "x"))
    }

    private fun parse(rank: Int, lemma: String): CandidateParse =
        CandidateParse(
            rank = rank.toUByte(),
            language = Language.DE,
            score = 0.9f,
            lemma = lemma,
            lemmaUnvocalized = null,
            pos = PartOfSpeech.VERB,
            gloss = "gloss of $lemma",
            root = null,
            pattern = null,
            morphemes = emptyList(),
            unimorphTags = emptyList(),
            notes = null,
            etymology = null,
            literaryExamples = emptyList(),
            evidence = Evidence.ATTESTED,
            sources = emptyList(),
            vocalized = null,
            translit = null,
        )

    @Test
    fun responseForTokenSwapsParsesAndKeepsSentenceMetadata() {
        val candidates = listOf(LanguageScore(Language.DE, 0.9f))
        val tokens = listOf(
            token(0, 0).let { it.copy(surface = "Der") },
            token(1, 4).let { it.copy(surface = "Mann", normalizedSurface = "mann") },
        )
        val sentence = SentenceAnalysisResponse(
            text = "Der Mann",
            detectedScript = Script.LATIN,
            dominantLanguage = Language.DE,
            languageCandidates = candidates,
            sentences = listOf(sentence(0, 8)),
            tokens = tokens,
            elapsedUs = 42u,
        )

        // The swap keeps the original single-word lookup's latency
        // (`baseElapsedUs`), not the sentence call's — mirrors macOS.
        val response = DependencyArcs.responseForToken(sentence, tokens[1], baseElapsedUs = 7u)

        assertEquals("Mann", response.querySurface)
        assertEquals("mann", response.normalizedSurface)
        assertEquals(tokens[1].parses, response.parses)
        assertEquals(candidates, response.languageCandidates)
        assertEquals(7UL, response.elapsedUs)
    }

    @Test
    fun selectTokenSwapsResponseAndResetsParseSelection() {
        val tokens = listOf(
            token(0, 0).let { it.copy(surface = "Der", parses = listOf(parse(1, "der"))) },
            token(1, 4).let {
                it.copy(surface = "Mann", normalizedSurface = "mann", parses = listOf(parse(1, "Mann")))
            },
            token(2, 9).let { it.copy(surface = "ist", parses = listOf(parse(1, "sein"))) },
        )
        val sentences = listOf(sentence(0, 12))
        val sentence = SentenceAnalysisResponse(
            text = "Der Mann ist",
            detectedScript = Script.LATIN,
            dominantLanguage = Language.DE,
            languageCandidates = listOf(LanguageScore(Language.DE, 0.9f)),
            sentences = sentences,
            tokens = tokens,
            elapsedUs = 42u,
        )
        val base = ReadingState.Loaded(
            response = DependencyArcs.responseForToken(sentence, tokens[2], baseElapsedUs = 42u),
            selectedParseIndex = 3,
            sentence = sentence,
            arcs = DependencyArcs.build(tokens, sentences),
            selectedTokenIndex = 2,
        )
        assertEquals("ist", base.response.querySurface)

        val next = base.selectToken(1)

        assertEquals("Mann", next.response.querySurface)
        assertEquals("mann", next.response.normalizedSurface)
        assertEquals(listOf(parse(1, "Mann")), next.response.parses)
        assertEquals(1, next.selectedTokenIndex)
        assertEquals(0, next.selectedParseIndex)
        assertEquals(sentence, next.sentence)
        assertEquals(base.arcs, next.arcs)
        // The original single-word lookup's latency survives the token swap.
        assertEquals(42UL, next.response.elapsedUs)
    }

    @Test
    fun selectTokenIsNoOpWithoutSentence() {
        val base = ReadingState.Loaded(
            response = DependencyArcs.responseForToken(
                SentenceAnalysisResponse(
                    text = "x",
                    detectedScript = Script.LATIN,
                    dominantLanguage = Language.DE,
                    languageCandidates = emptyList(),
                    sentences = emptyList(),
                    tokens = listOf(token(0, 0)),
                    elapsedUs = 1u,
                ),
                token(0, 0),
                baseElapsedUs = 1u,
            ),
        )
        assertEquals(base, base.selectToken(0))
    }

    @Test
    fun cautionSaysLinksAreAutomaticAndFallible() {
        assertTrue(LINK_CAUTION.contains("automatic"))
        assertTrue(LINK_CAUTION.contains("can be wrong"))
    }

    @Test
    fun arabicWordsAreShownWithTheirVowels() {
        val plain = token(0, 0)
        val vowelled = plain.copy(vocalization = Vocalization("أَحَدٌ", 0.6f, uncertain = true))
        assertEquals("t0", written(plain))
        assertEquals("أَحَدٌ", written(vowelled))
        assertTrue(hasUncertainVowels(vowelled) && !hasUncertainVowels(plain))
    }

    @Test
    fun clauseLinesKeepReadingOrder() {
        fun phrase(at: UInt, clause: UInt, caption: String, depth: UInt) = com.poppy.bridge.generated.Phrase(
            at, at, com.poppy.bridge.generated.PhraseRole.SUBJECT, "Subject", clause, caption, depth,
        )
        // "Der Lehrer, den ... lieben, liest": the inner clause splits the main one.
        val lines = clauseLines(
            listOf(
                phrase(0u, 6u, "Main clause", 0u),
                phrase(2u, 5u, "Describes Lehrer", 1u),
                phrase(5u, 5u, "Describes Lehrer", 1u),
                phrase(6u, 6u, "Main clause", 0u),
            ),
        )
        assertEquals(listOf("Main clause", "Describes Lehrer", "Main clause, continued"), lines.map { it.caption })
        assertEquals(listOf(1, 2, 1), lines.map { it.phrases.size })
    }

    @Test
    fun linksOfTheCurrentWord() {
        // 0 -> 1 -> 2 (root), 3 -> 2; word 1 is current.
        val arcs = listOf(0 to 1, 1 to 2, 2 to 2, 3 to 2).map { (from, to) -> DependencyArc(from, to, "x", from == to) }
        assertEquals(
            listOf(WordLink.DEPENDENT, null, WordLink.HEAD, null),
            (0..3).map { linkOf(it, 1, arcs) },
        )
    }

    @Test
    fun grammarTermsKeepTheirText() {
        val label = "Object (\u2068مفعول به\u2069) of \u2068نَعْبُدُ\u2069"
        val styled = grammarText(label, com.poppy.bridge.generated.Language.AR)
        assertEquals(label, styled.text)
        assertEquals(ScriptTypography.grammarTerms, styled.spanStyles[0].item.fontFamily)
        assertEquals(2, styled.spanStyles.size)
    }
}
