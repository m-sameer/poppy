package com.poppy

import com.poppy.bridge.generated.Language
import com.poppy.settings.PoppyPreferences
import com.poppy.settings.PoppySettings
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class PoppySettingsTest {

    @Test
    fun normalizedClampsOutOfRangeValues() {
        val raw = PoppySettings(
            maxParses = 99,
            defaultLanguage = Language.AR,
            showUniMorphTags = false,
        )
        val clean = raw.normalized()
        assertEquals(PoppySettings.MAX_MAX_PARSES, clean.maxParses)
        assertEquals(Language.AR, clean.defaultLanguage)
        assertEquals(false, clean.showUniMorphTags)

        assertEquals(PoppySettings.MIN_MAX_PARSES, PoppySettings(maxParses = 0).normalized().maxParses)
    }

    @Test
    fun languageEncodeDecodeRoundTripsAllSupportedLanguages() {
        assertNull(PoppyPreferences.encodeLanguage(null))
        assertNull(PoppyPreferences.decodeLanguage(null))
        assertNull(PoppyPreferences.decodeLanguage("unknown"))

        for (lang in listOf(
            Language.DE,
            Language.EN,
            Language.AR,
            Language.FA,
            Language.UR,
        )) {
            val encoded = PoppyPreferences.encodeLanguage(lang)
            val decoded = PoppyPreferences.decodeLanguage(encoded)
            assertEquals(lang, decoded)
        }
    }
}
