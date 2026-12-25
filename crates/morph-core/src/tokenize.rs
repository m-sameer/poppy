//! Pure-Rust Unicode sentence splitter and word tokenizer.
//!
//! Zero external dependencies beyond `std` and `crate::normalize` / `crate::script`.
//! Handles Latin (with apostrophes) and Arabic/Perso-Arabic (`ZWNJ`, ezafe).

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
        // Arabic/Perso-Arabic harakat, ezafe kasra, tatweel
        | 0x0610..=0x061A
        | 0x0640
        | 0x064B..=0x065F
        | 0x0670
        | 0x06D6..=0x06ED
    )
}

/// Returns `true` if `ch` is a base letter in either of Poppy's writing systems.
#[inline]
pub fn is_word_base(ch: char) -> bool {
    let cp = ch as u32;
    matches!(
        cp,
        // Basic Latin, Latin-1, Extended-A/B/Additional (incl. ä, ö, ü, ß, Ä, Ö, Ü)
        0x0041..=0x005A
        | 0x0061..=0x007A
        | 0x00C0..=0x00D6
        | 0x00D8..=0x00F6
        | 0x00F8..=0x024F
        | 0x1E00..=0x1EFF
        // Arabic / Perso-Arabic / Urdu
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
    )
}

#[inline]
fn is_internal_joiner(ch: char) -> bool {
    matches!(
        ch,
        '\u{200C}' // ZWNJ (Persian/Urdu)
        | '\u{200D}' // ZWJ
        | '\''
        | '\u{2019}' // right single quote / apostrophe (don't, l'homme)
        | '\u{02BC}' // modifier letter apostrophe
        | '-'
        | '\u{2010}' // hyphen (E-Mail, well-known)
    )
}

#[inline]
fn is_sentence_terminator(ch: char) -> bool {
    matches!(
        ch,
        '.' | '!' | '?' | '\n'
        | '\u{061F}' // Arabic question mark ؟
        | '\u{06D4}' // Urdu full stop ۔
        | '\u{061E}' // Arabic triple dot ؞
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
/// Punctuation and whitespace split tokens. `ZWNJ` (`U+200C`), `ZWJ` (`U+200D`),
/// internal apostrophes (`don't`, `l'homme`), and internal hyphens (`E-Mail`)
/// remain word-internal.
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
                // Keep joiner only when flanked by a word character on the right.
                let next_is_word = i + 1 < chars.len()
                    && (is_word_base(chars[i + 1].1) || is_word_combining_mark(chars[i + 1].1));
                if next_is_word {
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
        let s = "Hello world. The cat sat. کیا حال ہے۔ Die Katze sitzt auf dem Tisch.";
        let splits = split_sentences(s);
        assert_eq!(splits.len(), 4);
        assert_eq!(splits[0].text, "Hello world.");
        assert_eq!(splits[1].text, "The cat sat.");
        assert_eq!(splits[2].text, "کیا حال ہے۔");
        assert_eq!(splits[3].text, "Die Katze sitzt auf dem Tisch.");
    }

    #[test]
    fn tokenizes_zwnj_german_and_persian() {
        let fa = tokenize_sentence("او می‌رود و کتاب‌هایمان را دارد.", Some(Language::Fa));
        assert!(fa.iter().any(|t| t.surface == "می‌رود"));
        assert!(fa.iter().any(|t| t.surface == "کتاب‌هایمان"));

        let de = tokenize_sentence("Das Arbeitsvertragsrecht ist klar. E-Mail-Adresse?", None);
        assert!(de.iter().any(|t| t.surface == "Arbeitsvertragsrecht"));
        assert!(de.iter().any(|t| t.surface == "E-Mail-Adresse"));

        let en = tokenize_sentence("It's a well-known fact.", None);
        assert!(en.iter().any(|t| t.surface == "It's"));
        assert!(en.iter().any(|t| t.surface == "well-known"));
    }
}
