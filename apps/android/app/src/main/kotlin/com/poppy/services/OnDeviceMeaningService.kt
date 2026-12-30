package com.poppy.services

import ai.onnxruntime.OnnxTensor
import ai.onnxruntime.OrtEnvironment
import ai.onnxruntime.OrtSession
import com.poppy.bridge.generated.CandidateParse
import java.nio.LongBuffer
import kotlin.math.exp
import kotlin.math.max
import kotlin.math.min
import kotlin.math.sqrt
import org.json.JSONObject

data class ScoredContextSense(
    val gloss: String,
    val reading: String,
    val pos: String,
    val probability: Float,
    val cosineScore: Float,
)

data class OnDeviceMeaningResult(
    val bestSense: String,
    val recommendedReading: String,
    val confidence: Float,
    val rankedSenses: List<ScoredContextSense>,
    val engineLabel: String,
)

/**
 * On-device context-aware word sense disambiguation (`ar`, `de`, `fa`) powered by
 * `Xenova/multilingual-e5-small` (int8 ONNX, MIT license).
 *
 * Zero hallucination: embeds the sentence context and Poppy's own offline `morph-core`
 * dictionary senses, then ranks senses by L2-normalized bi-encoder cosine similarity.
 */
class OnDeviceMeaningService(
    private val models: ModelDownloadManager,
) {
    private val lock = Any()
    private var env: OrtEnvironment? = null
    private var session: OrtSession? = null
    private var pieces: Array<String>? = null
    private var scores: FloatArray? = null
    private var pieceToId: HashMap<String, Long>? = null

    fun disambiguate(
        word: String,
        sentence: String,
        parses: List<CandidateParse>,
    ): OnDeviceMeaningResult {
        val modelFile = models.resolveFile("context-meaning/model_quantized.onnx")
        val tokFile = models.resolveFile("context-meaning/tokenizer.json")
        if (!modelFile.exists() || !tokFile.exists()) {
            throw IllegalStateException("Download the On-Device Context Meaning model (~129 MB) to rank senses offline.")
        }

        // Expand top parses into distinct (reading, pos, individual gloss) sense candidates.
        data class Cand(val reading: String, val pos: String, val gloss: String)
        val candidates = mutableListOf<Cand>()
        val seen = HashSet<String>()
        for (parse in parses.take(6)) {
            val reading = parse.vocalized ?: parse.lemma
            val pos = parse.pos.name
            val parts = parse.gloss.split(';').map { it.trim() }.filter { it.isNotEmpty() }
            val senses = parts.ifEmpty { listOf(parse.gloss) }
            for (sense in senses.take(4)) {
                if (seen.add("$reading|${sense.lowercase()}")) {
                    candidates.add(Cand(reading, pos, sense))
                }
                if (candidates.size >= 12) break
            }
            if (candidates.size >= 12) break
        }

        if (candidates.isEmpty()) {
            throw IllegalStateException("No offline dictionary senses available for this word.")
        }
        if (candidates.size == 1) {
            val only = candidates[0]
            val scored = ScoredContextSense(only.gloss, only.reading, only.pos, 1f, 1f)
            return OnDeviceMeaningResult(
                bestSense = only.gloss,
                recommendedReading = only.reading,
                confidence = 1f,
                rankedSenses = listOf(scored),
                engineLabel = "On-Device E5-Small (int8 ONNX)",
            )
        }

        val (e, sess, sc, lookup) = ensureLoaded(modelFile.absolutePath, tokFile.absolutePath)

        val ctx = sentence.trim().ifEmpty { word }
        val markedCtx = ctx.replace(word, "[$word]")
        val qVec = embed("query: $word in context: $markedCtx", e, sess, sc, lookup)

        val rawCos = FloatArray(candidates.size)
        for (i in candidates.indices) {
            val c = candidates[i]
            val pVec = embed("passage: ${c.reading} (${c.pos}): ${c.gloss}", e, sess, sc, lookup)
            var dot = 0f
            val n = min(qVec.size, pVec.size)
            for (d in 0 until n) dot += qVec[d] * pVec[d]
            rawCos[i] = dot
        }

        val temp = 0.05f
        val maxLogit = rawCos.max() / temp
        val exps = FloatArray(candidates.size) { exp(((rawCos[it] / temp) - maxLogit).toDouble()).toFloat() }
        val sumExp = max(exps.sum(), 1e-9f)

        val ranked = candidates.indices.map { i ->
            val c = candidates[i]
            ScoredContextSense(
                gloss = c.gloss,
                reading = c.reading,
                pos = c.pos,
                probability = exps[i] / sumExp,
                cosineScore = rawCos[i],
            )
        }.sortedByDescending { it.probability }

        val top = ranked.first()
        return OnDeviceMeaningResult(
            bestSense = top.gloss,
            recommendedReading = top.reading,
            confidence = top.probability,
            rankedSenses = ranked.take(4),
            engineLabel = "On-Device E5-Small (int8 ONNX)",
        )
    }

    private fun embed(
        text: String,
        env: OrtEnvironment,
        sess: OrtSession,
        scores: FloatArray,
        lookup: HashMap<String, Long>,
    ): FloatArray {
        val bos = lookup["<s>"] ?: 0L
        val eos = lookup["</s>"] ?: 2L
        val body = encodeUnigram(text, scores, lookup)
        val seqLen = min(body.size, 126) + 2
        val ids = LongArray(seqLen)
        ids[0] = bos
        for (i in 0 until (seqLen - 2)) ids[i + 1] = body[i]
        ids[seqLen - 1] = eos
        val mask = LongArray(seqLen) { 1L }
        val types = LongArray(seqLen) { 0L }

        val shape = longArrayOf(1L, seqLen.toLong())
        val tIds = OnnxTensor.createTensor(env, LongBuffer.wrap(ids), shape)
        val tMask = OnnxTensor.createTensor(env, LongBuffer.wrap(mask), shape)
        val needsTypes = sess.inputNames.contains("token_type_ids")
        val tTypes = if (needsTypes) OnnxTensor.createTensor(env, LongBuffer.wrap(types), shape) else null

        tIds.use {
            tMask.use {
                try {
                    val inputs = buildMap<String, OnnxTensor> {
                        put("input_ids", tIds)
                        put("attention_mask", tMask)
                        if (tTypes != null) put("token_type_ids", tTypes)
                    }
                    sess.run(inputs).use { res ->
                        val hidden = res.get(0) as OnnxTensor
                        val dim = hidden.info.shape.last().toInt()
                        val fb = hidden.floatBuffer
                        val mean = FloatArray(dim)
                        for (t in 0 until seqLen) {
                            val base = t * dim
                            for (d in 0 until dim) mean[d] += fb.get(base + d)
                        }
                        val invSeq = 1f / seqLen.toFloat()
                        var normSq = 0f
                        for (d in 0 until dim) {
                            mean[d] *= invSeq
                            normSq += mean[d] * mean[d]
                        }
                        val invNorm = 1f / max(sqrt(normSq.toDouble()).toFloat(), 1e-9f)
                        for (d in 0 until dim) mean[d] *= invNorm
                        return mean
                    }
                } finally {
                    tTypes?.close()
                }
            }
        }
    }

    private data class Loaded(
        val env: OrtEnvironment,
        val session: OrtSession,
        val scores: FloatArray,
        val lookup: HashMap<String, Long>,
    )

    private fun ensureLoaded(modelPath: String, tokPath: String): Loaded = synchronized(lock) {
        val e = env ?: OrtEnvironment.getEnvironment().also { env = it }
        if (session != null && scores != null && pieceToId != null) {
            return Loaded(e, session!!, scores!!, pieceToId!!)
        }
        val raw = java.io.File(tokPath).readText(Charsets.UTF_8)
        val vocabArr = JSONObject(raw).getJSONObject("model").getJSONArray("vocab")
        val n = vocabArr.length()
        val pArr = Array(n) { "" }
        val sArr = FloatArray(n)
        val map = HashMap<String, Long>(n * 4 / 3 + 16)
        for (i in 0 until n) {
            val pair = vocabArr.getJSONArray(i)
            val piece = pair.getString(0)
            val score = pair.optDouble(1, -10.0).toFloat()
            pArr[i] = piece
            sArr[i] = score
            map[piece] = i.toLong()
        }
        val opts = OrtSession.SessionOptions().apply {
            setIntraOpNumThreads(3)
            setOptimizationLevel(OrtSession.SessionOptions.OptLevel.BASIC_OPT)
        }
        val s = e.createSession(modelPath, opts)
        session = s
        pieces = pArr
        scores = sArr
        pieceToId = map
        Loaded(e, s, sArr, map)
    }

    private fun encodeUnigram(
        text: String,
        scores: FloatArray,
        lookup: HashMap<String, Long>,
    ): List<Long> {
        val unkId = lookup["<unk>"] ?: 3L
        val out = ArrayList<Long>(text.length)
        for (word in text.trim().split(Regex("\\s+"))) {
            if (word.isEmpty()) continue
            val w = "\u2581$word"
            val n = w.length
            val best = FloatArray(n + 1) { Float.NEGATIVE_INFINITY }
            val backIdx = IntArray(n + 1)
            val backId = LongArray(n + 1) { unkId }
            best[0] = 0f
            for (i in 0 until n) {
                if (!best[i].isFinite()) continue
                var matched = false
                val maxLen = min(n - i, 24)
                for (len in 1..maxLen) {
                    val sub = w.substring(i, i + len)
                    val id = lookup[sub]
                    if (id != null) {
                        val cand = best[i] + scores[id.toInt()]
                        if (cand > best[i + len]) {
                            best[i + len] = cand
                            backIdx[i + len] = i
                            backId[i + len] = id
                        }
                        matched = true
                    }
                }
                if (!matched) {
                    val cand = best[i] - 25f
                    if (cand > best[i + 1]) {
                        best[i + 1] = cand
                        backIdx[i + 1] = i
                        backId[i + 1] = unkId
                    }
                }
            }
            val rev = ArrayList<Long>()
            var pos = n
            while (pos > 0) {
                rev.add(backId[pos])
                pos = backIdx[pos]
            }
            for (k in rev.lastIndex downTo 0) out.add(rev[k])
        }
        return out
    }
}
