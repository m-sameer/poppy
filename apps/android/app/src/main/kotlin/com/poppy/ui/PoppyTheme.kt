package com.poppy.ui

import android.app.Activity
import android.content.Context
import android.graphics.Typeface
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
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
import com.poppy.bridge.generated.PhraseRole
import java.io.File
import java.nio.ByteBuffer
import java.nio.ByteOrder

enum class ArabicFontChoice(val id: String, val displayName: String) {
    AMIRI("amiri", "Amiri"),
    TASHKEEL_KITAB("tashkeel-kitab", "Tashkeel Kitab (Live OpenType)");

    companion object {
        fun fromId(id: String?): ArabicFontChoice = entries.firstOrNull { it.id == id } ?: AMIRI
    }
}

enum class TashkeelMode(val id: String, val displayName: String, val featureSettings: String?) {
    FULL("full", "Full Tashkeel", null),
    INTERNAL_ONLY("ss01", "Internal Vowels (ss01)", "\"ss01\" 1"),
    PLAIN("ss02", "Plain (ss02)", "\"ss02\" 1");

    companion object {
        fun fromId(id: String?): TashkeelMode = entries.firstOrNull { it.id == id } ?: FULL
    }
}

enum class TashkeelPalette(val index: Int, val displayName: String) {
    AID_BLUE(0, "Writing-Aid Blue"),
    BLACK_INK(1, "Black Ink"),
    WHITE_INK(2, "White Ink"),
    AMBER(3, "Warm Amber"),
    EMERALD(4, "Emerald");

    companion object {
        fun fromIndex(idx: Int): TashkeelPalette = entries.firstOrNull { it.index == idx } ?: AID_BLUE
    }
}

// The palette of shamela.ws: parchment paper with brown and maroon ink (`SPEC.md §8.3`).
// Brown marks what can be tapped and how words are linked; maroon marks the current word.
private val PoppyLightColorScheme = lightColorScheme(
    primary = Color(0xFF76542E),
    onPrimary = Color.White,
    primaryContainer = Color(0xFFF0E0C6),
    onPrimaryContainer = Color(0xFF5D3F20),
    inversePrimary = Color(0xFFE0C29C),
    secondary = Color(0xFF76542E),
    onSecondary = Color.White,
    secondaryContainer = Color(0xFFF0E0C6),
    onSecondaryContainer = Color(0xFF5D3F20),
    tertiary = Color(0xFF800000),
    onTertiary = Color.White,
    background = Color(0xFFFBF8F3),
    onBackground = Color(0xFF1E1C19),
    surface = Color(0xFFFBF8F3),
    onSurface = Color(0xFF1E1C19),
    surfaceVariant = Color(0xFFF6F2EB),
    surfaceContainerLowest = Color(0xFFFFFDF8),
    surfaceContainerLow = Color(0xFFFFFDF8),
    surfaceContainer = Color(0xFFF6F2EB),
    surfaceContainerHigh = Color(0xFFF6F2EB),
    surfaceContainerHighest = Color(0xFFF6F2EB),
    onSurfaceVariant = Color(0xFF695F52),
    surfaceTint = Color(0xFF76542E),
    inverseSurface = Color(0xFF3B352D),
    inverseOnSurface = Color(0xFFFBF8F3),
    outline = Color(0xFF8F8371),
    outlineVariant = Color(0xFFE5DFD5),
    scrim = Color.Black,
)

private val PoppyDarkColorScheme = darkColorScheme(
    primary = Color(0xFFC9A77F),
    onPrimary = Color(0xFF1A140C),
    primaryContainer = Color(0xFF3D2F1F),
    onPrimaryContainer = Color(0xFFE0C29C),
    inversePrimary = Color(0xFF76542E),
    secondary = Color(0xFFC9A77F),
    onSecondary = Color(0xFF1A140C),
    secondaryContainer = Color(0xFF3D2F1F),
    onSecondaryContainer = Color(0xFFE0C29C),
    tertiary = Color(0xFFE8938C),
    onTertiary = Color(0xFF1A140C),
    background = Color(0xFF141311),
    onBackground = Color(0xFFE6E1DA),
    surface = Color(0xFF141311),
    onSurface = Color(0xFFE6E1DA),
    surfaceVariant = Color(0xFF211F1C),
    surfaceContainerLowest = Color(0xFF1C1A17),
    surfaceContainerLow = Color(0xFF1C1A17),
    surfaceContainer = Color(0xFF211F1C),
    surfaceContainerHigh = Color(0xFF292623),
    surfaceContainerHighest = Color(0xFF211F1C),
    onSurfaceVariant = Color(0xFFA59C8F),
    surfaceTint = Color(0xFFC9A77F),
    inverseSurface = Color(0xFFD2CBC0),
    inverseOnSurface = Color(0xFF1C1A17),
    outline = Color(0xFF80776B),
    outlineVariant = Color(0xFF33302C),
    scrim = Color.Black,
)

/** A phrase's role in its clause: its name and line, and the tint behind its words. */
internal data class RoleColors(val ink: Color, val tint: Color)

/** Notice about something that may be wrong. */
@Composable
internal fun warningColors(): RoleColors =
    if (MaterialTheme.colorScheme.background == PoppyDarkColorScheme.background) {
        RoleColors(Color(0xFFFFD48A), Color(0xFF47340C))
    } else {
        RoleColors(Color(0xFF7A4B00), Color(0xFFFFE8BD))
    }

@Composable
internal fun roleColors(role: PhraseRole): RoleColors {
    val dark = MaterialTheme.colorScheme.background == PoppyDarkColorScheme.background
    fun pick(ink: Long, tint: Long, darkInk: Long, darkTint: Long) =
        if (dark) RoleColors(Color(darkInk), Color(darkTint)) else RoleColors(Color(ink), Color(tint))
    return when (role) {
        PhraseRole.SUBJECT -> pick(0xFF0B6666, 0xFFE0F1F0, 0xFF6BD3CB, 0xFF163534)
        PhraseRole.PREDICATE -> pick(0xFF7A2E7A, 0xFFF5E6F5, 0xFFE3A2E3, 0xFF3A213A)
        PhraseRole.OBJECT, PhraseRole.RECIPIENT -> pick(0xFF9A4708, 0xFFFBEADD, 0xFFF4AE74, 0xFF402817)
        PhraseRole.DETAIL -> pick(0xFF4C5F1F, 0xFFEBF0DC, 0xFFBCD283, 0xFF2C3419)
        PhraseRole.CONNECTOR -> pick(0xFF695F52, 0xFFF1ECE4, 0xFFA59C8F, 0xFF292623)
    }
}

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
 * Fonts of the studied languages (`SPEC.md §8.3`): Amiri / Tashkeel Kitab for Arabic,
 * IranNastaliq for Persian. They ship with the app, from `assets/fonts/`.
 */
object ScriptTypography {
    var arabicFontChoice by mutableStateOf(ArabicFontChoice.AMIRI)
    var tashkeelMode by mutableStateOf(TashkeelMode.FULL)
    var tashkeelPalette by mutableStateOf(TashkeelPalette.AID_BLUE)

    private var appContext: Context? = null
    private val paletteFontCache = HashMap<Int, FontFamily>()

    fun attachContext(context: Context) {
        appContext = context.applicationContext
    }

    private val arabicAmiri = FontFamily(
        Font(R.font.amiri_regular, FontWeight.Normal),
        Font(R.font.amiri_bold, FontWeight.Bold),
    )
    private val arabicTashkeelKitab = FontFamily(
        Font(R.font.tashkeel_kitab, FontWeight.Normal),
    )
    private val persian = FontFamily(Font(R.font.iran_nastaliq))

    /** Arabic grammar terms in labels. Naskh book fonts blur at that size. */
    val grammarTerms = FontFamily(Font(R.font.noto_sans_arabic_medium))

    /** IranNastaliq draws its letters about a fifth smaller than the other fonts. */
    fun sizeScaleFor(language: Language): Float = if (language == Language.FA) 1.2f else 1f

    /** Room, in ems, for the stroke of a first ک or گ, which reaches past the word's right edge. */
    fun strokeRoomFor(language: Language): Float = when (language) {
        Language.FA -> 0.5f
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
        Language.AR -> if (arabicFontChoice == ArabicFontChoice.TASHKEEL_KITAB) {
            tashkeelKitabForPalette(tashkeelPalette.index)
        } else {
            arabicAmiri
        }
        Language.FA -> persian
        Language.DE -> FontFamily.Serif
    }

    private fun tashkeelKitabForPalette(paletteIndex: Int): FontFamily {
        if (paletteIndex <= 0) return arabicTashkeelKitab
        synchronized(paletteFontCache) {
            paletteFontCache[paletteIndex]?.let { return it }
            val ctx = appContext ?: return arabicTashkeelKitab
            val outFile = File(ctx.cacheDir, "tashkeel_kitab_p$paletteIndex.ttf")
            if (!outFile.exists()) {
                val raw = runCatching {
                    ctx.resources.openRawResource(R.font.tashkeel_kitab).use { it.readBytes() }
                }.getOrNull() ?: return arabicTashkeelKitab
                patchCpalPaletteZero(raw, paletteIndex)
                runCatching { outFile.writeBytes(raw) }.onFailure { return arabicTashkeelKitab }
            }
            val tf = runCatching { Typeface.createFromFile(outFile) }.getOrNull() ?: return arabicTashkeelKitab
            val ff = FontFamily(tf)
            paletteFontCache[paletteIndex] = ff
            return ff
        }
    }

    /**
     * Copies CPAL palette `targetIndex` BGRA color record into palette 0 so Android Skia/Minikin
     * (which always renders CPAL palette 0) renders the user's selected Tashkeel Kitab palette.
     */
    private fun patchCpalPaletteZero(ttf: ByteArray, targetIndex: Int) {
        if (ttf.size < 12) return
        val buf = ByteBuffer.wrap(ttf).order(ByteOrder.BIG_ENDIAN)
        val numTables = buf.getShort(4).toInt() and 0xFFFF
        for (i in 0 until numTables) {
            val dirOff = 12 + i * 16
            if (dirOff + 16 > ttf.size) break
            if (ttf[dirOff] == 'C'.code.toByte() &&
                ttf[dirOff + 1] == 'P'.code.toByte() &&
                ttf[dirOff + 2] == 'A'.code.toByte() &&
                ttf[dirOff + 3] == 'L'.code.toByte()
            ) {
                val tableOff = buf.getInt(dirOff + 8)
                val tableLen = buf.getInt(dirOff + 12)
                if (tableOff + 12 > ttf.size) return
                val numPalettes = buf.getShort(tableOff + 4).toInt() and 0xFFFF
                val recOff = buf.getInt(tableOff + 8)
                if (targetIndex < 0 || targetIndex >= numPalettes) return
                val srcRecIdx = buf.getShort(tableOff + 12 + targetIndex * 2).toInt() and 0xFFFF
                val dstRecIdx = buf.getShort(tableOff + 12).toInt() and 0xFFFF
                val srcPos = tableOff + recOff + srcRecIdx * 4
                val dstPos = tableOff + recOff + dstRecIdx * 4
                if (srcPos + 4 > ttf.size || dstPos + 4 > ttf.size) return
                for (b in 0 until 4) ttf[dstPos + b] = ttf[srcPos + b]
                // Recompute SFNT table checksum
                var sum = 0L
                val paddedLen = (tableLen + 3) and 3.inv()
                var p = 0
                while (p < paddedLen && tableOff + p + 4 <= ttf.size) {
                    sum = (sum + (buf.getInt(tableOff + p).toLong() and 0xFFFFFFFFL)) and 0xFFFFFFFFL
                    p += 4
                }
                buf.putInt(dirOff + 4, sum.toInt())
                return
            }
        }
    }

    fun featureSettingsFor(language: Language): String? =
        if (language == Language.AR && arabicFontChoice == ArabicFontChoice.TASHKEEL_KITAB) {
            tashkeelMode.featureSettings
        } else {
            null
        }
}
