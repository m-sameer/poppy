package com.poppy.ui

import com.poppy.bridge.generated.AnalysisResponse
import com.poppy.bridge.generated.CandidateParse
import com.poppy.bridge.generated.Evidence
import com.poppy.bridge.generated.Language
import com.poppy.bridge.generated.Morpheme
import com.poppy.bridge.generated.MorphemeType
import com.poppy.bridge.generated.Phrase
import com.poppy.bridge.generated.SentenceAnalysisResponse
import com.poppy.bridge.generated.TokenAnalysis
import com.poppy.bridge.generated.formLabel
import com.poppy.bridge.generated.wordClass

/** What the reading screen shows, in the popup and in the app (`SPEC.md §8.3`). */
sealed interface ReadingState {
    data object Empty : ReadingState

    data class Loading(val surface: String) : ReadingState

    data class Loaded(
        val response: AnalysisResponse,
        val selectedParseIndex: Int = 0,
        val sentence: SentenceAnalysisResponse? = null,
        val arcs: List<DependencyArc> = emptyList(),
        val selectedTokenIndex: Int = 0,
        val sentenceError: String? = null,
    ) : ReadingState

    data class Error(val title: String, val detail: String) : ReadingState
}

/** Shows the sentence word at [index]; unchanged without a sentence or for a bad index. */
fun ReadingState.Loaded.selectToken(index: Int): ReadingState.Loaded {
    val sent = sentence ?: return this
    val token = sent.tokens.getOrNull(index) ?: return this
    return copy(
        response = DependencyArcs.responseForToken(sent, token, response.elapsedUs),
        selectedParseIndex = 0,
        selectedTokenIndex = index,
    )
}

/** One line of the sentence outline. [arc] is null when the word has no link. */
data class OutlineRow(val tokenIndex: Int, val depth: Int, val arc: DependencyArc?)

/**
 * Orders a sentence as an indented outline: each word sits under the word it
 * belongs to (`SPEC.md §8.4`). Words without a usable link stay at the margin.
 */
fun sentenceOutline(tokenCount: Int, arcs: List<DependencyArc>): List<OutlineRow> {
    val byWord = arcs.associateBy { it.dependentIndex }
    val children = arcs.filter { !it.isRoot }.groupBy({ it.headIndex }, { it.dependentIndex })
    val rows = mutableListOf<OutlineRow>()
    val seen = mutableSetOf<Int>()

    fun visit(index: Int, depth: Int) {
        if (!seen.add(index)) return
        rows += OutlineRow(index, depth, byWord[index])
        children[index].orEmpty().sorted().forEach { visit(it, depth + 1) }
    }
    for (i in 0 until tokenCount) {
        val arc = byWord[i]
        if (arc == null || arc.isRoot) visit(i, 0)
    }
    // A loop of links has no top word; list what is left at the margin.
    for (i in 0 until tokenCount) visit(i, 0)
    return rows
}

/**
 * Phrases of one clause that stand next to each other. A clause that another one
 * interrupts takes up two lines.
 */
data class ClauseLine(val caption: String, val depth: Int, val phrases: List<Phrase>)

/** True of links under the engine's limit, in both languages it was measured on (`SPEC.md §10.6`). */
internal const val UNCERTAIN_LINK = "In testing, more than half of the links marked like this were wrong."

/** How many links are marked with `?`, or nothing when none is. */
internal fun doubtfulLinks(sentence: SentenceAnalysisResponse, arcs: List<DependencyArc>): String {
    val links = arcs.filterNot { it.isRoot }
    val doubtful = links.count { sentence.tokens[it.dependentIndex].syntax?.uncertain == true }
    return if (doubtful == 0) "" else " Uncertain links, marked with ?: $doubtful of ${links.size}."
}

/** The sentence as lines of phrases, in reading order (`SPEC.md §8.4`). */
fun clauseLines(phrases: List<Phrase>): List<ClauseLine> {
    val lines = mutableListOf<ClauseLine>()
    val seen = mutableSetOf<UInt>()
    var previous: UInt? = null
    for (phrase in phrases) {
        if (phrase.clause == previous) {
            val line = lines.removeAt(lines.lastIndex)
            lines += line.copy(phrases = line.phrases + phrase)
        } else {
            val caption = if (seen.add(phrase.clause)) phrase.clauseLabel else "${phrase.clauseLabel}, continued"
            lines += ClauseLine(caption, phrase.depth.toInt(), listOf(phrase))
        }
        previous = phrase.clause
    }
    return lines
}

/** A piece of the written word with its meaning. */
data class WordPart(val text: String, val gloss: String, val kind: Kind) {
    enum class Kind { CORE, AFFIX, LINK }
}

/**
 * The written pieces of a word. An Arabic root and pattern share the same
 * letters, so together they form one piece showing those letters.
 */
fun wordParts(parse: CandidateParse, written: String): List<WordPart> =
    MorphemeChipLayout.buildSlots(parse.morphemes).map { slot ->
        when (slot) {
            is MorphemeChipSlot.StackedRootPattern -> WordPart(
                text = BiDiFormatting.isolate(slot.root.lettersIn(written) ?: slot.root.surface),
                gloss = slot.root.gloss,
                kind = WordPart.Kind.CORE,
            )
            is MorphemeChipSlot.Single -> WordPart(
                text = MorphemeChipLayout.formattedSurface(slot.morpheme),
                gloss = slot.morpheme.gloss,
                kind = when (slot.morpheme.morphemeType) {
                    MorphemeType.STEM, MorphemeType.ROOT, MorphemeType.PATTERN -> WordPart.Kind.CORE
                    MorphemeType.LINKING_ELEMENT, MorphemeType.ZERO_MORPHEME -> WordPart.Kind.LINK
                    else -> WordPart.Kind.AFFIX
                },
            )
        }
    }

private fun Morpheme.lettersIn(written: String): String? {
    val range = span ?: return null
    val start = range.utf16Start.toInt()
    val end = range.utf16End.toInt()
    return if (start < end && end <= written.length) written.substring(start, end) else null
}

/**
 * The large word at the top of the card. Arabic shows the word as read, with
 * vowels; other languages show the dictionary form.
 */
fun headword(parse: CandidateParse): String = parse.vocalized ?: parse.lemma

/** The word as shown in its sentence: Arabic carries the vowels the engine chose there (`SPEC.md §4.5`). */
fun written(token: TokenAnalysis): String = token.vocalization?.text ?: token.surface

const val UNCERTAIN_VOWELS = "Vowels uncertain"

/** Shown under a vowelled sentence. */
const val VOWEL_CAUTION =
    "Vowels and case endings are chosen automatically and can be wrong, more often in modern texts. " +
        "Grey words are the doubtful ones."

fun hasUncertainVowels(token: TokenAnalysis): Boolean = token.vocalization?.uncertain ?: false

/** Dictionary form, when [headword] shows something else. */
fun dictionaryForm(parse: CandidateParse): String? =
    parse.lemma.takeIf { parse.language == Language.AR && it != headword(parse) }

/** Another reading of the same word; [detail] says how it differs. */
data class OtherReading(val index: Int, val parse: CandidateParse, val detail: String)

/**
 * The readings listed under the shown one. Readings that would look the same as one
 * already on screen are left out; same-looking words are told apart by their form.
 */
fun otherReadings(parses: List<CandidateParse>, shown: Int): List<OtherReading> {
    fun word(p: CandidateParse) = Triple(headword(p), p.gloss, p.pos)
    fun form(p: CandidateParse) = formLabel(p.language, p.pos, p.unimorphTags)
    val current = parses.getOrNull(shown) ?: return emptyList()
    val seen = mutableSetOf(word(current) to form(current))
    return parses.withIndex()
        .filter { (index, parse) -> index != shown && seen.add(word(parse) to form(parse)) }
        .let { rest ->
            val repeated = (rest.map { word(it.value) } + word(current)).groupingBy { it }.eachCount()
            rest.map { (index, parse) ->
                val unique = repeated[word(parse)] == 1
                OtherReading(index, parse, if (unique) wordClass(parse.pos) else form(parse))
            }
        }
}

/** Plain-language support label plus source datasets (`SPEC.md §3.3`). */
fun evidenceLine(parse: CandidateParse): String {
    val label = when (parse.evidence) {
        Evidence.ATTESTED -> "Listed in the source"
        Evidence.DERIVED -> "Built by rule from a listed word"
        Evidence.CONJECTURED -> "Guess from the word’s parts"
    }
    return (listOf(label) + parse.sources).joinToString(" · ")
}

/** Shown with every sentence outline that has links (`SPEC.md §8.4`). */
const val LINK_CAUTION =
    "Links are automatic and can be wrong. Check them before citing."
