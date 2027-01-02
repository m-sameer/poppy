package com.poppy.services

import com.poppy.bridge.generated.CandidateParse
import com.poppy.bridge.generated.MorphemeType
import com.poppy.bridge.generated.PartOfSpeech
import com.poppy.bridge.generated.SentenceAnalysisResponse
import com.poppy.bridge.generated.TokenAnalysis
import com.poppy.bridge.generated.TokenSyntax
import com.poppy.bridge.generated.Vocalization
import com.poppy.ui.DependencyArc
import com.poppy.ui.DependencyArcs
import kotlin.math.abs
import kotlin.math.exp
import kotlin.math.ln
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt

data class ArabicPipelineOutput(
    val sentence: SentenceAnalysisResponse,
    val arcs: List<DependencyArc>,
    val dpResolutions: List<ArabertDpResolution>,
    val usedCamelBert: Boolean,
    val dpAppliedCount: Int,
)

/**
 * Unified Arabic neuro-symbolic pipeline integrating:
 * 1. Symboliser (`morph-core` CAMeL lattice φ-features + DP ambiguity candidates)
 * 2. `CAMeLBERT-Mix` Biaffine raw arc/relation logits
 * 3. `AraBERTv02` DP disambiguator log-odds (`arXiv:2610.02529`)
 * 4. Exact Chu–Liu/Edmonds Maximum Spanning Tree (MST) decoding
 *
 * Vowels and readings come from `morph-core` and are left alone.
 */
class ArabicNeuroSymbolicPipeline(
    private val camelBert: CamelBertSyntaxService,
    private val arabertDp: ArabertDpService,
) {
    fun run(
        sentence: SentenceAnalysisResponse,
        baseArcs: List<DependencyArc>,
        overrideResolutions: List<ArabertDpResolution>? = null,
    ): ArabicPipelineOutput {
        if (sentence.tokens.isEmpty()) {
            return ArabicPipelineOutput(sentence, baseArcs, emptyList(), false, 0)
        }

        val dpResolutions = overrideResolutions ?: if (sentence.ambiguityCandidates.isEmpty()) {
            emptyList()
        } else {
            arabertDp.resolve(sentence.text, sentence.ambiguityCandidates)
        }
        val isHardOverride = overrideResolutions != null

        val profiles = sentence.tokens.map(::SymbolicProfile)
        val updatedTokens = sentence.tokens.toMutableList()
        var usedCamelBert = false
        var dpAppliedCount = 0

        for (sent in sentence.sentences) {
            val sStart = sent.span.utf16Start.toInt()
            val sEnd = sent.span.utf16End.toInt()
            val idxs = updatedTokens.indices.filter { i ->
                val t = updatedTokens[i].span.utf16Start.toInt()
                t in sStart until sEnd
            }
            if (idxs.size < 2) continue

            val raw = camelBert.scoreSentence(updatedTokens, idxs) ?: continue
            usedCamelBert = true
            val w = raw.width
            val fused = raw.arcLogits.copyOf()

            // Mask self-loops and ROOT-as-dependent
            for (i in 0 until w) {
                fused[i * w + i] = -1e9f
                fused[i] = -1e9f
            }

            // (a) Symbolic φ-feature & government potentials from morph-core Symboliser
            for (depL in 1 until w) {
                val depG = raw.mappedTokenIndices[depL - 1]
                val depProf = profiles[depG]

                if (depL >= 2) {
                    val prevG = raw.mappedTokenIndices[depL - 2]
                    val prevProf = profiles[prevG]
                    if (prevProf.isPrep && depProf.canBeNoun) {
                        fused[depL * w + (depL - 1)] += 1.2f
                    }
                    if (prevProf.canBeNoun && !prevProf.isDefinite && depProf.canBeNoun && depProf.isDefinite) {
                        fused[depL * w + (depL - 1)] += 0.65f
                    }
                }

                if (depProf.isLikelyAdj) {
                    val anyCompatible = (1 until depL).any { headL ->
                        val hp = profiles[raw.mappedTokenIndices[headL - 1]]
                        hp.canBeNoun && hp.phiAgrees(depProf)
                    }
                    if (anyCompatible) {
                        for (headL in 1 until depL) {
                            val hp = profiles[raw.mappedTokenIndices[headL - 1]]
                            if (hp.canBeNoun) {
                                fused[depL * w + headL] += if (hp.phiAgrees(depProf)) 0.55f else -1.35f
                            }
                        }
                    }
                }
            }

            // (b) Fuse AraBERTv02 DP Disambiguator log-odds directly into arc_logits
            val globalToLocal = HashMap<Int, Int>(raw.mappedTokenIndices.size * 2)
            raw.mappedTokenIndices.forEachIndexed { k, g -> globalToLocal[g] = k + 1 }
            for (res in dpResolutions) {
                val c = res.candidate
                val depL = globalToLocal[c.modifierTokenIndex.toInt()] ?: continue
                val n1L = globalToLocal[c.headN1Index.toInt()] ?: continue
                val n2L = globalToLocal[c.complementN2Index.toInt()] ?: continue

                if (isHardOverride) {
                    val win = if (res.prefersN1) n1L else n2L
                    val lose = if (res.prefersN1) n2L else n1L
                    fused[depL * w + win] += 25f
                    fused[depL * w + lose] -= 25f
                } else {
                    val alpha = if (res.modelBacked) 2.5f else 0.8f
                    val p1 = res.probN1.coerceIn(0.005f, 0.995f)
                    val p2 = res.probN2.coerceIn(0.005f, 0.995f)
                    fused[depL * w + n1L] += alpha * ln(p1.toDouble()).toFloat()
                    fused[depL * w + n2L] += alpha * ln(p2.toDouble()).toFloat()
                }
                dpAppliedCount += 1
            }

            // (c) Global Chu–Liu/Edmonds MST decoding
            val mstHeads = decodeChuLiuEdmonds(fused, w)

            for (k in raw.mappedTokenIndices.indices) {
                val ti = raw.mappedTokenIndices[k]
                val depL = k + 1
                val headL = mstHeads[depL]
                val localHead = if (headL == 0) k else (headL - 1)

                val rowBase = depL * w
                var maxVal = Float.NEGATIVE_INFINITY
                for (h in 0 until w) if (h != depL) maxVal = max(maxVal, fused[rowBase + h])
                var sumExp = 0f
                for (h in 0 until w) if (h != depL) sumExp += exp((fused[rowBase + h] - maxVal).toDouble()).toFloat()
                val conf = exp((fused[rowBase + headL] - maxVal).toDouble()).toFloat() / max(sumExp, 1e-9f)

                val relBase = (depL * w + headL) * raw.numLabels
                var bestRel = 0
                var bestRelVal = Float.NEGATIVE_INFINITY
                for (r in 0 until raw.numLabels) {
                    if (relBase + r < raw.relLogits.size) {
                        val v = raw.relLogits[relBase + r]
                        if (v > bestRelVal) {
                            bestRelVal = v
                            bestRel = r
                        }
                    }
                }
                val relName = if (headL == 0) "root" else raw.labels.getOrElse(bestRel) { "irab:other" }
                val existing = updatedTokens[ti].syntax
                val pos = existing?.pos ?: updatedTokens[ti].parses.firstOrNull()?.pos ?: PartOfSpeech.NOUN
                val posScore = existing?.posScore ?: 1.0f
                val shortLabel = relName.removePrefix("irab:")
                val srcStr = if (dpAppliedCount > 0) {
                    "CAMeLBERT-Mix MST + AraBERTv02 DP (${(conf * 100f).roundToInt()}%)"
                } else {
                    "CAMeLBERT-Mix MST (${(conf * 100f).roundToInt()}%)"
                }

                updatedTokens[ti] = updatedTokens[ti].copy(
                    syntax = TokenSyntax(
                        head = localHead.toUInt(),
                        relation = relName,
                        pos = pos,
                        posScore = posScore,
                        confidence = conf,
                        uncertain = conf < 0.7f,
                        shortLabel = shortLabel,
                        source = srcStr,
                    ),
                )
            }
        }

        var finalSent = sentence.copy(tokens = updatedTokens)
        var finalArcs = if (usedCamelBert) {
            DependencyArcs.build(updatedTokens, sentence.sentences)
        } else {
            baseArcs
        }

        if (!usedCamelBert && dpResolutions.isNotEmpty()) {
            val (tSent, tArcs, count) = ArabertDpService.applyToSyntax(finalSent, finalArcs, dpResolutions)
            finalSent = tSent
            finalArcs = tArcs
            dpAppliedCount = count
        }

        return ArabicPipelineOutput(
            sentence = finalSent,
            arcs = finalArcs,
            dpResolutions = dpResolutions,
            usedCamelBert = usedCamelBert,
            dpAppliedCount = dpAppliedCount,
        )
    }

    fun decodeChuLiuEdmonds(scores: FloatArray, n: Int): IntArray {
        if (n <= 1) return IntArray(1)
        val bestHead = IntArray(n)
        for (dep in 1 until n) {
            var bh = 0
            var bv = Float.NEGATIVE_INFINITY
            for (h in 0 until n) {
                if (h == dep) continue
                val v = scores[dep * n + h]
                if (v > bv) {
                    bv = v
                    bh = h
                }
            }
            bestHead[dep] = bh
        }

        val state = IntArray(n)
        var cycle: List<Int> = emptyList()
        for (start in 1 until n) {
            if (state[start] != 0) continue
            val path = ArrayList<Int>()
            var cur = start
            while (cur != 0 && state[cur] == 0) {
                state[cur] = 1
                path.add(cur)
                cur = bestHead[cur]
            }
            if (cur != 0 && state[cur] == 1) {
                val pos = path.indexOf(cur)
                if (pos >= 0) {
                    cycle = path.subList(pos, path.size)
                    break
                }
            }
            for (node in path) state[node] = 2
        }
        if (cycle.isEmpty()) return bestHead

        val inCycle = cycle.toHashSet()
        val comp = IntArray(n)
        val cycleId = 1
        var nextId = 2
        for (node in 1 until n) {
            comp[node] = if (node in inCycle) cycleId else nextId++
        }
        val m = nextId
        val contracted = FloatArray(m * m) { -1e9f }
        val bestInDep = IntArray(m) { -1 }
        val bestInHead = IntArray(m) { -1 }
        val bestOutHead = IntArray(m) { -1 }

        var cycleWeight = 0f
        for (c in cycle) cycleWeight += scores[c * n + bestHead[c]]

        for (u in 1 until n) {
            for (h in 0 until n) {
                if (h == u) continue
                val cu = comp[u]
                val ch = comp[h]
                if (cu == ch) continue
                if (cu == cycleId) {
                    val w = scores[u * n + h] - scores[u * n + bestHead[u]] + cycleWeight
                    if (w > contracted[cu * m + ch]) {
                        contracted[cu * m + ch] = w
                        bestInDep[ch] = u
                        bestInHead[ch] = h
                    }
                } else if (ch == cycleId) {
                    val w = scores[u * n + h]
                    if (w > contracted[cu * m + ch]) {
                        contracted[cu * m + ch] = w
                        bestOutHead[cu] = h
                    }
                } else {
                    val w = scores[u * n + h]
                    if (w > contracted[cu * m + ch]) {
                        contracted[cu * m + ch] = w
                    }
                }
            }
        }

        val contractedHeads = decodeChuLiuEdmonds(contracted, m)
        val result = bestHead.copyOf()
        val origOfComp = HashMap<Int, Int>()
        for (node in 1 until n) if (node !in inCycle) origOfComp[comp[node]] = node

        for (cNode in 1 until m) {
            val cHead = contractedHeads[cNode]
            if (cNode == cycleId) {
                val d = bestInDep[cHead]
                val h = bestInHead[cHead]
                if (d > 0 && h >= 0) result[d] = h
            } else {
                val d = origOfComp[cNode] ?: continue
                result[d] = when (cHead) {
                    0 -> 0
                    cycleId -> if (bestOutHead[cNode] >= 0) bestOutHead[cNode] else cycle[0]
                    else -> origOfComp[cHead] ?: 0
                }
            }
        }
        return result
    }

    companion object {
        fun syntacticContextHint(
            tokenIndex: Int,
            tokens: List<TokenAnalysis>,
            arcs: List<DependencyArc>,
        ): String? {
            if (tokenIndex !in tokens.indices) return null
            val arc = arcs.firstOrNull { it.dependentIndex == tokenIndex } ?: return null
            val syn = tokens[tokenIndex].syntax
            val role = syn?.shortLabel?.takeIf { it.isNotBlank() } ?: arc.label
            if (arc.isRoot) return "Syntactic role: clause root ($role)"
            val headSurface = tokens.getOrNull(arc.headIndex)?.surface ?: return null
            return "Syntactic role: $role (${arc.label}) attached to head '$headSurface'"
        }

        /**
         * Reconciles German (`de`) morphological parses against the sentence's Universal Dependencies
         * syntax tree (`de.pack/syntax.bin`) so ambiguous forms (`der`, `die`, `den`, `sein`) are
         * ranked by their clause role.
         */
        fun reconcileGermanParsesWithTree(
            tokens: List<TokenAnalysis>,
            arcs: List<DependencyArc>,
        ): List<TokenAnalysis> {
            if (tokens.isEmpty() || arcs.isEmpty()) return tokens
            val arcByDep = arcs.associateBy { it.dependentIndex }

            fun expectedCase(idx: Int, depth: Int = 0): String? {
                if (depth >= 3) return null
                val arc = arcByDep[idx] ?: return null
                return when (arc.label) {
                    "nsubj", "nsubj:pass", "csubj" -> "NOM"

                    "obj" -> "ACC"

                    "iobj" -> "DAT"

                    "det", "amod", "appos", "conj" ->
                        if (arc.isRoot) null else expectedCase(arc.headIndex, depth + 1)

                    else -> null
                }
            }

            return tokens.mapIndexed { idx, tok ->
                if (tok.parses.size <= 1) return@mapIndexed tok
                val arc = arcByDep[idx] ?: return@mapIndexed tok
                val wantCase = expectedCase(idx)
                val wantPos = when (arc.label) {
                    "det" -> PartOfSpeech.DET
                    "amod" -> PartOfSpeech.ADJ
                    "case" -> PartOfSpeech.ADP
                    "aux", "cop" -> PartOfSpeech.AUX
                    "advmod" -> PartOfSpeech.ADV
                    "cc", "mark" -> PartOfSpeech.CONJ
                    "nsubj", "nsubj:pass", "obj", "iobj" -> PartOfSpeech.NOUN
                    else -> null
                }
                if (wantCase == null && wantPos == null) return@mapIndexed tok

                val reranked = tok.parses.withIndex().sortedWith { a, b ->
                    var sa = a.value.score
                    var sb = b.value.score
                    if (wantCase != null) {
                        if (a.value.unimorphTags.contains(wantCase)) sa += 0.35f
                        if (b.value.unimorphTags.contains(wantCase)) sb += 0.35f
                    }
                    if (wantPos != null) {
                        if (a.value.pos == wantPos) sa += 0.25f
                        if (b.value.pos == wantPos) sb += 0.25f
                    }
                    if (abs(sa - sb) > 1e-5f) sb.compareTo(sa) else a.index.compareTo(b.index)
                }.map { it.value }
                tok.copy(parses = reranked)
            }
        }

        fun applyRecommendedReading(
            reading: String,
            token: TokenAnalysis,
        ): Pair<TokenAnalysis, Int?> {
            val trimmed = reading.trim()
            if (trimmed.isEmpty()) return token to null

            if (!containsArabicLetter(token.surface)) {
                val needle = trimmed.lowercase()
                var bestIdx: Int? = null
                var bestScore = 0
                token.parses.forEachIndexed { i, p ->
                    val lem = p.lemma.lowercase()
                    val pv = p.vocalized?.lowercase()
                    val s = when {
                        lem == needle -> 100
                        pv != null && pv == needle -> 95
                        needle.contains(lem) || lem.contains(needle) -> 60
                        else -> 0
                    }
                    if (s > bestScore) {
                        bestScore = s
                        bestIdx = i
                    }
                }
                return token to (if (bestScore >= 60) bestIdx else null)
            }

            val strippedRec = stripArabicMarks(trimmed)
            if (strippedRec.isEmpty()) return token to null
            var bestIdx: Int? = null
            var bestScore = -1
            token.parses.forEachIndexed { i, p ->
                val pv = p.vocalized
                val s = when {
                    pv != null && pv == reading -> 100
                    p.lemma == reading -> 90
                    pv != null && stripArabicMarks(pv) == strippedRec -> 60
                    stripArabicMarks(p.lemma) == strippedRec -> 50
                    else -> 0
                }
                if (s > bestScore) {
                    bestScore = s
                    bestIdx = i
                }
            }
            val matchedVoc = when {
                bestIdx != null && bestScore >= 50 ->
                    token.parses[bestIdx!!].vocalized ?: if (countArabicMarks(reading) > 0) reading else null

                countArabicMarks(reading) > 0 && stripArabicMarks(reading) == stripArabicMarks(token.surface) ->
                    reading

                else -> null
            }
            var updated = token
            if (matchedVoc != null && stripArabicMarks(matchedVoc) == stripArabicMarks(token.surface)) {
                var finalVoc = matchedVoc
                val existing = token.vocalization?.text
                if (!existing.isNullOrEmpty()) {
                    val existingEnd = finalDiacritic(existing)
                    if (existingEnd.isNotEmpty() && finalDiacritic(matchedVoc).isEmpty()) {
                        finalVoc = setFinalDiacritic(matchedVoc, existingEnd)
                    }
                }
                updated = token.copy(vocalization = Vocalization(text = finalVoc, confidence = 0.94f, uncertain = false))
            }
            return updated to (if (bestScore >= 50) bestIdx else null)
        }

        private fun isArabicMark(ch: Char): Boolean {
            val v = ch.code
            return (v in 0x0610..0x061A) || (v in 0x064B..0x065F) || v == 0x0670 || v == 0x0640
        }

        fun containsArabicLetter(s: String): Boolean = s.any { it.code in 0x0621..0x064A }

        fun countArabicMarks(s: String): Int = s.count { it.code in 0x064B..0x0652 || it.code == 0x0670 }

        fun stripArabicMarks(s: String): String {
            val sb = StringBuilder(s.length)
            for (ch in s) {
                if (isArabicMark(ch)) continue
                if (ch == '\u0671') {
                    sb.append('\u0627')
                } else if (ch.code in 0x0621..0x064A) {
                    sb.append(ch)
                }
            }
            return sb.toString()
        }

        private fun splitLetters(word: String): MutableList<Pair<Char, StringBuilder>> {
            val res = ArrayList<Pair<Char, StringBuilder>>()
            for (ch in word) {
                if (ch == '\u0640') continue
                if (isArabicMark(ch)) {
                    if (res.isNotEmpty()) res[res.lastIndex].second.append(ch)
                } else {
                    res.add(ch to StringBuilder())
                }
            }
            return res
        }

        fun finalDiacritic(word: String): String {
            val last = splitLetters(word).lastOrNull() ?: return ""
            val marks = last.second.toString()
            val hasShadda = '\u0651' in marks
            val vowel = marks.lastOrNull { it in "\u064B\u064C\u064D\u064E\u064F\u0650\u0652" }?.toString() ?: ""
            return if (hasShadda && vowel.isNotEmpty() && vowel != "\u0652") "\u0651$vowel" else vowel
        }

        fun setFinalDiacritic(word: String, mark: String): String {
            val letters = splitLetters(word)
            if (letters.isEmpty()) return word
            val last = letters.last()
            val hadShadda = '\u0651' in last.second
            val newHasShadda = '\u0651' in mark
            last.second.clear()
            if (hadShadda && !newHasShadda) last.second.append('\u0651')
            last.second.append(mark)
            val sb = StringBuilder(word.length + 2)
            for ((ch, m) in letters) {
                sb.append(ch)
                sb.append(m)
            }
            return sb.toString()
        }
    }
}

private class SymbolicProfile(token: TokenAnalysis) {
    val canBeNoun: Boolean
    val isLikelyAdj: Boolean
    val isPrep: Boolean
    val isDefinite: Boolean
    val hasPronominalSuffix: Boolean
    val hasMasc: Boolean
    val hasFem: Boolean
    val hasSg: Boolean
    val hasDu: Boolean
    val hasPl: Boolean

    init {
        val top = token.parses.take(3)
        canBeNoun = top.any { it.pos == PartOfSpeech.NOUN || it.pos == PartOfSpeech.PROPN }
        isLikelyAdj = token.parses.firstOrNull()?.pos == PartOfSpeech.ADJ ||
            (top.any { it.pos == PartOfSpeech.ADJ } && top.none { it.pos == PartOfSpeech.VERB })
        isPrep = token.parses.firstOrNull()?.pos == PartOfSpeech.ADP
        isDefinite = token.parses.firstOrNull()?.morphemes?.any {
            it.morphemeType == MorphemeType.PROCLITIC && (it.surface == "ال" || it.gloss.contains("DEF"))
        } ?: false
        val tags = top.flatMap { it.unimorphTags }.toHashSet()
        hasPronominalSuffix = tags.any { it.startsWith("PSS") } ||
            (
                token.parses.firstOrNull()?.morphemes?.any {
                    it.morphemeType == MorphemeType.ENCLITIC ||
                        (it.morphemeType == MorphemeType.SUFFIX && it.gloss.contains("POSS"))
                } ?: false
                )
        hasMasc = "MASC" in tags
        hasFem = "FEM" in tags
        hasSg = "SG" in tags
        hasDu = "DU" in tags
        hasPl = "PL" in tags
    }

    fun phiAgrees(adj: SymbolicProfile): Boolean {
        if (hasPl && adj.hasFem && adj.hasSg) return true
        val genderOk = (!hasMasc && !hasFem) || (!adj.hasMasc && !adj.hasFem) ||
            (hasMasc && adj.hasMasc) || (hasFem && adj.hasFem)
        val numOk = (!hasSg && !hasDu && !hasPl) || (!adj.hasSg && !adj.hasDu && !adj.hasPl) ||
            (hasSg && adj.hasSg) || (hasDu && adj.hasDu) || (hasPl && adj.hasPl)
        return genderOk && numOk
    }
}
