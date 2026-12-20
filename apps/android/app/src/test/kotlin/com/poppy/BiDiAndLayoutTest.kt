package com.poppy

import androidx.compose.ui.unit.LayoutDirection
import com.poppy.bridge.MorphEngineBridge
import com.poppy.bridge.generated.Language
import com.poppy.bridge.generated.Morpheme
import com.poppy.bridge.generated.MorphemeType
import com.poppy.ui.BiDiFormatting
import com.poppy.ui.MorphemeChipLayout
import com.poppy.ui.MorphemeChipSlot
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File

class BiDiAndLayoutTest {
    private fun resolvePacksDir(): String {
        val fromProp = System.getProperty("poppy.packs.dir")
        if (!fromProp.isNullOrBlank() && File(fromProp).isDirectory) {
            return fromProp
        }
        var cur = File(System.getProperty("user.dir") ?: ".")
        repeat(5) {
            val candidate = File(cur, "packs")
            if (candidate.isDirectory) return candidate.absolutePath
            cur = cur.parentFile ?: return@repeat
        }
        error("Could not locate packs directory from ${System.getProperty("user.dir")}")
    }

    @Test
    fun enforcesBidiIsolationAndLanguageDirections() {
        assertEquals("\u2068ك-ت-ب\u2069", BiDiFormatting.isolate("ك-ت-ب"))
        assertEquals(LayoutDirection.Ltr, BiDiFormatting.layoutDirectionFor(Language.DE))
        assertEquals(LayoutDirection.Ltr, BiDiFormatting.layoutDirectionFor(Language.EN))
        assertEquals(LayoutDirection.Rtl, BiDiFormatting.layoutDirectionFor(Language.AR))
        assertEquals(LayoutDirection.Rtl, BiDiFormatting.layoutDirectionFor(Language.FA))
        assertEquals(LayoutDirection.Rtl, BiDiFormatting.layoutDirectionFor(Language.UR))

        assertEquals(1.6f, BiDiFormatting.lineHeightMultiplierFor(Language.UR), 0.001f)
        assertEquals(1.4f, BiDiFormatting.lineHeightMultiplierFor(Language.AR), 0.001f)
        assertEquals(1.4f, BiDiFormatting.lineHeightMultiplierFor(Language.FA), 0.001f)
        assertEquals(1.3f, BiDiFormatting.lineHeightMultiplierFor(Language.HE), 0.001f)
        assertEquals(1.4f, BiDiFormatting.lineHeightMultiplierFor(Language.HI), 0.001f)
        assertEquals(1.4f, BiDiFormatting.lineHeightMultiplierFor(Language.BN), 0.001f)
        assertEquals(1.2f, BiDiFormatting.lineHeightMultiplierFor(Language.DE), 0.001f)

        // Punjabi dual-script: Gurmukhi LTR (1.4x) vs Shahmukhi RTL (1.6x)
        assertEquals(LayoutDirection.Ltr, BiDiFormatting.layoutDirectionFor(Language.PA, "ਕਿਤਾਬ"))
        assertEquals(1.4f, BiDiFormatting.lineHeightMultiplierFor(Language.PA, "ਕਿਤਾਬ"), 0.001f)
        assertEquals(LayoutDirection.Rtl, BiDiFormatting.layoutDirectionFor(Language.PA, "کتاب"))
        assertEquals(1.6f, BiDiFormatting.lineHeightMultiplierFor(Language.PA, "کتاب"), 0.001f)
    }

    @Test
    fun formatsSpecialMorphemeSurfacesWithFsiPdi() {
        val root = Morpheme(
            morphemeType = MorphemeType.ROOT,
            surface = "ك-ت-ب",
            citation = "ك-ت-ب",
            gloss = "writing",
            span = null,
            isNonConcatenative = true,
            features = emptyList(),
        )
        val link = Morpheme(
            morphemeType = MorphemeType.LINKING_ELEMENT,
            surface = "s",
            citation = "-s-",
            gloss = "Fugenlaut",
            span = null,
            isNonConcatenative = false,
            features = listOf("LNK"),
        )
        val zero = Morpheme(
            morphemeType = MorphemeType.ZERO_MORPHEME,
            surface = "",
            citation = null,
            gloss = "SG",
            span = null,
            isNonConcatenative = false,
            features = listOf("SG"),
        )

        assertEquals("√ \u2068ك-ت-ب\u2069", MorphemeChipLayout.formattedSurface(root))
        assertEquals("\u2068-s-\u2069", MorphemeChipLayout.formattedSurface(link))
        assertEquals("\u2068∅\u2069", MorphemeChipLayout.formattedSurface(zero))
    }

    @Test
    fun buildsLtrSlotsForGermanCompoundAndRtlStackedSlotsForArabic() {
        MorphEngineBridge(resolvePacksDir()).use { bridge ->
            // German LTR compound: Arbeitsvertragsrecht
            val deResp = bridge.analyze("Arbeitsvertragsrecht", Language.DE, 5u)
            val topDe = deResp.parses.first()
            assertFalse(BiDiFormatting.isRtl(topDe.language))
            val deSlots = MorphemeChipLayout.buildSlots(topDe.morphemes)
            assertTrue("Expected at least 5 linear slots for German compound", deSlots.size >= 5)
            assertTrue("German compound should have only single slots", deSlots.all { it is MorphemeChipSlot.Single })
            for (m in topDe.morphemes) {
                val formatted = MorphemeChipLayout.formattedSurface(m)
                assertTrue("Expected FSI isolate in $formatted", formatted.contains(BiDiFormatting.FSI))
                assertTrue("Expected PDI isolate in $formatted", formatted.contains(BiDiFormatting.PDI))
            }

            // Arabic RTL stacked proclitics + Root/Pattern + enclitic: وبكتابهم
            val arResp = bridge.analyze("وبكتابهم", Language.AR, 5u)
            val topAr = arResp.parses.first()
            assertTrue(BiDiFormatting.isRtl(topAr.language))
            val arSlots = MorphemeChipLayout.buildSlots(topAr.morphemes)
            val stacked = arSlots.filterIsInstance<MorphemeChipSlot.StackedRootPattern>()
            assertEquals("Expected one stacked Root+Pattern slot", 1, stacked.size)
            assertEquals("ك-ت-ب", stacked.first().root.surface)
            assertTrue(
                "Root surface must be wrapped with √ and BiDi isolates",
                MorphemeChipLayout.formattedSurface(stacked.first().root).startsWith("√ \u2068"),
            )
            assertTrue(
                "First RTL slot should be a proclitic",
                (arSlots.first() as? MorphemeChipSlot.Single)?.morpheme?.morphemeType == MorphemeType.PROCLITIC,
            )
            assertTrue(
                "Last RTL slot should be an enclitic",
                (arSlots.last() as? MorphemeChipSlot.Single)?.morpheme?.morphemeType == MorphemeType.ENCLITIC,
            )
        }
    }
}
