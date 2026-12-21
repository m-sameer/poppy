package com.poppy.ui

import android.app.Activity
import android.graphics.Typeface
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.SideEffect
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.text.font.FontFamily
import androidx.core.view.WindowCompat
import com.poppy.bridge.generated.Language
import com.poppy.bridge.generated.MorphemeType

private val PoppyLightColorScheme = lightColorScheme(
    primary = Color(0xFF1D4ED8),
    onPrimary = Color.White,
    primaryContainer = Color(0xFFDBEAFE),
    onPrimaryContainer = Color(0xFF1E3A8A),
    secondary = Color(0xFF0F766E),
    onSecondary = Color.White,
    surface = Color(0xFFFCFCFD),
    onSurface = Color(0xFF111827),
    surfaceVariant = Color(0xFFF3F4F6),
    onSurfaceVariant = Color(0xFF4B5563),
    outline = Color(0xFFD1D5DB),
    scrim = Color(0xFF111827),
)

private val PoppyDarkColorScheme = darkColorScheme(
    primary = Color(0xFF60A5FA),
    onPrimary = Color(0xFF0F172A),
    primaryContainer = Color(0xFF1E3A8A),
    onPrimaryContainer = Color(0xFFDBEAFE),
    secondary = Color(0xFF2DD4BF),
    onSecondary = Color(0xFF042F2E),
    surface = Color(0xFF16181D),
    onSurface = Color(0xFFF3F4F6),
    surfaceVariant = Color(0xFF232730),
    onSurfaceVariant = Color(0xFF9CA3AF),
    outline = Color(0xFF374151),
    scrim = Color(0xFF000000),
)

@Composable
fun PoppyTheme(
    darkTheme: Boolean = isSystemInDarkTheme(),
    content: @Composable () -> Unit,
) {
    // Phase 5.1: keep system-bar icon appearance in sync with the active
    // Compose color scheme (edge-to-edge bars are transparent, so light
    // icons are needed on dark surfaces and vice versa). No-op in previews
    // and non-Activity contexts.
    val view = LocalView.current
    val context = LocalContext.current
    if (!view.isInEditMode) {
        SideEffect {
            val window = (context as? Activity)?.window ?: return@SideEffect
            val controller = WindowCompat.getInsetsController(window, view)
            controller.isAppearanceLightStatusBars = !darkTheme
            controller.isAppearanceLightNavigationBars = !darkTheme
            // Bar backgrounds stay transparent (set by enableEdgeToEdge());
            // only the icon appearance flips with the active scheme.
        }
    }

    MaterialTheme(
        colorScheme = if (darkTheme) PoppyDarkColorScheme else PoppyLightColorScheme,
        content = content,
    )
}

/**
 * WCAG AA accessible color palette for morpheme roles (`SPEC.md §8.3.3`).
 */
data class MorphemeChipStyle(
    val background: Color,
    val border: Color,
    val foreground: Color,
    val roleLabel: String,
)

object MorphemeChipPalette {
    fun styleFor(type: MorphemeType, darkTheme: Boolean): MorphemeChipStyle = when (type) {
        MorphemeType.PROCLITIC -> MorphemeChipStyle(
            background = if (darkTheme) Color(0xFF1E3A5F) else Color(0xFFE0ECFF),
            border = if (darkTheme) Color(0xFF60A5FA) else Color(0xFF3B82F6),
            foreground = if (darkTheme) Color(0xFFBFDBFE) else Color(0xFF1D4ED8),
            roleLabel = "PROCL",
        )
        MorphemeType.PREFIX -> MorphemeChipStyle(
            background = if (darkTheme) Color(0xFF1B3354) else Color(0xFFE8F1FF),
            border = if (darkTheme) Color(0xFF60A5FA) else Color(0xFF60A5FA),
            foreground = if (darkTheme) Color(0xFFBFDBFE) else Color(0xFF1E40AF),
            roleLabel = "PREF",
        )
        MorphemeType.STEM -> MorphemeChipStyle(
            background = if (darkTheme) Color(0xFF272B36) else Color(0xFFF3F4F6),
            border = if (darkTheme) Color(0xFF6B7280) else Color(0xFF9CA3AF),
            foreground = if (darkTheme) Color(0xFFF9FAFB) else Color(0xFF111827),
            roleLabel = "STEM",
        )
        MorphemeType.ROOT -> MorphemeChipStyle(
            background = if (darkTheme) Color(0xFF452A0A) else Color(0xFFFEF3C7),
            border = if (darkTheme) Color(0xFFF59E0B) else Color(0xFFD97706),
            foreground = if (darkTheme) Color(0xFFFDE68A) else Color(0xFF92400E),
            roleLabel = "ROOT",
        )
        MorphemeType.PATTERN -> MorphemeChipStyle(
            background = if (darkTheme) Color(0xFF332054) else Color(0xFFEDE9FE),
            border = if (darkTheme) Color(0xFFA78BFA) else Color(0xFF7C3AED),
            foreground = if (darkTheme) Color(0xFFDDD6FE) else Color(0xFF5B21B6),
            roleLabel = "PAT",
        )
        MorphemeType.LINKING_ELEMENT -> MorphemeChipStyle(
            background = if (darkTheme) Color(0xFF262A32) else Color(0xFFE5E7EB),
            border = if (darkTheme) Color(0xFF6B7280) else Color(0xFF9CA3AF),
            foreground = if (darkTheme) Color(0xFFD1D5DB) else Color(0xFF374151),
            roleLabel = "LNK",
        )
        MorphemeType.SUFFIX -> MorphemeChipStyle(
            background = if (darkTheme) Color(0xFF113B38) else Color(0xFFCCFBF1),
            border = if (darkTheme) Color(0xFF2DD4BF) else Color(0xFF0D9488),
            foreground = if (darkTheme) Color(0xFF99F6E4) else Color(0xFF115E59),
            roleLabel = "SUFF",
        )
        MorphemeType.ENCLITIC -> MorphemeChipStyle(
            background = if (darkTheme) Color(0xFF123B26) else Color(0xFFDCFCE7),
            border = if (darkTheme) Color(0xFF4ADE80) else Color(0xFF16A34A),
            foreground = if (darkTheme) Color(0xFFBBF7D0) else Color(0xFF166534),
            roleLabel = "ENCL",
        )
        MorphemeType.ZERO_MORPHEME -> MorphemeChipStyle(
            background = if (darkTheme) Color(0xFF1F2229) else Color(0xFFF3F4F6),
            border = if (darkTheme) Color(0xFF4B5563) else Color(0xFFD1D5DB),
            foreground = if (darkTheme) Color(0xFF9CA3AF) else Color(0xFF4B5563),
            roleLabel = "ZERO",
        )
    }
}

/**
 * Resolves script-appropriate font families per `SPEC.md §8.3.5`:
 * - Arabic prefers `Amiri`, Persian prefers `IranNastaliq`, Urdu prefers
 *   `Mehr Nastaliq` (Web) — each with present-on-device fallbacks
 *   (`Noto Naskh Arabic` / `Noto Nastaliq Urdu`), then the default font.
 */
object ScriptTypography {
    /**
     * First family in [names] actually installed on this device.
     * `Typeface.create` silently returns `Typeface.DEFAULT` for unknown
     * families (and the public API exposes no family-name getter), so
     * reject that singleton — a preferred-but-absent font must never
     * shadow an available fallback.
     */
    private fun typefaceFamily(vararg names: String): FontFamily {
        for (name in names) {
            val created = runCatching { Typeface.create(name, Typeface.NORMAL) }.getOrNull() ?: continue
            if (created !== Typeface.DEFAULT) {
                return FontFamily(created)
            }
        }
        return FontFamily.Default
    }

    private val urduFontFamily: FontFamily by lazy {
        typefaceFamily("Mehr Nastaliq Web", "Mehr Nastaliq", "Noto Nastaliq Urdu")
    }

    private val arabicFontFamily: FontFamily by lazy {
        typefaceFamily("Amiri", "Noto Naskh Arabic")
    }

    private val persianFontFamily: FontFamily by lazy {
        typefaceFamily("IranNastaliq", "Noto Naskh Arabic")
    }

    private val sindhiFontFamily: FontFamily by lazy {
        typefaceFamily("Noto Naskh Arabic")
    }

    fun fontFamilyFor(language: Language): FontFamily = when (language) {
        Language.UR -> urduFontFamily
        Language.AR -> arabicFontFamily
        Language.FA -> persianFontFamily
        Language.SD -> sindhiFontFamily
        Language.DE, Language.EN, Language.HE, Language.HI, Language.BN, Language.PA, Language.TR, Language.AZ -> FontFamily.Default
    }
}
