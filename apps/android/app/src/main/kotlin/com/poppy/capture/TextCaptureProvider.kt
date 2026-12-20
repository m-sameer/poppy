package com.poppy.capture

import android.content.Intent

/**
 * Normalized text capture payload passed from any OS capture source into the lookup UI
 * (`SPEC.md §8.2`).
 *
 * @property surface The selected token to analyze (outer punctuation and whitespace trimmed).
 * @property context Optional surrounding sentence or multi-word selection for disambiguation.
 */
data class CapturedText(
    val surface: String,
    val context: String? = null,
)

/**
 * Abstraction over OS text-capture mechanisms (`SPEC.md §8.2`).
 *
 * Phase 5 implements [ProcessTextCaptureProvider] (zero-permission `ACTION_PROCESS_TEXT`).
 * Future optional capture sources (such as [AccessibilityCaptureProvider]) plug into the
 * exact same interface without modifying `MorphBottomSheet` or `MorphEngineBridge`.
 */
interface TextCaptureProvider {
    fun capture(): CapturedText?
}

/**
 * Pure-Kotlin selection trimmer for raw OS text selections.
 * Strips outer whitespace and boundary punctuation while preserving letters, combining
 * marks (e.g. Arabic/Urdu diacritics and ezafe kasra), and ZWNJ (`U+200C`).
 * Contains zero morphological rules.
 */
object SelectionTrimmer {
    private const val ZWNJ = '\u200C'

    fun fromRawSelection(raw: CharSequence?): CapturedText? {
        val trimmed = raw?.toString()?.trim()?.takeIf { it.isNotEmpty() } ?: return null

        // Split on whitespace to check if the user selected a single token or a phrase.
        val tokens = trimmed.split(Regex("\\s+")).filter { it.isNotEmpty() }
        if (tokens.isEmpty()) return null

        val primaryToken = tokens.firstNotNullOfOrNull { stripBoundaryPunctuation(it) } ?: return null
        val context = if (tokens.size > 1) trimmed else null
        return CapturedText(surface = primaryToken, context = context)
    }

    internal fun stripBoundaryPunctuation(token: String): String? {
        var start = 0
        var end = token.length
        while (start < end && isBoundaryNoise(token[start])) {
            start++
        }
        while (end > start && isBoundaryNoise(token[end - 1])) {
            end--
        }
        return if (start < end) token.substring(start, end) else null
    }

    private fun isBoundaryNoise(ch: Char): Boolean {
        if (ch == ZWNJ) return false
        val type = Character.getType(ch)
        if (type == Character.NON_SPACING_MARK.toInt() ||
            type == Character.COMBINING_SPACING_MARK.toInt() ||
            type == Character.ENCLOSING_MARK.toInt()
        ) {
            return false
        }
        return !ch.isLetterOrDigit()
    }
}

/**
 * Zero-permission capture provider backed by Android's `ACTION_PROCESS_TEXT` intent
 * (`SPEC.md §8.2`).
 */
class ProcessTextCaptureProvider(
    private val intent: Intent,
) : TextCaptureProvider {
    override fun capture(): CapturedText? {
        if (intent.action != Intent.ACTION_PROCESS_TEXT) {
            return null
        }
        val selected = intent.getCharSequenceExtra(Intent.EXTRA_PROCESS_TEXT)
        return SelectionTrimmer.fromRawSelection(selected)
    }
}

/**
 * Architectural hook for a future optional Android `AccessibilityService` capture source
 * (`SPEC.md §8.2`, `ROADMAP.md` Phase 5).
 *
 * When implemented in a future release, this provider will read the focused
 * `AccessibilityNodeInfo` selection range and surrounding sentence context and return a
 * [CapturedText] with both `surface` and `context`, plugging directly into the existing
 * lookup flow without modifying `MorphBottomSheet` or `MorphEngineBridge`.
 */
class AccessibilityCaptureProvider(
    private val nodeTextSupplier: () -> CapturedText? = { null },
) : TextCaptureProvider {
    override fun capture(): CapturedText? = nodeTextSupplier()
}
