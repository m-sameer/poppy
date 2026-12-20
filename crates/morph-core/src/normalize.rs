//! Per-language orthographic normalization (`SPEC.md §4.1`, `§4.2`).

use unicode_normalization::UnicodeNormalization;

use crate::schema::Language;

/// Trim leading/trailing punctuation and whitespace from a raw OS selection.
pub fn clean_query_token(raw: &str) -> String {
    let nfc: String = raw.nfc().collect();
    nfc.trim()
        .trim_matches(|c: char| {
            c.is_whitespace()
                || matches!(
                    c,
                    '.' | ','
                        | ';'
                        | ':'
                        | '!'
                        | '?'
                        | '؟'
                        | '،'
                        | '؛'
                        | '۔'
                        | '"'
                        | '\''
                        | '«'
                        | '»'
                        | '„'
                        | '“'
                        | '”'
                        | '('
                        | ')'
                        | '['
                        | ']'
                        | '{'
                        | '}'
                        | '—'
                        | '–'
                        | '।'
                        | '॥'
                        | '־'
                        | '׀'
                        | '׃'
                        | '‘'
                        | '’'
                        | '…'
                )
        })
        .to_string()
}

/// Turkic-aware lowercasing (`İ` -> `i`, `I` -> `ı`) so case-folding never
/// introduces a combining dot above (`U+0307`) that shifts UTF-8 byte lengths.
pub fn turkic_lowercase(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            'İ' => out.push('i'),
            'I' => out.push('ı'),
            other => {
                for lc in other.to_lowercase() {
                    out.push(lc);
                }
            }
        }
    }
    out
}

/// Normalize a token for the target language.
pub fn normalize_for_language(surface: &str, lang: Language) -> String {
    match lang {
        Language::De => normalize_german(surface),
        Language::En => surface.nfc().collect(),
        Language::Ar => normalize_arabic(surface),
        Language::Fa => normalize_persian(surface),
        Language::Ur => normalize_urdu(surface, true),
        Language::He => normalize_hebrew(surface),
        Language::Hi => normalize_hindi(surface),
        Language::Az => normalize_azerbaijani(surface),
        Language::Sd => normalize_sindhi(surface),
        Language::Pa => normalize_punjabi(surface),
        Language::Bn => normalize_bengali(surface),
        Language::Tr => surface.nfc().collect(),
    }
}

/// Normalize Arabic presentation forms to standard Persian (`SPEC.md §4.3`), preserving ZWNJ.
pub fn normalize_persian(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.nfc() {
        if is_arabic_diacritic(ch) {
            continue;
        }
        match ch {
            '\u{0643}' => out.push('\u{06A9}'),              // ك -> ک
            '\u{064A}' | '\u{0649}' => out.push('\u{06CC}'), // ي / ى -> ی
            '\u{0629}' => out.push('\u{0647}'),              // ة -> ه
            '\u{06C0}' => {
                // ۀ -> ه‌ی
                out.push('\u{0647}');
                out.push('\u{200C}');
                out.push('\u{06CC}');
            }
            other => out.push(other),
        }
    }
    out
}

/// Strip Unicode Zero-Width Non-Joiner (`U+200C`).
pub fn strip_zwnj(text: &str) -> String {
    text.chars().filter(|&c| c != '\u{200C}').collect()
}

/// Normalize Arabic presentation forms to standard Urdu (`SPEC.md §4.3`).
/// When `keep_kasra` is true, preserves `U+0650` (ezafe kasra) while stripping other diacritics.
pub fn normalize_urdu(text: &str, keep_kasra: bool) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.nfc() {
        if is_arabic_diacritic(ch) && !(keep_kasra && ch == '\u{0650}') {
            continue;
        }
        let mapped = match ch {
            '\u{0643}' => '\u{06A9}',              // ك -> ک
            '\u{064A}' | '\u{0649}' => '\u{06CC}', // ي / ى -> ی
            '\u{0647}' => '\u{06C1}',              // ه -> ہ (Urdu heh goal)
            other => other,
        };
        out.push(mapped);
    }
    out
}

/// Normalize Punjabi text (auto-detects Gurmukhi vs Shahmukhi script).
/// Gurmukhi: U+0A00..U+0A7F
/// Shahmukhi: Perso-Arabic script (similar to Urdu)
pub fn normalize_punjabi(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.nfc() {
        // Gurmukhi script (U+0A00..U+0A7F)
        if ('\u{0A00}'..='\u{0A7F}').contains(&ch) {
            // Strip redundant diacritics but keep base characters
            if ch == '\u{0A71}' {
                // adak bindi (rare)
                continue;
            }
            out.push(ch);
        }
        // Shahmukhi script (Perso-Arabic)
        else if ('\u{0600}'..='\u{06FF}').contains(&ch) {
            if is_arabic_diacritic(ch) {
                continue;
            }
            let mapped = match ch {
                '\u{0643}' => '\u{06A9}',              // Arabic kaf -> Urdu kaf
                '\u{064A}' | '\u{0649}' => '\u{06CC}', // Arabic/Urdu ye variants
                '\u{0647}' => '\u{06C1}',              // Arabic he -> Urdu he
                other => other,
            };
            out.push(mapped);
        } else {
            out.push(ch);
        }
    }
    out
}

/// Detect if text is primarily Gurmukhi script.
pub fn is_gurmukhi(text: &str) -> bool {
    let gurmukhi_count = text
        .chars()
        .filter(|&c| ('\u{0A00}'..='\u{0A7F}').contains(&c))
        .count();
    let total = text
        .chars()
        .filter(|&c| !c.is_whitespace() && !c.is_ascii_punctuation())
        .count();
    total > 0 && (gurmukhi_count as f64 / total as f64) > 0.5
}

/// Detect if text is primarily Shahmukhi script.
pub fn is_shahmukhi(text: &str) -> bool {
    let arabic_count = text
        .chars()
        .filter(|&c| ('\u{0600}'..='\u{06FF}').contains(&c))
        .count();
    let total = text
        .chars()
        .filter(|&c| !c.is_whitespace() && !c.is_ascii_punctuation())
        .count();
    total > 0 && (arabic_count as f64 / total as f64) > 0.5
}

/// NFC-normalized German token preserving case (critical for German noun capitalization).
pub fn normalize_german(surface: &str) -> String {
    surface.nfc().collect()
}

/// Strip Arabic tashkil/harakat (`U+064B..U+065F`, `U+0670`) and tatweel (`U+0640`),
/// while preserving hamza and alif maqsura.
pub fn strip_arabic_diacritics(text: &str) -> String {
    text.chars().filter(|&c| !is_arabic_diacritic(c)).collect()
}

/// Full Arabic lookup normalization (`SPEC.md §4.2` & `data_pipeline/langs/ar.py`):
/// - Strips tashkil/harakat and tatweel
/// - Normalizes alif variants (`أ إ آ ٱ -> ا`) and alif maqsura (`ى -> ي`)
/// - Maps Persian kaf/ya (`ک -> ك`, `ی -> ي`) so mixed-keyboard queries still match
pub fn normalize_arabic(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        if is_arabic_diacritic(ch) {
            continue;
        }
        let mapped = match ch {
            '\u{0623}' | '\u{0625}' | '\u{0622}' | '\u{0671}' => '\u{0627}', // أ إ آ ٱ -> ا
            '\u{0649}' | '\u{06CC}' => '\u{064A}',                           // ى ی -> ي
            '\u{06A9}' => '\u{0643}',                                        // ک -> ك
            other => other,
        };
        out.push(mapped);
    }
    out
}

#[inline]
pub fn is_arabic_diacritic(ch: char) -> bool {
    matches!(ch as u32, 0x064B..=0x065F | 0x0670 | 0x0640)
}

/// True for Unicode mark characters (categories `Mn`, `Mc`, `Me`) within the
/// script blocks used by Poppy's target languages. Range-based equivalent of
/// `char::is_mark()` (`std` has no category API), matching the per-script
/// diacritic helpers above.
#[inline]
pub fn is_combining_mark(ch: char) -> bool {
    let cp = ch as u32;
    matches!(
        cp,
        // Combining Diacritical Marks (Latin, IPA, Greek, Cyrillic, ...)
        0x0300..=0x036F
            | 0x1AB0..=0x1AFF
            | 0x1DC0..=0x1DFF
            | 0x20D0..=0x20FF
        // Hebrew niqqud
        | 0x0591..=0x05C7
        // Arabic harakat, Arabic Supplement, extended marks, Tashkil
        | 0x0610..=0x061A
            | 0x064B..=0x065F
            | 0x0670
            | 0x06D6..=0x06DC
            | 0x06DF..=0x06E4
            | 0x06E7..=0x06E8
            | 0x06EA..=0x06ED
            | 0x0751..=0x076F
            | 0x08F0..=0x08FF
        // Devanagari signs, vowel marks, and dependent vowels
        | 0x0900..=0x0902
            | 0x093A..=0x094C
            | 0x0951..=0x0957
            | 0x0962..=0x0963
        // Bengali signs, vowel marks, and dependent vowels
        | 0x0981..=0x0983
            | 0x09BE..=0x09C4
            | 0x09C7..=0x09C8
            | 0x09CB..=0x09CD
            | 0x09BC
        // Gurmukhi signs, vowel marks, and dependent vowels
        | 0x0A01..=0x0A02
            | 0x0A3C
            | 0x0A3E..=0x0A42
            | 0x0A47..=0x0A48
            | 0x0A4B..=0x0A4D
            | 0x0A51
            | 0x0A70..=0x0A71
    )
}

/// Normalize Sindhi text for lookup (`SPEC.md §4.1`/`§4.3`).
///
/// Sindhi orthography is more variable than Urdu: the terminal heh may be
/// written either as `ه` (`U+0647`, Arabic heh) or `ہ` (`U+06C1`, Urdu heh
/// goal), and the yeh as `ي` (`U+064A`), `ى` (`U+0649`) or `ی`/`ي` (`U+06CC`).
/// Unlike Urdu (`normalize_urdu`), Sindhi preserves these original codepoints so
/// that the stored lemma/morpheme surfaces match the canonical spelling used by
/// the open lexicon sources (Apertium `apertium-snd`, Kaikki Wiktionary) rather
/// than forcing them onto the Urdu standard. Only tashkil/harakat, the
/// moderator `U+0670`, and tatweel `U+0640` are stripped for lookup.
pub fn normalize_sindhi(text: &str) -> String {
    strip_arabic_diacritics(text)
}

/// Sindhi normalization that preserves the ezafe kasra (`U+0650`) so explicit
/// kasra constructions can still be detected, while stripping all other
/// tashkil/harakat. Preserves the original heh/yeh codepoints (see above).
pub fn normalize_sindhi_keep_kasra(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.nfc() {
        if is_arabic_diacritic(ch) && ch != '\u{0650}' {
            continue;
        }
        out.push(ch);
    }
    out
}

/// Normalize Hindi Devanagari text for morphological lookup.
/// Applies NFC normalization and handles schwa deletion context-sensitively.
pub fn normalize_hindi(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.nfc() {
        // Keep Devanagari (incl. matras/halant) for conjunct handling;
        // drop stray non-Devanagari combining marks.
        if (0x0900..=0x097F).contains(&(ch as u32)) || !is_combining_mark(ch) {
            out.push(ch);
        }
    }
    out
}

/// Strip Hebrew niqqud (vowel points U+0591-U+05C7).
pub fn strip_hebrew_niqqud(text: &str) -> String {
    text.chars().filter(|&c| !is_hebrew_niqqud(c)).collect()
}

/// Strip Bengali hasant/virama (U+09CD) and nukta (U+09BC) for normalization.
pub fn strip_bengali_diacritics(text: &str) -> String {
    text.chars()
        .filter(|&c| !matches!(c as u32, 0x09BC | 0x09CD))
        .collect()
}

/// Full Bengali lookup normalization:
/// - Strips hasant/virama (U+09CD) for conjunct consonant handling
/// - Strips nukta (U+09BC) for base character lookup
pub fn normalize_bengali(text: &str) -> String {
    strip_bengali_diacritics(text)
}

/// Normalize Hebrew final forms to standard forms.
pub fn normalize_hebrew_final_forms(text: &str) -> String {
    text.chars()
        .map(|ch| match ch {
            '\u{05DA}' => '\u{05DB}', // ך -> כ (final kaf -> kaf)
            '\u{05DD}' => '\u{05DE}', // ם -> מ (final mem -> mem)
            '\u{05DF}' => '\u{05E0}', // ן -> נ (final nun -> nun)
            '\u{05E3}' => '\u{05E4}', // ף -> פ (final pe -> pe)
            '\u{05E5}' => '\u{05E6}', // ץ -> צ (final tsadi -> tsadi)
            other => other,
        })
        .collect()
}

/// Full Hebrew lookup normalization:
/// - Strips niqqud (vowel points)
/// - Normalizes final forms to standard letters
pub fn normalize_hebrew(text: &str) -> String {
    let stripped = strip_hebrew_niqqud(text);
    normalize_hebrew_final_forms(&stripped)
}

/// Normalize Azerbaijani text (Cyrillic to Latin conversion).
/// Azerbaijani uses both Latin (official) and Cyrillic scripts.
/// For unified lookup, we normalize Cyrillic to Latin.
pub fn normalize_azerbaijani(text: &str) -> String {
    text.chars()
        .map(|c| match c {
            // Azerbaijani Cyrillic to Latin mapping
            'А' | 'а' => 'a',
            'Б' | 'б' => 'b',
            'В' | 'в' => 'v',
            'Г' | 'г' => 'q', // Azerbaijani Latin uses Q for /g/
            'Ғ' | 'ғ' => 'ğ',
            'Д' | 'д' => 'd',
            'Е' | 'е' => 'e',
            'Ё' => 'Ё',
            'ё' => 'ё',
            'Ә' | 'ә' => 'ə',
            'Ж' | 'ж' => 'j',
            'З' | 'з' => 'z',
            'И' | 'и' => 'i',
            'Ы' | 'ы' => 'ı',
            'Й' | 'й' => 'y',
            'К' | 'к' => 'k',
            'Л' | 'л' => 'l',
            'М' | 'м' => 'm',
            'Н' | 'н' => 'n',
            'О' | 'о' => 'o',
            'Ө' | 'ө' => 'ö',
            'П' | 'п' => 'p',
            'Р' | 'р' => 'r',
            'С' | 'с' => 's',
            'Т' | 'т' => 't',
            'У' | 'у' => 'u',
            'Ү' | 'ү' => 'ü',
            'Ф' | 'ф' => 'f',
            'Х' | 'х' => 'x',
            'Һ' | 'һ' => 'h',
            'Ч' | 'ч' => 'ç',
            'Ҹ' | 'ҹ' => 'c',
            'Ш' | 'ш' => 'ş',
            'Щ' | 'щ' => 'ş',
            'Ъ' | 'ъ' => ' ',
            'Э' | 'э' => 'e',
            'Ю' => 'Ю',
            'ю' => 'ю',
            'Я' => 'Я',
            'я' => 'я',
            // NFC normalization for Latin characters
            other => other,
        })
        .nfc()
        .collect()
}

#[inline]
pub fn is_hebrew_niqqud(ch: char) -> bool {
    matches!(ch as u32, 0x0591..=0x05C7)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arabic_normalization_strips_diacritics_and_normalizes_alif() {
        assert_eq!(normalize_arabic("كِتَابٌ"), "كتاب");
        assert_eq!(normalize_arabic("أَكْتُبُ"), "اكتب");
        assert_eq!(normalize_arabic("اِسْتِخْرَاج"), "استخراج");
        assert_eq!(normalize_arabic("كَأَنَّ"), "كان");
        assert_eq!(strip_arabic_diacritics("فسأكتبها"), "فسأكتبها");
        assert_eq!(normalize_arabic("فسأكتبها"), "فساكتبها");
    }

    #[test]
    fn clean_query_token_strips_punctuation() {
        assert_eq!(clean_query_token("  «وبكتابهم»، "), "وبكتابهم");
        assert_eq!(
            clean_query_token("\"Arbeitsvertragsrecht\"."),
            "Arbeitsvertragsrecht"
        );
        assert_eq!(clean_query_token("किताब।"), "किताब");
        assert_eq!(clean_query_token("কবিতা॥"), "কবিতা");
        assert_eq!(clean_query_token("کتاب۔"), "کتاب");
        assert_eq!(clean_query_token("־שלום׃"), "שלום");
        assert_eq!(clean_query_token("‘İstanbul’…"), "İstanbul");
    }

    #[test]
    fn turkic_lowercase_handles_dotted_and_dotless_i() {
        assert_eq!(turkic_lowercase("İSTANBUL"), "istanbul");
        assert_eq!(turkic_lowercase("İstanbul"), "istanbul");
        assert_eq!(turkic_lowercase("IĞDIR"), "ığdır");
        assert_eq!(turkic_lowercase("Bakı"), "bakı");
    }
}
