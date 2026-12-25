//! Per-language orthographic normalization (`SPEC.md §4.1`, `§4.2`).

use std::borrow::Cow;

use unicode_normalization::{is_nfc_quick, IsNormalized, UnicodeNormalization};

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
                        | '‘'
                        | '’'
                        | '…'
                )
        })
        .to_string()
}

/// Normalize a token for the target language.
pub fn normalize_for_language(surface: &str, lang: Language) -> String {
    match lang {
        Language::De => normalize_german(surface),
        Language::En => surface.nfc().collect(),
        Language::Ar => normalize_arabic(surface),
        Language::Fa => normalize_persian(surface),
        Language::Ur => normalize_urdu(surface, true),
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

/// NFC-normalized German token preserving case (critical for German noun capitalization).
pub fn normalize_german(surface: &str) -> String {
    surface.nfc().collect()
}

/// Strip Arabic tashkil/harakat (`U+064B..U+065F`, `U+0670`), Quranic signs and tatweel (`U+0640`),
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

/// `text` in NFC. Most text already is, and telling is far cheaper than normalising.
pub fn to_nfc(text: &str) -> Cow<'_, str> {
    match is_nfc_quick(text.chars()) {
        IsNormalized::Yes => Cow::Borrowed(text),
        _ => Cow::Owned(text.nfc().collect()),
    }
}

#[inline]
pub fn is_arabic_diacritic(ch: char) -> bool {
    matches!(
        ch as u32,
        0x064B..=0x065F | 0x0670 | 0x0640
        // Quranic pause, recitation and small-letter signs, and the open tanwin.
        | 0x06D6..=0x06DC | 0x06DF..=0x06E8 | 0x06EA..=0x06ED | 0x08D3..=0x08FF
    )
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
        assert_eq!(clean_query_token("کتاب۔"), "کتاب");
    }
}
