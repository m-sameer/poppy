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

// Blue marks what can be tapped and how words are linked; red marks the current word.
private val PoppyLightColorScheme = lightColorScheme(
    primary = Color(0xFF1F4E8C),
    onPrimary = Color.White,
    primaryContainer = Color(0xFFD9E5F5),
    onPrimaryContainer = Color(0xFF163A69),
    secondary = Color(0xFF1F4E8C),
    onSecondary = Color.White,
    secondaryContainer = Color(0xFFD9E5F5),
    onSecondaryContainer = Color(0xFF163A69),
    tertiary = Color(0xFFB3261E),
    onTertiary = Color.White,
    background = Color.White,
    onBackground = Color(0xFF16181D),
    surface = Color.White,
    onSurface = Color(0xFF16181D),
    surfaceVariant = Color(0xFFF1F3F6),
    surfaceContainerHighest = Color(0xFFF1F3F6),
    onSurfaceVariant = Color(0xFF565D69),
    outline = Color(0xFF8A93A1),
    outlineVariant = Color(0xFFD5D9E0),
    scrim = Color.Black,
)

private val PoppyDarkColorScheme = darkColorScheme(
    primary = Color(0xFF9CC2F5),
    onPrimary = Color(0xFF0B2342),
    primaryContainer = Color(0xFF24446F),
    onPrimaryContainer = Color(0xFFD9E5F5),
    secondary = Color(0xFF9CC2F5),
    onSecondary = Color(0xFF0B2342),
    secondaryContainer = Color(0xFF24446F),
    onSecondaryContainer = Color(0xFFD9E5F5),
    tertiary = Color(0xFFFF9B90),
    onTertiary = Color(0xFF3B0906),
    background = Color(0xFF14161A),
    onBackground = Color(0xFFF1F3F6),
    surface = Color(0xFF14161A),
    onSurface = Color(0xFFF1F3F6),
    surfaceVariant = Color(0xFF20242B),
    surfaceContainerHighest = Color(0xFF20242B),
    onSurfaceVariant = Color(0xFFABB2BE),
    outline = Color(0xFF7A8392),
    outlineVariant = Color(0xFF343A44),
    scrim = Color.Black,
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

    fun fontFamilyFor(language: Language): FontFamily = when (language) {
        Language.UR -> urduFontFamily
        Language.AR -> arabicFontFamily
        Language.FA -> persianFontFamily
        Language.DE, Language.EN -> FontFamily.Serif
    }
}
