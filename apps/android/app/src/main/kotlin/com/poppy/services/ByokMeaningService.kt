package com.poppy.services

import android.content.Context
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Base64
import com.poppy.bridge.generated.CandidateParse
import com.poppy.bridge.generated.Language
import java.io.OutputStreamWriter
import java.net.HttpURLConnection
import java.net.URL
import java.security.KeyStore
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject

enum class ByokProvider(
    val id: String,
    val displayName: String,
    val availableModels: List<String>,
    val defaultEndpoint: String,
) {
    ON_DEVICE_SLM(
        id = "on-device-slm",
        displayName = "On-Device SLM (Offline)",
        availableModels = listOf("Qwen2.5-1.5B-Instruct (q8)"),
        defaultEndpoint = "",
    ),
    OPENAI(
        id = "openai",
        displayName = "OpenAI",
        availableModels = listOf("gpt-4o-mini", "gpt-4.1-mini", "gpt-4.1-nano", "gpt-4o", "o4-mini"),
        defaultEndpoint = "https://api.openai.com/v1/chat/completions",
    ),
    ANTHROPIC(
        id = "anthropic",
        displayName = "Anthropic",
        availableModels = listOf("claude-3-5-haiku-latest", "claude-haiku-4-5", "claude-sonnet-4-5", "claude-3-7-sonnet-latest"),
        defaultEndpoint = "https://api.anthropic.com/v1/messages",
    ),
    GEMINI(
        id = "gemini",
        displayName = "Google Gemini",
        availableModels = listOf("gemini-2.5-flash", "gemini-2.5-flash-lite", "gemini-2.5-pro", "gemini-3.5-flash-lite", "gemini-2.0-flash"),
        defaultEndpoint = "https://generativelanguage.googleapis.com/v1beta/models",
    ),
    CUSTOM(
        id = "custom",
        displayName = "Custom (OpenAI-compatible)",
        availableModels = listOf("gemma3:4b", "qwen3:4b", "llama3.2", "gpt-4o-mini"),
        defaultEndpoint = "http://10.0.2.2:11434/v1/chat/completions",
    ),
    ;

    val defaultModel: String get() = availableModels.first()

    companion object {
        fun fromId(id: String?): ByokProvider = entries.firstOrNull { it.id == id } ?: OPENAI
    }
}

data class ByokMeaningResult(
    val contextMeaning: String,
    val recommendedReading: String?,
    val explanation: String,
    val providerLabel: String,
)

/**
 * Stores BYOK API keys encrypted with an Android Keystore AES-256-GCM key.
 */
class ByokKeyStore(context: Context) {
    private val prefs = context.applicationContext.getSharedPreferences("poppy_byok_keys", Context.MODE_PRIVATE)

    fun saveKey(provider: ByokProvider, rawKey: String) {
        val trimmed = rawKey.trim()
        if (trimmed.isEmpty()) {
            prefs.edit().remove(provider.id).apply()
            return
        }
        val cipher = Cipher.getInstance("AES/GCM/NoPadding")
        cipher.init(Cipher.ENCRYPT_MODE, getOrCreateSecretKey())
        val iv = cipher.iv
        val ct = cipher.doFinal(trimmed.toByteArray(Charsets.UTF_8))
        val encoded = Base64.encodeToString(iv, Base64.NO_WRAP) + ":" + Base64.encodeToString(ct, Base64.NO_WRAP)
        prefs.edit().putString(provider.id, encoded).apply()
    }

    fun loadKey(provider: ByokProvider): String {
        val encoded = prefs.getString(provider.id, null) ?: return ""
        val parts = encoded.split(':')
        if (parts.size != 2) return ""
        return runCatching {
            val iv = Base64.decode(parts[0], Base64.NO_WRAP)
            val ct = Base64.decode(parts[1], Base64.NO_WRAP)
            val cipher = Cipher.getInstance("AES/GCM/NoPadding")
            cipher.init(Cipher.DECRYPT_MODE, getOrCreateSecretKey(), GCMParameterSpec(128, iv))
            String(cipher.doFinal(ct), Charsets.UTF_8)
        }.getOrDefault("")
    }

    private fun getOrCreateSecretKey(): SecretKey {
        val ks = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }
        (ks.getKey(KEY_ALIAS, null) as? SecretKey)?.let { return it }
        val gen = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, "AndroidKeyStore")
        gen.init(
            KeyGenParameterSpec.Builder(
                KEY_ALIAS,
                KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT,
            )
                .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                .setKeySize(256)
                .build(),
        )
        return gen.generateKey()
    }

    companion object {
        private const val KEY_ALIAS = "poppy_byok_aes_key"
    }
}

/**
 * BYOK (Bring Your Own Key) context-aware word meaning service.
 * Lives strictly in the Android native shell — `morph-core` stays 100% zero-network (`AGENTS.md §4.3`).
 */
class ByokMeaningService {
    suspend fun explainInContext(
        word: String,
        sentence: String,
        language: Language,
        parses: List<CandidateParse>,
        provider: ByokProvider,
        model: String,
        customEndpoint: String,
        apiKey: String,
    ): ByokMeaningResult = withContext(Dispatchers.IO) {
        val key = apiKey.trim()
        if (key.isEmpty() && provider != ByokProvider.CUSTOM) {
            throw IllegalStateException("Add your ${provider.displayName} API key in Settings → AI Context Meaning.")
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

        val systemPrompt =
            "You are an expert philologist in $langName. Given a target word, its surrounding sentence, " +
                "and offline morphological parses, explain the exact context-specific meaning of the word in THIS sentence. " +
                "Respond strictly as compact JSON: " +
                """{"context_meaning": "concise English meaning in this sentence (<= 15 words)", """ +
                """"recommended_reading": "the best matching vocalized/lemma reading", """ +
                """"explanation": "1-2 sentences explaining how grammar/context selects this sense."}"""

        val userPrompt = "Word: $word\nSentence: ${sentence.ifBlank { word }}\nOffline parses:\n" +
            candidateSummary.ifBlank { "(no dictionary entry)" }

        val activeModel = model.trim().ifEmpty { provider.defaultModel }
        val rawReply = when (provider) {
            ByokProvider.ON_DEVICE_SLM ->
                throw IllegalStateException("Use OnDeviceSlmService for ON_DEVICE_SLM.")

            ByokProvider.OPENAI, ByokProvider.CUSTOM -> {
                val ep = if (provider == ByokProvider.CUSTOM && customEndpoint.isNotBlank()) {
                    customEndpoint.trim()
                } else {
                    provider.defaultEndpoint
                }
                callOpenAICompatible(ep, key, activeModel, systemPrompt, userPrompt)
            }

            ByokProvider.ANTHROPIC -> callAnthropic(key, activeModel, systemPrompt, userPrompt)

            ByokProvider.GEMINI -> callGemini(key, activeModel, systemPrompt, userPrompt)
        }
        parseJsonReply(rawReply, "${provider.displayName} · $activeModel")
    }

    private fun callOpenAICompatible(
        endpoint: String,
        apiKey: String,
        model: String,
        system: String,
        user: String,
    ): String {
        val body = JSONObject().apply {
            put("model", model)
            put("temperature", 0.1)
            put(
                "messages",
                JSONArray().apply {
                    put(JSONObject().put("role", "system").put("content", system))
                    put(JSONObject().put("role", "user").put("content", user))
                },
            )
        }
        val headers = mutableMapOf("Content-Type" to "application/json")
        if (apiKey.isNotEmpty()) headers["Authorization"] = "Bearer $apiKey"
        val resp = postJson(endpoint, headers, body.toString())
        val json = JSONObject(resp)
        return json.getJSONArray("choices").getJSONObject(0).getJSONObject("message").getString("content")
    }

    private fun callAnthropic(apiKey: String, model: String, system: String, user: String): String {
        val body = JSONObject().apply {
            put("model", model)
            put("max_tokens", 300)
            put("system", system)
            put("messages", JSONArray().put(JSONObject().put("role", "user").put("content", user)))
        }
        val headers = mapOf(
            "Content-Type" to "application/json",
            "x-api-key" to apiKey,
            "anthropic-version" to "2023-06-01",
        )
        val resp = postJson(ByokProvider.ANTHROPIC.defaultEndpoint, headers, body.toString())
        val json = JSONObject(resp)
        return json.getJSONArray("content").getJSONObject(0).getString("text")
    }

    private fun callGemini(apiKey: String, model: String, system: String, user: String): String {
        val endpoint = "${ByokProvider.GEMINI.defaultEndpoint}/$model:generateContent?key=$apiKey"
        val body = JSONObject().apply {
            put(
                "systemInstruction",
                JSONObject().put("parts", JSONArray().put(JSONObject().put("text", system))),
            )
            put(
                "contents",
                JSONArray().put(
                    JSONObject()
                        .put("role", "user")
                        .put("parts", JSONArray().put(JSONObject().put("text", user))),
                ),
            )
            put(
                "generationConfig",
                JSONObject().put("temperature", 0.1).put("responseMimeType", "application/json"),
            )
        }
        val resp = postJson(endpoint, mapOf("Content-Type" to "application/json"), body.toString())
        val json = JSONObject(resp)
        return json.getJSONArray("candidates").getJSONObject(0)
            .getJSONObject("content").getJSONArray("parts").getJSONObject(0).getString("text")
    }

    private fun postJson(endpoint: String, headers: Map<String, String>, payload: String): String {
        val conn = (URL(endpoint).openConnection() as HttpURLConnection).apply {
            requestMethod = "POST"
            doOutput = true
            connectTimeout = 15_000
            readTimeout = 30_000
            headers.forEach { (k, v) -> setRequestProperty(k, v) }
        }
        try {
            OutputStreamWriter(conn.outputStream, Charsets.UTF_8).use { it.write(payload) }
            val code = conn.responseCode
            val stream = if (code in 200..299) conn.inputStream else conn.errorStream
            val text = stream?.bufferedReader(Charsets.UTF_8)?.use { it.readText() }.orEmpty()
            if (code !in 200..299) {
                throw IllegalStateException("API HTTP $code: ${text.take(180)}")
            }
            return text
        } finally {
            conn.disconnect()
        }
    }

    private fun parseJsonReply(raw: String, providerLabel: String): ByokMeaningResult {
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
                providerLabel = providerLabel,
            )
        }.getOrElse {
            ByokMeaningResult(
                contextMeaning = cleaned,
                recommendedReading = null,
                explanation = "",
                providerLabel = providerLabel,
            )
        }
    }
}
