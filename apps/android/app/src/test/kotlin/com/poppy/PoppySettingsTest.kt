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
            popupDelayMs = -100,
            maxParses = 99,
            defaultLanguage = Language.AR,
            showUniMorphTags = false,
            showLatency = false,
        )
        val clean = raw.normalized()
        assertEquals(PoppySettings.MIN_POPUP_DELAY_MS, clean.popupDelayMs)
        assertEquals(PoppySettings.MAX_MAX_PARSES, clean.maxParses)
        assertEquals(Language.AR, clean.defaultLanguage)
        assertEquals(false, clean.showUniMorphTags)
        assertEquals(false, clean.showLatency)

        val tooHighDelay = PoppySettings(popupDelayMs = 5000, maxParses = 0).normalized()
        assertEquals(PoppySettings.MAX_POPUP_DELAY_MS, tooHighDelay.popupDelayMs)
        assertEquals(PoppySettings.MIN_MAX_PARSES, tooHighDelay.maxParses)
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
            Language.HE,
            Language.HI,
            Language.AZ,
            Language.SD,
            Language.PA,
            Language.BN,
            Language.TR,
        )) {
            val encoded = PoppyPreferences.encodeLanguage(lang)
            val decoded = PoppyPreferences.decodeLanguage(encoded)
            assertEquals(lang, decoded)
        }
    }
}
