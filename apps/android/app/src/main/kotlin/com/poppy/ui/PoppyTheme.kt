package com.poppy.ui

import android.app.Activity
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.SideEffect
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.core.view.WindowCompat
import androidx.compose.ui.unit.em
import com.poppy.R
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
 * Fonts of the studied languages (`SPEC.md §8.3`): Amiri for Arabic, IranNastaliq for
 * Persian, Gulzar for Urdu. They ship with the app, from `assets/fonts/`.
 */
object ScriptTypography {
    private val arabic = FontFamily(
        Font(R.font.amiri_regular, FontWeight.Normal),
        Font(R.font.amiri_bold, FontWeight.Bold),
    )
    private val persian = FontFamily(Font(R.font.iran_nastaliq))
    private val urdu = FontFamily(Font(R.font.gulzar_regular))

    /** IranNastaliq draws its letters about a fifth smaller than the other fonts. */
    fun sizeScaleFor(language: Language): Float = if (language == Language.FA) 1.2f else 1f

    /** Room, in ems, for the stroke of a first ک or گ, which reaches past the word's right edge. */
    fun strokeRoomFor(language: Language): Float = when (language) {
        Language.FA -> 0.5f
        Language.UR -> 0.25f
        else -> 0f
    }

    /** IranNastaliq's space is so narrow that words run together, so it gets extra width. */
    fun spaced(text: String, language: Language): AnnotatedString = buildAnnotatedString {
        append(text)
        if (language == Language.FA) {
            text.forEachIndexed { i, c -> if (c == ' ') addStyle(SpanStyle(letterSpacing = 0.2.em), i, i + 1) }
        }
    }

    fun fontFamilyFor(language: Language): FontFamily = when (language) {
        Language.UR -> urdu
        Language.AR -> arabic
        Language.FA -> persian
        Language.DE, Language.EN -> FontFamily.Serif
    }
}
