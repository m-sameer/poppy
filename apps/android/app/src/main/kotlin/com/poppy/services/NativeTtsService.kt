package com.poppy.services

import android.content.Context
import android.speech.tts.TextToSpeech
import android.speech.tts.UtteranceProgressListener
import com.poppy.bridge.generated.Language
import java.util.Locale
import java.util.UUID

/**
 * Offline Android system TTS (`TextToSpeech`) for German (`de-DE`) and Persian (`fa-IR`)
 * so German and Persian have audio pronunciation parity with Arabic's Bayan TTS.
 */
class NativeTtsService(private val context: Context) {
    private val lock = Any()
    private var tts: TextToSpeech? = null
    private var ready = false
    private var pending: Triple<String, Language, () -> Unit>? = null
    private var activeCallback: (() -> Unit)? = null

    fun speak(text: String, language: Language, onComplete: () -> Unit) {
        val trimmed = text.trim()
        if (trimmed.isEmpty()) {
            onComplete()
            return
        }
        synchronized(lock) {
            if (tts == null) {
                pending = Triple(trimmed, language, onComplete)
                tts = TextToSpeech(context.applicationContext) { status ->
                    synchronized(lock) {
                        ready = (status == TextToSpeech.SUCCESS)
                        val p = pending
                        pending = null
                        if (ready && p != null) {
                            speakLocked(p.first, p.second, p.third)
                        } else if (p != null) {
                            p.third()
                        }
                    }
                }.also { engine ->
                    engine.setOnUtteranceProgressListener(object : UtteranceProgressListener() {
                        override fun onStart(utteranceId: String?) {}

                        override fun onDone(utteranceId: String?) = finishActive()

                        @Deprecated("Deprecated in Android API")
                        override fun onError(utteranceId: String?) = finishActive()
                    })
                }
                return
            }
            if (!ready) {
                pending = Triple(trimmed, language, onComplete)
                return
            }
            speakLocked(trimmed, language, onComplete)
        }
    }

    fun stop() {
        val cb: (() -> Unit)?
        synchronized(lock) {
            pending = null
            tts?.stop()
            cb = activeCallback
            activeCallback = null
        }
        cb?.invoke()
    }

    private fun finishActive() {
        val cb: (() -> Unit)?
        synchronized(lock) {
            cb = activeCallback
            activeCallback = null
        }
        cb?.invoke()
    }

    private fun speakLocked(text: String, language: Language, onComplete: () -> Unit) {
        val engine = tts ?: run {
            onComplete()
            return
        }
        activeCallback?.invoke()
        activeCallback = onComplete
        val locale = when (language) {
            Language.DE -> Locale.GERMAN
            Language.FA -> Locale("fa", "IR")
            Language.AR -> Locale("ar", "SA")
        }
        engine.language = locale
        engine.setSpeechRate(0.95f)
        engine.speak(text, TextToSpeech.QUEUE_FLUSH, null, UUID.randomUUID().toString())
    }
}
