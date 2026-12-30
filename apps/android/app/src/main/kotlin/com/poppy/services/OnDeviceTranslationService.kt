package com.poppy.services

import com.google.mlkit.common.model.DownloadConditions
import com.google.mlkit.nl.translate.TranslateLanguage
import com.google.mlkit.nl.translate.Translation
import com.google.mlkit.nl.translate.Translator
import com.google.mlkit.nl.translate.TranslatorOptions
import com.poppy.bridge.generated.Language
import kotlin.coroutines.resume
import kotlin.coroutines.resumeWithException
import kotlinx.coroutines.suspendCancellableCoroutine

data class SentenceTranslationResult(
    val text: String,
    val engineLabel: String,
)

/**
 * On-device sentence translation on Android via Google ML Kit (`ar`, `de`, `fa` → `en`).
 * Downloads the compact (~30 MB) on-device translation model automatically on first use,
 * then translates completely offline.
 */
class OnDeviceTranslationService {
    private val translators = mutableMapOf<Language, Translator>()
    private val readyLanguages = mutableSetOf<Language>()

    suspend fun translate(sentence: String, sourceLanguage: Language): SentenceTranslationResult {
        val trimmed = sentence.trim()
        if (trimmed.isEmpty()) return SentenceTranslationResult("", "ML Kit On-Device")

        val mlLang = when (sourceLanguage) {
            Language.AR -> TranslateLanguage.ARABIC
            Language.DE -> TranslateLanguage.GERMAN
            Language.FA -> TranslateLanguage.PERSIAN
        }
        val translator = synchronized(translators) {
            translators.getOrPut(sourceLanguage) {
                Translation.getClient(
                    TranslatorOptions.Builder()
                        .setSourceLanguage(mlLang)
                        .setTargetLanguage(TranslateLanguage.ENGLISH)
                        .build(),
                )
            }
        }

        val isReady = synchronized(readyLanguages) { sourceLanguage in readyLanguages }
        if (!isReady) {
            val conditions = DownloadConditions.Builder().build()
            awaitTask(translator.downloadModelIfNeeded(conditions))
            synchronized(readyLanguages) { readyLanguages.add(sourceLanguage) }
        }
        val translated = awaitTask(translator.translate(trimmed))
        return SentenceTranslationResult(
            text = translated,
            engineLabel = "ML Kit On-Device Translation",
        )
    }

    private suspend fun <T> awaitTask(task: com.google.android.gms.tasks.Task<T>): T =
        suspendCancellableCoroutine { cont ->
            task
                .addOnSuccessListener { result ->
                    if (cont.isActive) cont.resume(result)
                }
                .addOnFailureListener { err ->
                    if (cont.isActive) cont.resumeWithException(err)
                }
        }
}
