package com.poppy.ui

import androidx.compose.ui.unit.LayoutDirection
import com.poppy.bridge.generated.Language
import com.poppy.bridge.generated.Morpheme
import com.poppy.bridge.generated.MorphemeType
import com.poppy.bridge.generated.PartOfSpeech

/**
 * Unicode BiDi isolation & script typography helpers (`SPEC.md §8.3`, `AGENTS.md §6.2`).
 * Pure Kotlin (plus Compose `LayoutDirection`) so all rules are directly unit-testable on JVM.
 */
object BiDiFormatting {
    /** Unicode First-Strong Isolate (`U+2068`). */
    const val FSI: String = "\u2068"

    /** Unicode Pop Directional Isolate (`U+2069`). */
    const val PDI: String = "\u2069"

    /** Wraps any morpheme surface or mixed-script token in `U+2068 ... U+2069`. */
    fun isolate(text: String): String = "$FSI$text$PDI"

    /** Checks whether [surface] contains any Perso-Arabic script codepoints. */
    fun containsPersoArabic(surface: String?): Boolean {
        if (surface.isNullOrEmpty()) return false
        return surface.any { ch ->
            val cp = ch.code
            cp in 0x0600..0x06FF ||
                cp in 0x0750..0x077F ||
                cp in 0x08A0..0x08FF ||
                cp in 0xFB50..0xFDFF ||
                cp in 0xFE70..0xFEFF
        }
    }

    /** Returns the required chip-row layout direction for a target language and optional surface (`SPEC.md §8.3.1`). */
    fun layoutDirectionFor(language: Language, surface: String? = null): LayoutDirection = when (language) {
        Language.AR, Language.FA, Language.UR, Language.HE, Language.SD -> LayoutDirection.Rtl
        Language.PA -> if (containsPersoArabic(surface)) LayoutDirection.Rtl else LayoutDirection.Ltr
        Language.DE, Language.EN, Language.HI, Language.BN, Language.TR, Language.AZ -> LayoutDirection.Ltr
    }

    fun isRtl(language: Language, surface: String? = null): Boolean =
        layoutDirectionFor(language, surface) == LayoutDirection.Rtl

    /** Line-height multiplier per `SPEC.md §8.3.5` (prevents Nastaliq/Arabic/niqqud/matras clipping). */
    fun lineHeightMultiplierFor(language: Language, surface: String? = null): Float = when (language) {
        Language.UR -> 1.6f
        Language.PA -> if (containsPersoArabic(surface)) 1.6f else 1.4f
        Language.AR, Language.FA, Language.SD -> 1.4f
        Language.HE -> 1.3f
        Language.HI, Language.BN -> 1.4f
        Language.DE, Language.EN, Language.TR, Language.AZ -> 1.2f
    }

    fun languageBadgeCode(language: Language): String = when (language) {
        Language.DE -> "DE"
        Language.EN -> "EN"
        Language.AR -> "AR"
        Language.FA -> "FA"
        Language.UR -> "UR"
        Language.HE -> "HE"
        Language.HI -> "HI"
        Language.BN -> "BN"
        Language.PA -> "PA"
        Language.SD -> "SD"
        Language.TR -> "TR"
        Language.AZ -> "AZ"
    }

    fun languageDisplayName(language: Language): String = when (language) {
        Language.DE -> "German"
        Language.EN -> "English"
        Language.AR -> "Arabic"
        Language.FA -> "Persian"
        Language.UR -> "Urdu"
        Language.HE -> "Hebrew"
        Language.HI -> "Hindi"
        Language.BN -> "Bengali"
        Language.PA -> "Punjabi"
        Language.SD -> "Sindhi"
        Language.TR -> "Turkish"
        Language.AZ -> "Azerbaijani"
    }

    fun posShortName(pos: PartOfSpeech): String = when (pos) {
        PartOfSpeech.NOUN -> "NOUN"
        PartOfSpeech.VERB -> "VERB"
        PartOfSpeech.ADJ -> "ADJ"
        PartOfSpeech.ADV -> "ADV"
        PartOfSpeech.PRON -> "PRON"
        PartOfSpeech.ADP -> "ADP"
        PartOfSpeech.CONJ -> "CONJ"
        PartOfSpeech.PART -> "PART"
        PartOfSpeech.DET -> "DET"
        PartOfSpeech.NUM -> "NUM"
        PartOfSpeech.PROPN -> "PROPN"
        PartOfSpeech.INTJ -> "INTJ"
        PartOfSpeech.AUX -> "AUX"
        PartOfSpeech.UNKNOWN -> "UNK"
    }

    fun formatLatency(elapsedUs: ULong): String {
        val us = elapsedUs.toLong()
        return if (us < 1000L) {
            "$us µs"
        } else {
            String.format(java.util.Locale.US, "%.1f ms", us / 1000.0)
        }
    }
}

/**
 * Visual slot inside `MorphemeChipRow`. Adjacent non-concatenative `Root` + `Pattern`
 * morphemes are grouped into a single vertical stacked slot (`SPEC.md §8.3.4`).
 */
sealed class MorphemeChipSlot {
    data class Single(val morpheme: Morpheme) : MorphemeChipSlot()
    data class StackedRootPattern(
        val root: Morpheme,
        val pattern: Morpheme,
    ) : MorphemeChipSlot()
}

object MorphemeChipLayout {
    /**
     * Groups morphemes into ordered logical visual slots.
     * In RTL languages (`ar`, `fa`, `ur`), Compose's `LocalLayoutDirection provides LayoutDirection.Rtl`
     * renders slot index 0 on the right and the last slot on the left.
     */
    fun buildSlots(morphemes: List<Morpheme>): List<MorphemeChipSlot> {
        val slots = mutableListOf<MorphemeChipSlot>()
        var idx = 0
        while (idx < morphemes.size) {
            val current = morphemes[idx]
            if (idx + 1 < morphemes.size) {
                val next = morphemes[idx + 1]
                if (current.morphemeType == MorphemeType.ROOT &&
                    next.morphemeType == MorphemeType.PATTERN
                ) {
                    slots.add(MorphemeChipSlot.StackedRootPattern(root = current, pattern = next))
                    idx += 2
                    continue
                } else if (current.morphemeType == MorphemeType.PATTERN &&
                    next.morphemeType == MorphemeType.ROOT
                ) {
                    slots.add(MorphemeChipSlot.StackedRootPattern(root = next, pattern = current))
                    idx += 2
                    continue
                }
            }
            slots.add(MorphemeChipSlot.Single(current))
            idx += 1
        }
        return slots
    }

    /**
     * Formats the chip's primary surface string with mandatory `U+2068`/`U+2069` BiDi isolation
     * (`SPEC.md §8.3.2`, `AGENTS.md §6.2`).
     */
    fun formattedSurface(morpheme: Morpheme): String = when (morpheme.morphemeType) {
        MorphemeType.ROOT -> "√ ${BiDiFormatting.isolate(morpheme.surface)}"
        MorphemeType.LINKING_ELEMENT -> BiDiFormatting.isolate("-${morpheme.surface}-")
        MorphemeType.ZERO_MORPHEME -> BiDiFormatting.isolate("∅")
        else -> BiDiFormatting.isolate(morpheme.surface)
    }
}
