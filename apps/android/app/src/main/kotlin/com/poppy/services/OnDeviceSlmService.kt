package com.poppy.services

import android.content.Context
import com.google.mediapipe.tasks.genai.llminference.LlmInference
import com.poppy.bridge.generated.CandidateParse
import com.poppy.bridge.generated.Language
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.json.JSONObject

/**
 * 100% offline grounded Small Language Model (`Qwen2.5-1.5B-Instruct` via MediaPipe Tasks GenAI).
 *
 * Feeds Poppy's own offline `morph-core` parses, roots, and glosses into the local SLM so it
 * disambiguates and explains the word in context with zero network calls and zero API keys.
 */
class OnDeviceSlmService(
    private val context: Context,
    private val models: ModelDownloadManager,
) {
    private val lock = Any()
    private var llm: LlmInference? = null

    suspend fun explainInContext(
        word: String,
        sentence: String,
        language: Language,
        parses: List<CandidateParse>,
    ): ByokMeaningResult = withContext(Dispatchers.Default) {
        val modelFile = models.resolveFile("local-slm/qwen2.5-1.5b-instruct-q8.task")
        if (!modelFile.exists()) {
            throw IllegalStateException(
                "Download the On-Device Grounded SLM (Qwen2.5-1.5B, ~1.6 GB) in Settings → On-Device Models.",
            )
        }

        val engine = synchronized(lock) {
            llm ?: LlmInference.createFromOptions(
                context.applicationContext,
                LlmInference.LlmInferenceOptions.builder()
                    .setModelPath(modelFile.absolutePath)
                    .setMaxTokens(512)
                    .build(),
            ).also { llm = it }
        }

        val langName = when (language) {
            Language.AR -> "Arabic"
            Language.DE -> "German"
            Language.FA -> "Persian"
        }

        val candidateSummary = parses.take(5).mapIndexed { idx, p ->
            val root = p.root?.let { " [root $it]" }.orEmpty()
            "${idx + 1}. ${p.vocalized ?: p.lemma} (${p.pos})$root: ${p.gloss}"
        }.joinToString("\n")

        // Qwen2.5 ChatML format grounded strictly in Poppy's offline morphological parses.
        val prompt = buildString {
            append("<|im_start|>system\n")
            append("You are an expert philologist in $langName. Given a target word, its sentence, ")
            append("and offline morphological parses, pick the exact context-specific meaning. ")
            append("Reply strictly as compact JSON with keys: ")
            append("""{"context_meaning": "<= 15 words in English", "recommended_reading": "best lemma/vocalized form", "explanation": "1-2 concise sentences"}""")
            append("<|im_end|>\n<|im_start|>user\n")
            append("Word: $word\n")
            append("Sentence: ${sentence.ifBlank { word }}\n")
            append("Offline parses:\n")
            append(candidateSummary.ifBlank { "(no dictionary entry)" })
            append("\n<|im_end|>\n<|im_start|>assistant\n")
        }

        val rawReply = engine.generateResponse(prompt).orEmpty()
        parseReply(rawReply)
    }

    private fun parseReply(raw: String): ByokMeaningResult {
        var cleaned = raw.trim()
        val s = cleaned.indexOf('{')
        val e = cleaned.lastIndexOf('}')
        if (s >= 0 && e > s) cleaned = cleaned.substring(s, e + 1)
        return runCatching {
            val obj = JSONObject(cleaned)
            ByokMeaningResult(
                contextMeaning = obj.optString("context_meaning", cleaned),
                recommendedReading = obj.optString("recommended_reading", "").ifBlank { null },
                explanation = obj.optString("explanation", ""),
                providerLabel = "On-Device SLM · Qwen2.5-1.5B (Offline)",
            )
        }.getOrElse {
            ByokMeaningResult(
                contextMeaning = cleaned.ifBlank { "No response generated." },
                recommendedReading = null,
                explanation = "",
                providerLabel = "On-Device SLM · Qwen2.5-1.5B (Offline)",
            )
        }
    }
}
