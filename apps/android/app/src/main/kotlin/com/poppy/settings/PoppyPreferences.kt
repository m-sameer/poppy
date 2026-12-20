package com.poppy.settings

import android.content.Context
import android.content.SharedPreferences
import com.poppy.bridge.generated.Language

/**
 * Immutable snapshot of user-configurable Poppy preferences on Android.
 */
data class PoppySettings(
    val popupDelayMs: Int = DEFAULT_POPUP_DELAY_MS,
    val maxParses: Int = DEFAULT_MAX_PARSES,
    val defaultLanguage: Language? = null,
    val showUniMorphTags: Boolean = true,
    val showLatency: Boolean = true,
) {
    fun normalized(): PoppySettings = copy(
        popupDelayMs = popupDelayMs.coerceIn(MIN_POPUP_DELAY_MS, MAX_POPUP_DELAY_MS),
        maxParses = maxParses.coerceIn(MIN_MAX_PARSES, MAX_MAX_PARSES),
    )

    companion object {
        const val MIN_POPUP_DELAY_MS = 0
        const val MAX_POPUP_DELAY_MS = 1000
        const val DEFAULT_POPUP_DELAY_MS = 0

        const val MIN_MAX_PARSES = 1
        const val MAX_MAX_PARSES = 10
        const val DEFAULT_MAX_PARSES = 5
    }
}

/**
 * Persistent `SharedPreferences`-backed store for [PoppySettings].
 */
class PoppyPreferences(
    private val prefs: SharedPreferences,
) {
    fun load(): PoppySettings {
        val delayMs = prefs.getInt(KEY_POPUP_DELAY_MS, PoppySettings.DEFAULT_POPUP_DELAY_MS)
        val maxParses = prefs.getInt(KEY_MAX_PARSES, PoppySettings.DEFAULT_MAX_PARSES)
        val langCode = prefs.getString(KEY_DEFAULT_LANGUAGE, null)
        val showTags = prefs.getBoolean(KEY_SHOW_UNIMORPH_TAGS, true)
        val showLatency = prefs.getBoolean(KEY_SHOW_LATENCY, true)

        return PoppySettings(
            popupDelayMs = delayMs,
            maxParses = maxParses,
            defaultLanguage = decodeLanguage(langCode),
            showUniMorphTags = showTags,
            showLatency = showLatency,
        ).normalized()
    }

    fun save(settings: PoppySettings): PoppySettings {
        val clean = settings.normalized()
        prefs.edit()
            .putInt(KEY_POPUP_DELAY_MS, clean.popupDelayMs)
            .putInt(KEY_MAX_PARSES, clean.maxParses)
            .putString(KEY_DEFAULT_LANGUAGE, encodeLanguage(clean.defaultLanguage))
            .putBoolean(KEY_SHOW_UNIMORPH_TAGS, clean.showUniMorphTags)
            .putBoolean(KEY_SHOW_LATENCY, clean.showLatency)
            .apply()
        return clean
    }

    fun reset(): PoppySettings = save(PoppySettings())

    companion object {
        private const val PREFS_NAME = "poppy_settings"
        private const val KEY_POPUP_DELAY_MS = "popup_delay_ms"
        private const val KEY_MAX_PARSES = "max_parses"
        private const val KEY_DEFAULT_LANGUAGE = "default_language"
        private const val KEY_SHOW_UNIMORPH_TAGS = "show_unimorph_tags"
        private const val KEY_SHOW_LATENCY = "show_latency"

        fun forContext(context: Context): PoppyPreferences {
            val shared = context.applicationContext.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
            return PoppyPreferences(shared)
        }

        internal fun encodeLanguage(language: Language?): String? = when (language) {
            null -> null
            Language.DE -> "de"
            Language.EN -> "en"
            Language.AR -> "ar"
            Language.FA -> "fa"
            Language.UR -> "ur"
            Language.HE -> "he"
            Language.HI -> "hi"
            Language.BN -> "bn"
            Language.PA -> "pa"
            Language.SD -> "sd"
            Language.TR -> "tr"
            Language.AZ -> "az"
        }

        internal fun decodeLanguage(code: String?): Language? = when (code?.lowercase()) {
            "de" -> Language.DE
            "en" -> Language.EN
            "ar" -> Language.AR
            "fa" -> Language.FA
            "ur" -> Language.UR
            "he" -> Language.HE
            "hi" -> Language.HI
            "bn" -> Language.BN
            "pa" -> Language.PA
            "sd" -> Language.SD
            "tr" -> Language.TR
            "az" -> Language.AZ
            else -> null
        }
    }
}
