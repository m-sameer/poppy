package com.poppy.settings

import android.content.Context
import android.content.SharedPreferences
import com.poppy.bridge.generated.Language

/**
 * Immutable snapshot of user-configurable Poppy preferences on Android.
 */
data class PoppySettings(
    val maxParses: Int = DEFAULT_MAX_PARSES,
    val defaultLanguage: Language? = null,
    val showUniMorphTags: Boolean = true,
) {
    fun normalized(): PoppySettings = copy(
        maxParses = maxParses.coerceIn(MIN_MAX_PARSES, MAX_MAX_PARSES),
    )

    companion object {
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
        val maxParses = prefs.getInt(KEY_MAX_PARSES, PoppySettings.DEFAULT_MAX_PARSES)
        val langCode = prefs.getString(KEY_DEFAULT_LANGUAGE, null)
        val showTags = prefs.getBoolean(KEY_SHOW_UNIMORPH_TAGS, true)

        return PoppySettings(
            maxParses = maxParses,
            defaultLanguage = decodeLanguage(langCode),
            showUniMorphTags = showTags,
        ).normalized()
    }

    fun save(settings: PoppySettings): PoppySettings {
        val clean = settings.normalized()
        prefs.edit()
            .putInt(KEY_MAX_PARSES, clean.maxParses)
            .putString(KEY_DEFAULT_LANGUAGE, encodeLanguage(clean.defaultLanguage))
            .putBoolean(KEY_SHOW_UNIMORPH_TAGS, clean.showUniMorphTags)
            .apply()
        return clean
    }

    fun reset(): PoppySettings = save(PoppySettings())

    companion object {
        private const val PREFS_NAME = "poppy_settings"
        private const val KEY_MAX_PARSES = "max_parses"
        private const val KEY_DEFAULT_LANGUAGE = "default_language"
        private const val KEY_SHOW_UNIMORPH_TAGS = "show_unimorph_tags"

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
        }

        internal fun decodeLanguage(code: String?): Language? = when (code?.lowercase()) {
            "de" -> Language.DE
            "en" -> Language.EN
            "ar" -> Language.AR
            "fa" -> Language.FA
            "ur" -> Language.UR
            else -> null
        }
    }
}
