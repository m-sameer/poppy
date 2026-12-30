package com.poppy.settings

import android.content.Context
import android.content.SharedPreferences
import com.poppy.bridge.generated.Language
import com.poppy.services.ByokProvider
import com.poppy.ui.ArabicFontChoice
import com.poppy.ui.ScriptTypography
import com.poppy.ui.TashkeelMode
import com.poppy.ui.TashkeelPalette

/**
 * Immutable snapshot of user-configurable Poppy preferences on Android.
 */
data class PoppySettings(
    val maxParses: Int = DEFAULT_MAX_PARSES,
    val defaultLanguage: Language? = null,
    val showUniMorphTags: Boolean = true,
    val useLeipzigLabels: Boolean = false,
    val arabicFontChoice: ArabicFontChoice = ArabicFontChoice.AMIRI,
    val tashkeelMode: TashkeelMode = TashkeelMode.FULL,
    val tashkeelPalette: TashkeelPalette = TashkeelPalette.AID_BLUE,
    val bayanVoice: String = "pm2",
    val byokProvider: ByokProvider = ByokProvider.OPENAI,
    val byokModel: String = ByokProvider.OPENAI.defaultModel,
    val byokCustomEndpoint: String = ByokProvider.CUSTOM.defaultEndpoint,
    val autoFetchByok: Boolean = false,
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
 * BYOK API keys are stored separately via Android Keystore (`ByokKeyStore`).
 */
class PoppyPreferences(
    private val prefs: SharedPreferences,
) {
    fun load(): PoppySettings {
        val maxParses = prefs.getInt(KEY_MAX_PARSES, PoppySettings.DEFAULT_MAX_PARSES)
        val langCode = prefs.getString(KEY_DEFAULT_LANGUAGE, null)
        val showTags = prefs.getBoolean(KEY_SHOW_UNIMORPH_TAGS, true)
        val font = ArabicFontChoice.fromId(prefs.getString(KEY_ARABIC_FONT, null))
        val mode = TashkeelMode.fromId(prefs.getString(KEY_TASHKEEL_MODE, null))
        val palette = TashkeelPalette.fromIndex(prefs.getInt(KEY_TASHKEEL_PALETTE, 0))
        val voice = prefs.getString(KEY_BAYAN_VOICE, "pm2") ?: "pm2"
        val provider = ByokProvider.fromId(prefs.getString(KEY_BYOK_PROVIDER, null))
        val model = prefs.getString(KEY_BYOK_MODEL, null) ?: provider.defaultModel
        val endpoint = prefs.getString(KEY_BYOK_ENDPOINT, null) ?: ByokProvider.CUSTOM.defaultEndpoint
        val autoByok = prefs.getBoolean(KEY_AUTO_BYOK, false)
        val useLeipzig = prefs.getBoolean(KEY_USE_LEIPZIG_LABELS, false)

        val settings = PoppySettings(
            maxParses = maxParses,
            defaultLanguage = decodeLanguage(langCode),
            showUniMorphTags = showTags,
            useLeipzigLabels = useLeipzig,
            arabicFontChoice = font,
            tashkeelMode = mode,
            tashkeelPalette = palette,
            bayanVoice = voice,
            byokProvider = provider,
            byokModel = model,
            byokCustomEndpoint = endpoint,
            autoFetchByok = autoByok,
        ).normalized()
        syncTypography(settings)
        return settings
    }

    fun save(settings: PoppySettings): PoppySettings {
        val clean = settings.normalized()
        prefs.edit()
            .putInt(KEY_MAX_PARSES, clean.maxParses)
            .putString(KEY_DEFAULT_LANGUAGE, encodeLanguage(clean.defaultLanguage))
            .putBoolean(KEY_SHOW_UNIMORPH_TAGS, clean.showUniMorphTags)
            .putBoolean(KEY_USE_LEIPZIG_LABELS, clean.useLeipzigLabels)
            .putString(KEY_ARABIC_FONT, clean.arabicFontChoice.id)
            .putString(KEY_TASHKEEL_MODE, clean.tashkeelMode.id)
            .putInt(KEY_TASHKEEL_PALETTE, clean.tashkeelPalette.index)
            .putString(KEY_BAYAN_VOICE, clean.bayanVoice)
            .putString(KEY_BYOK_PROVIDER, clean.byokProvider.id)
            .putString(KEY_BYOK_MODEL, clean.byokModel)
            .putString(KEY_BYOK_ENDPOINT, clean.byokCustomEndpoint)
            .putBoolean(KEY_AUTO_BYOK, clean.autoFetchByok)
            .apply()
        syncTypography(clean)
        return clean
    }

    fun reset(): PoppySettings = save(PoppySettings())

    private fun syncTypography(settings: PoppySettings) {
        ScriptTypography.arabicFontChoice = settings.arabicFontChoice
        ScriptTypography.tashkeelMode = settings.tashkeelMode
        ScriptTypography.tashkeelPalette = settings.tashkeelPalette
    }

    companion object {
        private const val PREFS_NAME = "poppy_settings"
        private const val KEY_MAX_PARSES = "max_parses"
        private const val KEY_DEFAULT_LANGUAGE = "default_language"
        private const val KEY_SHOW_UNIMORPH_TAGS = "show_unimorph_tags"
        private const val KEY_USE_LEIPZIG_LABELS = "use_leipzig_labels"
        private const val KEY_ARABIC_FONT = "arabic_font_choice"
        private const val KEY_TASHKEEL_MODE = "tashkeel_mode"
        private const val KEY_TASHKEEL_PALETTE = "tashkeel_palette"
        private const val KEY_BAYAN_VOICE = "bayan_voice"
        private const val KEY_BYOK_PROVIDER = "byok_provider"
        private const val KEY_BYOK_MODEL = "byok_model"
        private const val KEY_BYOK_ENDPOINT = "byok_endpoint"
        private const val KEY_AUTO_BYOK = "auto_fetch_byok"

        fun forContext(context: Context): PoppyPreferences {
            val shared = context.applicationContext.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
            return PoppyPreferences(shared)
        }

        internal fun encodeLanguage(language: Language?): String? = when (language) {
            null -> null
            Language.DE -> "de"
            Language.AR -> "ar"
            Language.FA -> "fa"
        }

        internal fun decodeLanguage(code: String?): Language? = when (code?.lowercase()) {
            "de" -> Language.DE
            "ar" -> Language.AR
            "fa" -> Language.FA
            else -> null
        }
    }
}
