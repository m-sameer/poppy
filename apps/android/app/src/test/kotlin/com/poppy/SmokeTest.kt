package com.poppy

import com.poppy.bridge.MorphEngineBridge
import com.poppy.bridge.generated.Language
import com.poppy.bridge.generated.MorphException
import com.poppy.bridge.generated.MorphemeType
import com.poppy.bridge.generated.Script
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Assert.fail
import org.junit.Test
import java.io.File

class SmokeTest {
    private fun resolvePacksDir(): String {
        val fromProp = System.getProperty("poppy.packs.dir")
        if (!fromProp.isNullOrBlank() && File(fromProp).isDirectory) {
            return fromProp
        }
        var cur = File(System.getProperty("user.dir") ?: ".")
        repeat(5) {
            val candidate = File(cur, "packs")
            if (candidate.isDirectory) {
                return candidate.absolutePath
            }
            cur = cur.parentFile ?: return@repeat
        }
        error("Could not locate packs directory from ${System.getProperty("user.dir")}")
    }

    @Test
    fun loadsGermanAndArabicPacksAndAnalyzesOffline() {
        MorphEngineBridge(resolvePacksDir()).use { bridge ->
            val languages = bridge.loadedPacks().map { it.language }.toSet()
            assertTrue("Expected de.pack to be loaded", languages.contains(Language.DE))
            assertTrue("Expected ar.pack to be loaded", languages.contains(Language.AR))

            // German recursive compound with Fugenlaute
            val deResponse = bridge.analyzeWithContext(
                surface = "Arbeitsvertragsrecht",
                contextSentence = "Das Arbeitsvertragsrecht regelt die Beziehungen zwischen Arbeitgeber und Arbeitnehmer.",
                cursorUtf16Offset = 4u,
                languageHint = Language.DE,
                maxParses = 5u,
            )
            assertEquals(Script.LATIN, deResponse.detectedScript)
            assertFalse("Expected German parses", deResponse.parses.isEmpty())
            val topDe = deResponse.parses.first()
            assertEquals(Language.DE, topDe.language)
            assertEquals("Arbeitsvertragsrecht", topDe.lemma)
            assertTrue(
                "Expected -s- Fugenlaut chip in German compound",
                topDe.morphemes.any { it.morphemeType == MorphemeType.LINKING_ELEMENT && it.surface == "s" },
            )
            assertTrue(topDe.morphemes.size >= 5)

            // Arabic stacked proclitics + non-concatenative root & pattern + enclitic
            val arResponse = bridge.analyzeWithContext(
                surface = "وبكتابهم",
                contextSentence = "قرأ الطلاب وبكتابهم الجديد.",
                cursorUtf16Offset = null,
                languageHint = Language.AR,
                maxParses = 5u,
            )
            assertEquals(Script.ARABIC, arResponse.detectedScript)
            assertFalse("Expected Arabic parses", arResponse.parses.isEmpty())
            val topAr = arResponse.parses.first()
            assertEquals(Language.AR, topAr.language)
            assertEquals("ك-ت-ب", topAr.root)
            assertTrue(
                "Expected Arabic proclitic chips",
                topAr.morphemes.any { it.morphemeType == MorphemeType.PROCLITIC },
            )
            assertTrue(
                "Expected non-concatenative Root chip",
                topAr.morphemes.any { it.morphemeType == MorphemeType.ROOT && it.isNonConcatenative },
            )
            assertTrue(
                "Expected non-concatenative Pattern chip",
                topAr.morphemes.any { it.morphemeType == MorphemeType.PATTERN && it.isNonConcatenative },
            )
            assertTrue(
                "Expected Arabic enclitic chip",
                topAr.morphemes.any { it.morphemeType == MorphemeType.ENCLITIC },
            )
        }
    }

    @Test
    fun invalidPacksDirectoryThrowsTypedMorphException() {
        try {
            MorphEngineBridge("/nonexistent/poppy/packs").use {}
            fail("Expected MorphException.PackNotFound")
        } catch (_: MorphException.PackNotFound) {
            // Expected typed UniFFI error
        }
    }
}
