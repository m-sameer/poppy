package com.poppy.services

import ai.onnxruntime.OnnxTensor
import ai.onnxruntime.OrtEnvironment
import ai.onnxruntime.OrtSession
import com.poppy.bridge.generated.PartOfSpeech
import com.poppy.bridge.generated.SentenceAnalysisResponse
import com.poppy.bridge.generated.TokenSyntax
import com.poppy.ui.DependencyArc
import com.poppy.ui.DependencyArcs
import java.nio.LongBuffer
import kotlin.math.exp
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt
import org.json.JSONArray

/**
 * High-accuracy Arabic dependency parser powered by `CAMeLBERT-Mix` + Biaffine head (int8 ONNX, MIT).
 *
 * Runs asynchronously on Arabic sentences to upgrade the fast baseline `syntax.bin` tree
 * before `ArabertDpService` applies DP ambiguity refinements.
 */
class CamelBertSyntaxService(
    private val models: ModelDownloadManager,
) {
    private val lock = Any()
    private var env: OrtEnvironment? = null
    private var session: OrtSession? = null
    private var vocab: HashMap<String, Long>? = null
    private var labels: List<String>? = null

    data class RawSentenceScores(
        val mappedTokenIndices: List<Int>,
        val width: Int,
        val numLabels: Int,
        val arcLogits: FloatArray,
        val relLogits: FloatArray,
        val labels: List<String>,
        /** Optional multi-task word-final iʿrāb logits `[W, 14]` (3rd ONNX output when present). */
        val irabLogits: FloatArray? = null,
        val numIrabClasses: Int = 0,
    )

    /**
     * Runs `CAMeLBERT-Mix` Biaffine ONNX on one sentence's token indices and returns raw
     * `arc_logits [W, W]` and `rel_logits [W, W, L]` for joint neuro-symbolic MST decoding.
     */
    fun scoreSentence(
        tokens: List<com.poppy.bridge.generated.TokenAnalysis>,
        sentenceTokenIndices: List<Int>,
    ): RawSentenceScores? {
        if (sentenceTokenIndices.size < 2) return null
        val loaded = runCatching { loadIfPresent() }.getOrNull() ?: return null
        val (e, sess, voc, labelTable) = loaded

        val clsId = voc["[CLS]"] ?: 2L
        val sepId = voc["[SEP]"] ?: 3L
        val unkId = voc["[UNK]"] ?: 1L
        val wordCount = min(sentenceTokenIndices.size, 95)

        val inputIds = ArrayList<Long>(wordCount * 2 + 2)
        val wordStarts = ArrayList<Long>(wordCount + 1)
        val mappedIdxs = ArrayList<Int>(wordCount)
        inputIds.add(clsId)
        wordStarts.add(0L)

        for (k in 0 until wordCount) {
            val ti = sentenceTokenIndices[k]
            val surf = tokens[ti].surface.replace('ٱ', 'ا')
            val subs = wordPieceEncode(surf, voc, unkId)
            if (inputIds.size + subs.size + 1 > 256) break
            wordStarts.add(inputIds.size.toLong())
            inputIds.addAll(subs)
            mappedIdxs.add(ti)
        }
        inputIds.add(sepId)
        if (mappedIdxs.size < 2) return null

        val sLen = inputIds.size.toLong()
        val wLen = wordStarts.size.toLong()
        val mask = LongArray(inputIds.size) { 1L }

        val tIds = OnnxTensor.createTensor(e, LongBuffer.wrap(inputIds.toLongArray()), longArrayOf(1L, sLen))
        val tMask = OnnxTensor.createTensor(e, LongBuffer.wrap(mask), longArrayOf(1L, sLen))
        val tWs = OnnxTensor.createTensor(e, LongBuffer.wrap(wordStarts.toLongArray()), longArrayOf(1L, wLen))

        return tIds.use {
            tMask.use {
                tWs.use {
                    sess.run(
                        mapOf(
                            "input_ids" to tIds,
                            "attention_mask" to tMask,
                            "word_starts" to tWs,
                        ),
                    ).use { res ->
                        val arcT = res.get(0) as OnnxTensor
                        val relT = res.get(1) as OnnxTensor
                        val afb = arcT.floatBuffer
                        val rfb = relT.floatBuffer
                        val aArr = FloatArray(afb.remaining()).also { afb.get(it) }
                        val rArr = FloatArray(rfb.remaining()).also { rfb.get(it) }
                        var irabArr: FloatArray? = null
                        var irabCls = 0
                        if (res.size() >= 3) {
                            val irabT = res.get(2) as? OnnxTensor
                            if (irabT != null) {
                                val ifb = irabT.floatBuffer
                                irabArr = FloatArray(ifb.remaining()).also { ifb.get(it) }
                                irabCls = irabT.info.shape.last().toInt()
                            }
                        }
                        RawSentenceScores(
                            mappedTokenIndices = mappedIdxs,
                            width = wordStarts.size,
                            numLabels = relT.info.shape.last().toInt(),
                            arcLogits = aArr,
                            relLogits = rArr,
                            labels = labelTable,
                            irabLogits = irabArr,
                            numIrabClasses = irabCls,
                        )
                    }
                }
            }
        }
    }

    fun parse(sentence: SentenceAnalysisResponse): Pair<SentenceAnalysisResponse, List<DependencyArc>>? {
        if (sentence.tokens.size < 2) return null
        val loaded = runCatching { loadIfPresent() }.getOrNull() ?: return null
        val (e, sess, voc, labelTable) = loaded

        val updatedTokens = sentence.tokens.toMutableList()
        var anyParsed = false

        val clsId = voc["[CLS]"] ?: 2L
        val sepId = voc["[SEP]"] ?: 3L
        val unkId = voc["[UNK]"] ?: 1L

        for (sent in sentence.sentences) {
            val sStart = sent.span.utf16Start.toInt()
            val sEnd = sent.span.utf16End.toInt()
            val idxs = updatedTokens.indices.filter { i ->
                val t = updatedTokens[i].span.utf16Start.toInt()
                t in sStart until sEnd
            }
            if (idxs.size < 2) continue
            val wordCount = min(idxs.size, 95)

            val inputIds = ArrayList<Long>(wordCount * 2 + 2)
            val wordStarts = ArrayList<Long>(wordCount + 1)
            val mappedIdxs = ArrayList<Int>(wordCount)
            inputIds.add(clsId)
            wordStarts.add(0L)

            for (k in 0 until wordCount) {
                val ti = idxs[k]
                val surf = updatedTokens[ti].surface.replace('ٱ', 'ا')
                val subs = wordPieceEncode(surf, voc, unkId)
                if (inputIds.size + subs.size + 1 > 256) break
                wordStarts.add(inputIds.size.toLong())
                inputIds.addAll(subs)
                mappedIdxs.add(ti)
            }
            inputIds.add(sepId)
            if (mappedIdxs.size < 2) continue

            val sLen = inputIds.size.toLong()
            val wLen = wordStarts.size.toLong()
            val mask = LongArray(inputIds.size) { 1L }

            val tIds = OnnxTensor.createTensor(e, LongBuffer.wrap(inputIds.toLongArray()), longArrayOf(1L, sLen))
            val tMask = OnnxTensor.createTensor(e, LongBuffer.wrap(mask), longArrayOf(1L, sLen))
            val tWs = OnnxTensor.createTensor(e, LongBuffer.wrap(wordStarts.toLongArray()), longArrayOf(1L, wLen))

            val (arcData, relData, lCount) = tIds.use {
                tMask.use {
                    tWs.use {
                        sess.run(
                            mapOf(
                                "input_ids" to tIds,
                                "attention_mask" to tMask,
                                "word_starts" to tWs,
                            ),
                        ).use { res ->
                            val arcT = res.get(0) as OnnxTensor
                            val relT = res.get(1) as OnnxTensor
                            val afb = arcT.floatBuffer
                            val rfb = relT.floatBuffer
                            val aArr = FloatArray(afb.remaining()).also { afb.get(it) }
                            val rArr = FloatArray(rfb.remaining()).also { rfb.get(it) }
                            Triple(aArr, rArr, relT.info.shape.last().toInt())
                        }
                    }
                }
            }

            val w = wordStarts.size
            val predHead = IntArray(w)
            val predConf = FloatArray(w) { 1f }

            for (i in 1 until w) {
                val rowBase = i * w
                var maxVal = Float.NEGATIVE_INFINITY
                var bestH = 0
                for (h in 0 until w) {
                    if (h == i) continue
                    val v = arcData[rowBase + h]
                    if (v > maxVal) {
                        maxVal = v
                        bestH = h
                    }
                }
                var sumExp = 0f
                for (h in 0 until w) {
                    if (h == i) continue
                    sumExp += exp((arcData[rowBase + h] - maxVal).toDouble()).toFloat()
                }
                predHead[i] = bestH
                predConf[i] = 1f / max(sumExp, 1e-9f)
            }

            // Deterministic cycle removal on lowest-confidence edge
            for (startNode in 1 until w) {
                val visited = HashMap<Int, Int>()
                val chain = ArrayList<Int>()
                var cur = startNode
                while (cur != 0 && !visited.containsKey(cur)) {
                    visited[cur] = chain.size
                    chain.add(cur)
                    cur = predHead[cur]
                }
                if (cur != 0) {
                    val loopStart = visited[cur] ?: continue
                    val weakest = chain.subList(loopStart, chain.size).minByOrNull { predConf[it] }
                    if (weakest != null) predHead[weakest] = 0
                }
            }

            for (k in mappedIdxs.indices) {
                val ti = mappedIdxs[k]
                val i = k + 1
                val h = predHead[i]
                val localHead = if (h == 0) k else (h - 1)
                val relBase = (i * w + h) * lCount
                var bestRel = 0
                var bestRelVal = Float.NEGATIVE_INFINITY
                for (r in 0 until lCount) {
                    if (relBase + r < relData.size) {
                        val v = relData[relBase + r]
                        if (v > bestRelVal) {
                            bestRelVal = v
                            bestRel = r
                        }
                    }
                }
                val relName = if (h == 0) {
                    "root"
                } else {
                    labelTable.getOrElse(bestRel) { "irab:other" }
                }
                val conf = predConf[i]
                val existing = updatedTokens[ti].syntax
                val pos = existing?.pos ?: updatedTokens[ti].parses.firstOrNull()?.pos ?: PartOfSpeech.NOUN
                val posScore = existing?.posScore ?: 1.0f
                val shortLabel = relName.removePrefix("irab:")

                updatedTokens[ti] = updatedTokens[ti].copy(
                    syntax = TokenSyntax(
                        head = localHead.toUInt(),
                        relation = relName,
                        pos = pos,
                        posScore = posScore,
                        confidence = conf,
                        uncertain = conf < 0.7f,
                        shortLabel = shortLabel,
                        source = "CAMeLBERT-Mix Biaffine (int8 ONNX · ${(conf * 100f).roundToInt()}%)",
                    ),
                )
            }
            anyParsed = true
        }

        if (!anyParsed) return null
        val newSent = sentence.copy(tokens = updatedTokens)
        val arcs = DependencyArcs.build(updatedTokens, sentence.sentences)
        return Pair(newSent, arcs)
    }

    private data class Loaded(
        val env: OrtEnvironment,
        val session: OrtSession,
        val vocab: HashMap<String, Long>,
        val labels: List<String>,
    )

    private fun loadIfPresent(): Loaded? {
        val modelFile = models.resolveFile("camelbert-syntax/camelbert_syntax_int8.onnx")
        val vocabFile = models.resolveFile("camelbert-syntax/vocab.txt")
        val labelsFile = models.resolveFile("camelbert-syntax/labels.json")
        if (!modelFile.exists() || !vocabFile.exists() || !labelsFile.exists()) return null
        synchronized(lock) {
            val e = env ?: OrtEnvironment.getEnvironment().also { env = it }
            if (session != null && vocab != null && labels != null) {
                return Loaded(e, session!!, vocab!!, labels!!)
            }
            val opts = OrtSession.SessionOptions().apply {
                setIntraOpNumThreads(3)
                setOptimizationLevel(OrtSession.SessionOptions.OptLevel.BASIC_OPT)
            }
            val s = e.createSession(modelFile.absolutePath, opts)
            val lines = vocabFile.readLines(Charsets.UTF_8)
            val vMap = HashMap<String, Long>(lines.size * 4 / 3 + 16)
            lines.forEachIndexed { idx, line ->
                val tok = line.trim()
                if (tok.isNotEmpty()) vMap[tok] = idx.toLong()
            }
            val arr = JSONArray(labelsFile.readText(Charsets.UTF_8))
            val lList = List(arr.length()) { arr.getString(it) }
            session = s
            vocab = vMap
            labels = lList
            return Loaded(e, s, vMap, lList)
        }
    }

    private fun wordPieceEncode(word: String, vocab: HashMap<String, Long>, unkId: Long): List<Long> {
        if (word.isEmpty()) return listOf(unkId)
        val out = ArrayList<Long>()
        var start = 0
        while (start < word.length) {
            var end = word.length
            var matched: Long? = null
            while (start < end) {
                val sub = if (start > 0) "##" + word.substring(start, end) else word.substring(start, end)
                val id = vocab[sub]
                if (id != null) {
                    matched = id
                    break
                }
                end -= 1
            }
            if (matched != null) {
                out.add(matched)
                start = end
            } else {
                return listOf(unkId)
            }
        }
        return out
    }
}
