package com.poppy.services

import ai.onnxruntime.OnnxTensor
import ai.onnxruntime.OrtEnvironment
import ai.onnxruntime.OrtSession
import android.content.Context
import android.media.MediaPlayer
import com.poppy.bridge.generated.BayanSynthPacket
import com.poppy.bridge.generated.bayanCattEdChunks
import com.poppy.bridge.generated.bayanCattEdDecode
import com.poppy.bridge.generated.bayanCattEoDecode
import com.poppy.bridge.generated.bayanCattEoEncode
import com.poppy.bridge.generated.bayanExpandNumbers
import com.poppy.bridge.generated.bayanFuseReadings
import com.poppy.bridge.generated.bayanPhonemizePhrase
import com.poppy.bridge.generated.bayanRawiDecode
import com.poppy.bridge.generated.bayanRawiEncode
import com.poppy.bridge.generated.bayanRenderWav
import java.io.File
import java.nio.ByteBuffer
import java.nio.FloatBuffer
import java.nio.LongBuffer

/**
 * Full 4-ONNX Bayan Arabic TTS pipeline on Android (`https://github.com/Amawawdeh/bayan-arabic-tts`):
 * CATT-EO + CATT-ED + Rawi Ensemble + Pure-Rust fusion/phonemizer + Tiny-Voca 24 kHz vocoder.
 */
class BayanTtsService(
    private val context: Context,
    private val models: ModelDownloadManager,
) {
    private val lock = Any()
    private var env: OrtEnvironment? = null
    private var cattEo: OrtSession? = null
    private var cattEdEnc: OrtSession? = null
    private var cattEdDec: OrtSession? = null
    private var rawi: OrtSession? = null
    private var rawiVocabJson: String? = null
    private var tinyVoca: OrtSession? = null
    private var mediaPlayer: MediaPlayer? = null

    fun stop() {
        synchronized(lock) {
            mediaPlayer?.let { p ->
                runCatching { if (p.isPlaying) p.stop() }
                runCatching { p.release() }
            }
            mediaPlayer = null
        }
    }

    /**
     * Fast neural Arabic diacritization (~30 ms) using Bayan's `catt_eo.onnx` alone,
     * without loading the acoustic vocoder. Returns `null` if `catt_eo.onnx` is not installed.
     */
    fun diacritizeFast(text: String): String? {
        if (text.isBlank()) return null
        val pair = loadCattEoIfPresent() ?: return null
        return runCatching { runCattEo(pair.first, pair.second, text) }.getOrNull()
    }

    private fun loadCattEoIfPresent(): Pair<OrtEnvironment, OrtSession>? = synchronized(lock) {
        val e = env ?: OrtEnvironment.getEnvironment().also { env = it }
        cattEo?.let { return e to it }
        val f = models.resolveFile("bayan/catt_eo.onnx")
        if (!f.exists()) return null
        val opts = OrtSession.SessionOptions().apply {
            setIntraOpNumThreads(3)
            setOptimizationLevel(OrtSession.SessionOptions.OptLevel.BASIC_OPT)
        }
        val eo = runCatching { e.createSession(f.absolutePath, opts) }.getOrNull() ?: return null
        cattEo = eo
        e to eo
    }

    /**
     * Synthesizes and plays Arabic text with the full 4-ONNX Bayan ensemble.
     * Returns the fused diacritized reading that was spoken.
     */
    fun speak(
        text: String,
        poppyVocalized: String?,
        voice: String = "pm2",
    ): String {
        val sess = ensureSessions()
        val expanded = bayanExpandNumbers(text)
        val sentences = splitIntoPhrases(expanded)
        if (sentences.isEmpty()) throw IllegalArgumentException("Nothing to pronounce")

        val vowelled = mutableListOf<String>()
        val waveforms = mutableListOf<List<Float>>()

        for (line in sentences) {
            val eo = runCattEo(sess.env, sess.cattEo, line)
            val split = runCattEoSplit(sess.env, sess.cattEo, line)
            val ed = runCattEd(sess.env, sess.cattEdEnc, sess.cattEdDec, line)
            val rw = runRawi(sess.env, sess.rawi, sess.rawiVocab, line)

            val fused = bayanFuseReadings(
                originalLine = line,
                specialistCandidates = listOf(eo, ed, rw, split),
                poppyVocalized = if (sentences.size == 1) poppyVocalized else null,
            )
            vowelled.add(fused)

            val packet = bayanPhonemizePhrase(fused, voice)
            waveforms.add(runTinyVoca(sess.env, sess.tinyVoca, packet))
        }

        val wavBytes = bayanRenderWav(waveforms)
        val outFile = File(context.cacheDir, "bayan_tts_output.wav")
        outFile.writeBytes(wavBytes)

        stop()
        val player = MediaPlayer().apply {
            setDataSource(outFile.absolutePath)
            prepare()
            start()
        }
        synchronized(lock) {
            mediaPlayer = player
        }
        return vowelled.joinToString(" ")
    }

    private data class Sessions(
        val env: OrtEnvironment,
        val cattEo: OrtSession,
        val cattEdEnc: OrtSession,
        val cattEdDec: OrtSession,
        val rawi: OrtSession,
        val rawiVocab: String,
        val tinyVoca: OrtSession,
    )

    private fun ensureSessions(): Sessions = synchronized(lock) {
        val e = env ?: OrtEnvironment.getEnvironment().also { env = it }
        if (cattEo != null && cattEdEnc != null && cattEdDec != null &&
            rawi != null && rawiVocabJson != null && tinyVoca != null
        ) {
            return Sessions(e, cattEo!!, cattEdEnc!!, cattEdDec!!, rawi!!, rawiVocabJson!!, tinyVoca!!)
        }
        fun open(rel: String, threads: Int): OrtSession {
            val f = models.resolveFile(rel)
            require(f.exists()) { "Missing Bayan model file: $rel" }
            val opts = OrtSession.SessionOptions().apply {
                setIntraOpNumThreads(threads)
                setOptimizationLevel(OrtSession.SessionOptions.OptLevel.BASIC_OPT)
            }
            return e.createSession(f.absolutePath, opts)
        }
        val eo = open("bayan/catt_eo.onnx", 3)
        val edE = open("bayan/catt_ed_encoder.onnx", 3)
        val edD = open("bayan/catt_ed_decoder.onnx", 3)
        val rw = open("bayan/rawi_ensemble.onnx", 1)
        val rv = models.resolveFile("bayan/rawi_vocab.json").readText(Charsets.UTF_8)
        val tv = open("bayan/tiny-voca.onnx", 4)
        cattEo = eo
        cattEdEnc = edE
        cattEdDec = edD
        rawi = rw
        rawiVocabJson = rv
        tinyVoca = tv
        Sessions(e, eo, edE, edD, rw, rv, tv)
    }

    private fun runCattEo(env: OrtEnvironment, sess: OrtSession, text: String): String {
        val ids = bayanCattEoEncode(text)
        if (ids.isEmpty()) return text
        val n = ids.size
        val src = OnnxTensor.createTensor(env, LongBuffer.wrap(ids.toLongArray()), longArrayOf(1, n.toLong()))
        val maskBytes = ByteArray(n * n) { 1 }
        val mask = OnnxTensor.createTensor(
            env,
            ByteBuffer.wrap(maskBytes),
            longArrayOf(1, 1, n.toLong(), n.toLong()),
            ai.onnxruntime.OnnxJavaType.BOOL,
        )
        src.use {
            mask.use {
                sess.run(mapOf("src" to src, "src_mask" to mask)).use { res ->
                    val tensor = res.get(0) as OnnxTensor
                    val buf = tensor.floatBuffer
                    val classes = tensor.info.shape.last().toInt()
                    val tags = ArrayList<Long>(n)
                    for (i in 0 until n) {
                        val base = i * classes
                        var bestIdx = 0
                        var bestVal = Float.NEGATIVE_INFINITY
                        for (c in 0 until classes) {
                            val v = buf.get(base + c)
                            if (v > bestVal) {
                                bestVal = v
                                bestIdx = c
                            }
                        }
                        tags.add(bestIdx.toLong())
                    }
                    return bayanCattEoDecode(text, tags)
                }
            }
        }
    }

    private fun runCattEoSplit(env: OrtEnvironment, sess: OrtSession, text: String): String {
        val parts = text.split('.', '!', '؟', '،', ',').filter { it.isNotBlank() }
        if (parts.size <= 1) return runCattEo(env, sess, text)
        var out = text
        for (part in parts) {
            val pred = runCattEo(env, sess, part)
            val idx = out.indexOf(part)
            if (idx >= 0) {
                out = out.substring(0, idx) + pred + out.substring(idx + part.length)
            }
        }
        return out
    }

    private fun runCattEd(env: OrtEnvironment, enc: OrtSession, dec: OrtSession, text: String): String {
        val chunks = bayanCattEdChunks(text)
        if (chunks.isEmpty()) return text
        val allChunkTags = mutableListOf<List<Long>>()

        for (chunk in chunks) {
            val srcArr = LongArray(chunk.tokenIds.size + 2)
            srcArr[0] = 1L
            for (i in chunk.tokenIds.indices) srcArr[i + 1] = chunk.tokenIds[i]
            srcArr[srcArr.lastIndex] = 2L
            val size = srcArr.size

            val srcTensor = OnnxTensor.createTensor(env, LongBuffer.wrap(srcArr), longArrayOf(1, size.toLong()))
            val fullMask = OnnxTensor.createTensor(
                env,
                ByteBuffer.wrap(ByteArray(size * size) { 1 }),
                longArrayOf(1, 1, size.toLong(), size.toLong()),
                ai.onnxruntime.OnnxJavaType.BOOL,
            )
            val encData: FloatArray
            val encShape: LongArray
            srcTensor.use {
                fullMask.use {
                    enc.run(mapOf("src" to srcTensor, "src_mask" to fullMask)).use { res ->
                        val mem = res.get(0) as OnnxTensor
                        encShape = mem.info.shape
                        val fb = mem.floatBuffer
                        encData = FloatArray(fb.remaining())
                        fb.get(encData)
                    }
                }
            }

            val trg = mutableListOf(1L)
            val predicted = ArrayList<Long>(chunk.tokenIds.size)
            for ((idx, tok) in chunk.tokenIds.withIndex()) {
                val step = idx + 1
                if (tok == 3L) {
                    trg.add(3L)
                    predicted.add(3L)
                    continue
                }
                val causal = ByteArray(step * step)
                for (r in 0 until step) {
                    for (c in 0..r) causal[r * step + c] = 1
                }
                val trgTensor = OnnxTensor.createTensor(env, LongBuffer.wrap(trg.toLongArray()), longArrayOf(1, step.toLong()))
                val memTensor = OnnxTensor.createTensor(env, FloatBuffer.wrap(encData), encShape)
                val trgMask = OnnxTensor.createTensor(
                    env, ByteBuffer.wrap(causal), longArrayOf(1, 1, step.toLong(), step.toLong()),
                    ai.onnxruntime.OnnxJavaType.BOOL,
                )
                val srcTrgMask = OnnxTensor.createTensor(
                    env, ByteBuffer.wrap(ByteArray(step * size) { 1 }), longArrayOf(1, 1, step.toLong(), size.toLong()),
                    ai.onnxruntime.OnnxJavaType.BOOL,
                )
                trgTensor.use {
                    memTensor.use {
                        trgMask.use {
                            srcTrgMask.use {
                                dec.run(
                                    mapOf(
                                        "trg" to trgTensor,
                                        "enc_src" to memTensor,
                                        "trg_mask" to trgMask,
                                        "src_trg_mask" to srcTrgMask,
                                    ),
                                ).use { res ->
                                    val scores = res.get(0) as OnnxTensor
                                    val fb = scores.floatBuffer
                                    val classes = scores.info.shape.last().toInt()
                                    val rowStart = (step - 1) * classes
                                    var bestOffset = 0
                                    var bestVal = Float.NEGATIVE_INFINITY
                                    for (c in 3 until classes) {
                                        val v = fb.get(rowStart + c)
                                        if (v > bestVal) {
                                            bestVal = v
                                            bestOffset = c - 3
                                        }
                                    }
                                    val tag = 3L + bestOffset.toLong()
                                    trg.add(tag)
                                    predicted.add(tag)
                                }
                            }
                        }
                    }
                }
            }
            allChunkTags.add(predicted)
        }
        return bayanCattEdDecode(text, chunks, allChunkTags)
    }

    private fun runRawi(env: OrtEnvironment, sess: OrtSession, vocabJson: String, text: String): String {
        val prompt = bayanRawiEncode(text, vocabJson)
        if (prompt.inputIds.isEmpty()) return text
        val input = OnnxTensor.createTensor(
            env,
            LongBuffer.wrap(prompt.inputIds.toLongArray()),
            longArrayOf(1, prompt.inputIds.size.toLong()),
        )
        input.use {
            sess.run(mapOf("input" to input)).use { res ->
                val out = (res.get("gated_cls").orElse(res.get(0))) as OnnxTensor
                val lb = out.longBuffer
                val cls = ArrayList<Long>(lb.remaining())
                while (lb.hasRemaining()) cls.add(lb.get())
                return bayanRawiDecode(text, vocabJson, prompt.charOffsets, cls)
            }
        }
    }

    private fun runTinyVoca(env: OrtEnvironment, sess: OrtSession, packet: BayanSynthPacket): List<Float> {
        val attempts = if (packet.addedCueIndices.isEmpty()) {
            listOf(Triple(packet.tokensNoCues, packet.stressNoCues, emptyList<UInt>()))
        } else {
            listOf(
                Triple(packet.tokensWithCues, packet.stressWithCues, packet.addedCueIndices),
                Triple(packet.tokensNoCues, packet.stressNoCues, emptyList()),
            )
        }

        var lastAudio: List<Float> = emptyList()
        for ((tokens, stress, added) in attempts) {
            val n = tokens.size.toLong()
            val tTok = OnnxTensor.createTensor(env, LongBuffer.wrap(tokens.toLongArray()), longArrayOf(1, n))
            val tStr = OnnxTensor.createTensor(env, LongBuffer.wrap(stress.toLongArray()), longArrayOf(1, n))
            val tVoi = OnnxTensor.createTensor(env, LongBuffer.wrap(longArrayOf(packet.speakerId)), longArrayOf(1))
            val tSpd = OnnxTensor.createTensor(env, FloatBuffer.wrap(floatArrayOf(packet.speed)), longArrayOf(1))
            val tPsh = OnnxTensor.createTensor(env, FloatBuffer.wrap(floatArrayOf(0f)), longArrayOf(1))
            val tPrg = OnnxTensor.createTensor(env, FloatBuffer.wrap(floatArrayOf(1.12f)), longArrayOf(1))

            tTok.use {
                tStr.use {
                    tVoi.use {
                        tSpd.use {
                            tPsh.use {
                                tPrg.use {
                                    sess.run(
                                        mapOf(
                                            "tokens" to tTok,
                                            "stress" to tStr,
                                            "voice" to tVoi,
                                            "speed" to tSpd,
                                            "pitch_shift" to tPsh,
                                            "pitch_range" to tPrg,
                                        ),
                                    ).use { res ->
                                        val audioT = res.get(0) as OnnxTensor
                                        val afb = audioT.floatBuffer
                                        val audio = ArrayList<Float>(afb.remaining())
                                        while (afb.hasRemaining()) audio.add(afb.get())
                                        lastAudio = audio
                                        if (added.isEmpty()) return audio
                                        if (res.size() > 1) {
                                            val dfb = (res.get(1) as OnnxTensor).floatBuffer
                                            val durs = FloatArray(dfb.remaining())
                                            dfb.get(durs)
                                            val allZero = added.all { idx ->
                                                val i = idx.toInt()
                                                i < durs.size && durs[i] == 0f
                                            }
                                            if (allZero) return audio
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        return lastAudio
    }

    private fun splitIntoPhrases(text: String): List<String> {
        val out = mutableListOf<String>()
        for (raw in text.split('\n', '.', '!', '?', '؟')) {
            val s = raw.trim()
            if (s.isEmpty()) continue
            if (s.length <= 200) {
                out.add(s)
            } else {
                for (clause in s.split('،', ',', ':', '؛')) {
                    val c = clause.trim()
                    if (c.isNotEmpty()) out.add(c)
                }
            }
        }
        return out
    }
}
