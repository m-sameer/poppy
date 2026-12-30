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

/** A phrase's role in its clause: its name and line, and the tint behind its words. */
internal data class RoleColors(val ink: Color, val tint: Color)

/** Notice about something that may be wrong. */
@Composable
internal fun warningColors(): RoleColors =
    if (MaterialTheme.colorScheme.background == PoppyDarkColorScheme.background) {
        RoleColors(Color(0xFFFFD48A), Color(0xFF3A2C10))
    } else {
        RoleColors(Color(0xFF7A4B00), Color(0xFFFFF1D6))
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
        PhraseRole.CONNECTOR -> pick(0xFF565D69, 0xFFEDEFF2, 0xFFABB2BE, 0xFF2A2F37)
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
