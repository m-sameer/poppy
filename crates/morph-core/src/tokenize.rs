//! Pure-Rust 7-script Unicode sentence splitter and word tokenizer.
//!
//! Zero external dependencies beyond `std` and `crate::normalize` / `crate::script`.
//! Handles Latin (with Turkic apostrophes), Arabic/Perso-Arabic (`ZWNJ`, ezafe),
//! Hebrew (maqaf splitting, gershayim acronyms, geresh, niqqud), Devanagari,
//! Bengali (khanda-ta, `ZWJ`/`ZWNJ`, dari), and Gurmukhi.

use crate::schema::{Language, Script, SentenceSplit, TextSpan, TokenSpan};
use crate::script::detect_script;

/// Returns `true` if `ch` is a Unicode combining mark or script-internal sign that
/// must remain attached to its preceding base character during tokenization.
#[inline]
pub fn is_word_combining_mark(ch: char) -> bool {
    let cp = ch as u32;
    matches!(
        cp,
        // Combining Diacritical Marks
        0x0300..=0x036F
        // Hebrew niqqud & cantillation (excluding maqaf 0x05BE, paseq 0x05C0, sof pasuq 0x05C3, nun hafukha 0x05C6)
        | 0x0591..=0x05BD
        | 0x05BF
        | 0x05C1..=0x05C2
        | 0x05C4..=0x05C5
        | 0x05C7
        // Arabic/Perso-Arabic/Urdu/Sindhi harakat, ezafe kasra, tatweel
        | 0x0610..=0x061A
        | 0x0640
        | 0x064B..=0x065F
        | 0x0670
        | 0x06D6..=0x06ED
        // Devanagari combining signs, nukta, matras, virama, Vedic marks
        | 0x0900..=0x0903
        | 0x093A..=0x093C
        | 0x093E..=0x094F
        | 0x0951..=0x0957
        | 0x0962..=0x0963
        // Bengali combining signs, nukta, vowel signs, hasanta, length mark
        | 0x0981..=0x0983
        | 0x09BC
        | 0x09BE..=0x09CD
        | 0x09D7
        // Gurmukhi combining signs, nukta, matras, tippi, addak, virama
        | 0x0A01..=0x0A03
        | 0x0A3C
        | 0x0A3E..=0x0A51
        | 0x0A70..=0x0A71
        | 0x0A75
    )
}

/// Returns `true` if `ch` is a base letter in any of Poppy's 7 writing systems.
#[inline]
pub fn is_word_base(ch: char) -> bool {
    let cp = ch as u32;
    matches!(
        cp,
        // Basic Latin, Latin-1, Extended-A/B/Additional (incl. ə, ı, İ, ğ, ş, ß)
        0x0041..=0x005A
        | 0x0061..=0x007A
        | 0x00C0..=0x00D6
        | 0x00D8..=0x00F6
        | 0x00F8..=0x024F
        | 0x0259 // ə
        | 0x1E00..=0x1EFF
        // Cyrillic (Azerbaijani)
        | 0x0400..=0x04FF
        // Hebrew letters + Yiddish ligatures + presentation forms
        | 0x05D0..=0x05EA
        | 0x05F0..=0x05F2
        | 0xFB1D..=0xFB4F
        // Arabic / Perso-Arabic / Urdu / Sindhi / Shahmukhi
        | 0x0620..=0x064A
        | 0x066E..=0x06D3
        | 0x06D5
        | 0x06EE..=0x06EF
        | 0x06FA..=0x06FC
        | 0x06FF
        | 0x0750..=0x077F
        | 0x08A0..=0x08FF
        | 0xFB50..=0xFDFF
        | 0xFE70..=0xFEFF
        // Devanagari (excluding digits 0966..096F and dandas 0964..0965)
        | 0x0904..=0x0939
        | 0x093D // avagraha
        | 0x0958..=0x0961
        | 0x0971..=0x097F
        // Bengali (incl. khanda-ta 0x09CE, ড় ঢ় য়)
        | 0x0985..=0x09B9
        | 0x09BD // avagraha
        | 0x09CE
        | 0x09DC..=0x09DF
        | 0x09E0..=0x09E1
        | 0x09F0..=0x09F1
        // Gurmukhi (excluding digits 0A66..0A6F)
        | 0x0A05..=0x0A39
        | 0x0A59..=0x0A5E
        | 0x0A72..=0x0A74
    )
}

#[inline]
fn is_internal_joiner(ch: char) -> bool {
    matches!(
        ch,
        '\u{200C}' // ZWNJ (Persian/Urdu/Bengali)
        | '\u{200D}' // ZWJ (Indic half-forms / ra-phala)
        | '\''
        | '\u{2019}' // right single quote / apostrophe (İstanbul'da, don't)
        | '\u{02BC}' // modifier letter apostrophe
        | '-'
        | '\u{2010}' // hyphen (E-Mail, well-known)
        | '\u{05F3}' // Hebrew geresh (צ׳ק, מס׳)
        | '\u{05F4}' // Hebrew gershayim (צה״ל, תנ״ך)
        | '"' // ASCII quote inside Hebrew acronyms (צה"ל)
    )
}

#[inline]
fn is_sentence_terminator(ch: char) -> bool {
    matches!(
        ch,
        '.' | '!' | '?' | '\n'
        | '\u{061F}' // Arabic question mark ؟
        | '\u{06D4}' // Urdu/Shahmukhi full stop ۔
        | '\u{061E}' // Arabic triple dot ؞
        | '\u{0964}' // Devanagari/Bengali/Gurmukhi danda ।
        | '\u{0965}' // Double danda ॥
        | '\u{05C3}' // Hebrew sof pasuq ׃
    )
}

/// Split input text into sentences while preserving exact byte and UTF-16 spans.
pub fn split_sentences(text: &str) -> Vec<SentenceSplit> {
    if text.trim().is_empty() {
        return Vec::new();
    }

    let mut out = Vec::new();
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let mut start_idx = 0usize;
    let mut i = 0usize;

    while i < chars.len() {
        let (byte_pos, ch) = chars[i];
        let mut is_break = false;

        if is_sentence_terminator(ch) {
            if ch == '.' {
                let prev_is_digit = i > 0 && chars[i - 1].1.is_ascii_digit();
                let next_is_digit = i + 1 < chars.len() && chars[i + 1].1.is_ascii_digit();
                let next_is_dot = i + 1 < chars.len() && chars[i + 1].1 == '.';
                let prev_is_dot = i > 0 && chars[i - 1].1 == '.';
                // Suppress decimals (3.14) and ellipses (...)
                if (prev_is_digit && next_is_digit) || next_is_dot || prev_is_dot {
                    is_break = false;
                } else if i > 0 && chars[i - 1].1.is_ascii_uppercase() {
                    // Single-letter abbreviation like "A." or "J."
                    let prev2_boundary =
                        i == 1 || chars[i - 2].1.is_whitespace() || chars[i - 2].1 == '.';
                    is_break = !prev2_boundary;
                } else {
                    // Check if followed by whitespace/EOF/closing quote
                    is_break = i + 1 >= chars.len()
                        || chars[i + 1].1.is_whitespace()
                        || matches!(chars[i + 1].1, '"' | '\'' | '»' | '”' | ')' | ']');
                }
            } else {
                is_break = true;
            }
        }

        if is_break {
            // Absorb closing quotes/brackets immediately following terminator.
            let mut end_byte = byte_pos + ch.len_utf8();
            let mut j = i + 1;
            while j < chars.len() && matches!(chars[j].1, '"' | '\'' | '»' | '”' | ')' | ']') {
                end_byte = chars[j].0 + chars[j].1.len_utf8();
                j += 1;
            }
            let slice = text[start_idx..end_byte].trim();
            if !slice.is_empty() {
                let lead_trim =
                    text[start_idx..end_byte].len() - text[start_idx..end_byte].trim_start().len();
                let abs_start = start_idx + lead_trim;
                let abs_end = abs_start + slice.len();
                out.push(SentenceSplit {
                    text: slice.to_string(),
                    span: TextSpan::from_byte_range(text, abs_start, abs_end),
                });
            }
            // Advance past whitespace to next sentence start.
            while j < chars.len() && chars[j].1.is_whitespace() {
                j += 1;
            }
            start_idx = if j < chars.len() {
                chars[j].0
            } else {
                text.len()
            };
            i = j;
            continue;
        }
        i += 1;
    }

    if start_idx < text.len() {
        let slice = text[start_idx..].trim();
        if !slice.is_empty() {
            let lead_trim = text[start_idx..].len() - text[start_idx..].trim_start().len();
            let abs_start = start_idx + lead_trim;
            let abs_end = abs_start + slice.len();
            out.push(SentenceSplit {
                text: slice.to_string(),
                span: TextSpan::from_byte_range(text, abs_start, abs_end),
            });
        }
    }

    out
}

/// Tokenize a sentence into word tokens with exact byte and UTF-16 spans.
///
/// Punctuation, whitespace, Hebrew maqaf (`־`), and Indic dandas (`।`, `॥`) split tokens.
/// `ZWNJ` (`U+200C`), `ZWJ` (`U+200D`), internal apostrophes (`İstanbul'da`, `don't`),
/// internal hyphens (`E-Mail`), and Hebrew gershayim (`צה״ל`) remain word-internal.
pub fn tokenize_sentence(sentence: &str, _lang_hint: Option<Language>) -> Vec<TokenSpan> {
    let chars: Vec<(usize, char)> = sentence.char_indices().collect();
    let mut tokens = Vec::new();
    let mut i = 0usize;

    while i < chars.len() {
        let (start_byte, ch) = chars[i];
        if !is_word_base(ch) {
            i += 1;
            continue;
        }

        let mut end_byte = start_byte + ch.len_utf8();
        i += 1;

        while i < chars.len() {
            let (bpos, c) = chars[i];
            if is_word_base(c) || is_word_combining_mark(c) {
                end_byte = bpos + c.len_utf8();
                i += 1;
            } else if is_internal_joiner(c) {
                // Keep joiner only when flanked by a word character on the right
                // (or trailing Hebrew geresh `׳` for abbreviations like `מס׳`).
                let next_is_word = i + 1 < chars.len()
                    && (is_word_base(chars[i + 1].1) || is_word_combining_mark(chars[i + 1].1));
                let trailing_hebrew_geresh =
                    c == '\u{05F3}' && (i + 1 >= chars.len() || !is_word_base(chars[i + 1].1));
                if next_is_word || trailing_hebrew_geresh {
                    end_byte = bpos + c.len_utf8();
                    i += 1;
                } else {
                    break;
                }
            } else {
                break;
            }
        }

        let surface = &sentence[start_byte..end_byte];
        let script = detect_script(surface);
        if script != Script::Unknown {
            tokens.push(TokenSpan {
                index: tokens.len() as u32,
                surface: surface.to_string(),
                span: TextSpan::from_byte_range(sentence, start_byte, end_byte),
                script,
            });
        }
    }

    tokens
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_multilingual_sentences() {
        let s = "Hello world. कैसे हो? کیا حال ہے۔";
        let splits = split_sentences(s);
        assert_eq!(splits.len(), 3);
        assert_eq!(splits[0].text, "Hello world.");
        assert_eq!(splits[1].text, "कैसे हो?");
        assert_eq!(splits[2].text, "کیا حال ہے۔");
    }

    #[test]
    fn tokenizes_zwnj_turkic_hebrew_and_indic() {
        let fa = tokenize_sentence("او می‌رود و کتاب‌هایمان را دارد.", Some(Language::Fa));
        assert!(fa.iter().any(|t| t.surface == "می‌رود"));
        assert!(fa.iter().any(|t| t.surface == "کتاب‌هایمان"));

        let tr = tokenize_sentence("İstanbul'da E-Mail gönderdi.", Some(Language::Tr));
        assert_eq!(tr[0].surface, "İstanbul'da");
        assert_eq!(tr[1].surface, "E-Mail");

        let he = tokenize_sentence("בית־ספר של צה״ל.", Some(Language::He));
        assert_eq!(he[0].surface, "בית");
        assert_eq!(he[1].surface, "ספר");
        assert_eq!(he[3].surface, "צה״ל");

        let hi = tokenize_sentence("किताबें पढ़ता है।", Some(Language::Hi));
        assert_eq!(hi.len(), 3);
        assert_eq!(hi[0].surface, "किताबें");

        let bn = tokenize_sentence("বইগুলো এবং হঠাৎ।", Some(Language::Bn));
        assert_eq!(bn.len(), 3);
        assert_eq!(bn[2].surface, "হঠাৎ");
    }
}
