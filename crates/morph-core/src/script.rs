//! Unicode script detection and language routing (`SPEC.md §6`).

use std::collections::HashMap;

use crate::pack::LoadedPack;
use crate::schema::{Language, LanguageScore, Script};

/// Detect dominant script of a token per `SPEC.md §6.1`.
pub fn detect_script(surface: &str) -> Script {
    let mut latin = false;
    let mut arabic = false;

    for ch in surface.chars() {
        let cp = ch as u32;
        if is_latin_letter(cp) {
            latin = true;
        } else if is_arabic_script(cp) {
            arabic = true;
        }
    }

    let count = (latin as u8) + (arabic as u8);

    match count {
        0 => Script::Unknown,
        1 => {
            if latin {
                Script::Latin
            } else {
                Script::Arabic
            }
        }
        _ => Script::Mixed,
    }
}

#[inline]
fn is_latin_letter(cp: u32) -> bool {
    matches!(cp, 0x0041..=0x005A | 0x0061..=0x007A | 0x00C0..=0x024F)
}

#[inline]
fn is_arabic_script(cp: u32) -> bool {
    matches!(
        cp,
        0x0600..=0x06FF | 0x0750..=0x077F | 0x08A0..=0x08FF | 0xFB50..=0xFDFF | 0xFE70..=0xFEFF
    )
}

/// Rank candidate languages among loaded packs using script, character cues,
/// optional context sentence, and fast FST lexicon hits.
pub fn rank_languages(
    surface: &str,
    context: Option<&str>,
    script: Script,
    language_hint: Option<Language>,
    packs: &HashMap<Language, LoadedPack>,
) -> Vec<LanguageScore> {
    if let Some(hint) = language_hint {
        if packs.contains_key(&hint) {
            return vec![LanguageScore {
                language: hint,
                score: 1.0,
            }];
        }
    }

    let candidate_langs: Vec<Language> = match script {
        Script::Latin => [Language::De]
            .into_iter()
            .filter(|l| packs.contains_key(l))
            .collect(),
        Script::Arabic => [Language::Ar, Language::Fa]
            .into_iter()
            .filter(|l| packs.contains_key(l))
            .collect(),
        Script::Mixed | Script::Unknown => packs.keys().copied().collect(),
    };

    if candidate_langs.is_empty() {
        return Vec::new();
    }
    if candidate_langs.len() == 1 {
        return vec![LanguageScore {
            language: candidate_langs[0],
            score: 1.0,
        }];
    }

    let mut raw_scores: Vec<(Language, f32)> = match script {
        Script::Arabic => score_arabic_script(surface, context, &candidate_langs, packs),
        Script::Latin | Script::Mixed | Script::Unknown => {
            candidate_langs.iter().map(|&l| (l, 1.0)).collect()
        }
    };

    // Clamp to positive and normalize to probabilities summing to 1.0.
    let mut sum = 0.0f32;
    for (_, s) in &mut raw_scores {
        *s = s.max(0.01);
        sum += *s;
    }
    let mut out: Vec<LanguageScore> = raw_scores
        .into_iter()
        .map(|(language, s)| LanguageScore {
            language,
            score: if sum > 0.0 { s / sum } else { 0.0 },
        })
        .collect();
    // Total order: candidate lists can arrive in HashMap (per-process random)
    // order, so equal-score languages need a deterministic tie-break or the
    // "primary language" would differ across runs.
    out.sort_by(|a, b| {
        b.score
            .partial_cmp(&a.score)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.language.cmp(&b.language))
    });
    out
}

const AR_FUNCTION_WORDS: &[&str] = &[
    "في", "من", "على", "هذا", "هذه", "إلى", "عن", "التي", "الذي", "إن", "أن", "قد", "كان", "لم",
    "لن", "بين", "عند", "مع", "هو", "هي", "هم",
];

const FA_FUNCTION_WORDS: &[&str] = &[
    "است",
    "در",
    "به",
    "را",
    "که",
    "از",
    "با",
    "این",
    "آن",
    "هستند",
    "بود",
    "شد",
    "برای",
    "تا",
    "ولی",
    "اما",
    "من",
    "او",
    "روی",
    "بدون",
    "فردا",
];

fn score_arabic_script(
    surface: &str,
    context: Option<&str>,
    candidates: &[Language],
    packs: &HashMap<Language, LoadedPack>,
) -> Vec<(Language, f32)> {
    let mut ar = 0.5f32;
    let mut fa = 0.5f32;
    let mut eliminate_ar = false;

    let mut apply_token = |tok: &str, weight: f32, is_target: bool| {
        for ch in tok.chars() {
            match ch {
                // Persian-specific codepoints (SPEC.md §6.2)
                '\u{067E}' | '\u{0686}' | '\u{0698}' | '\u{06AF}' => {
                    fa += 0.50 * weight;
                    if is_target {
                        eliminate_ar = true;
                    } else {
                        ar -= 0.35 * weight;
                    }
                }
                // Persian-standard kaf/ya
                '\u{06A9}' | '\u{06CC}' => {
                    ar -= 0.30 * weight;
                    fa += 0.35 * weight;
                }
                // Arabic-standard kaf/ya/ta-marbuta
                '\u{0643}' | '\u{064A}' | '\u{0629}' => {
                    ar += 0.45 * weight;
                    fa -= 0.15 * weight;
                }
                // ZWNJ
                '\u{200C}' => {
                    ar -= 0.20 * weight;
                    fa += 0.60 * weight;
                }
                _ => {}
            }
        }
        if tok.starts_with("ال") && tok.chars().count() >= 4 {
            ar += 0.35 * weight;
            fa += 0.05 * weight;
        }

        let cleaned = tok.trim_matches(|c: char| {
            matches!(
                c,
                '.' | ',' | '،' | '؛' | '؟' | '۔' | '!' | ':' | '"' | '\'' | '(' | ')'
            )
        });
        if AR_FUNCTION_WORDS.contains(&cleaned) {
            ar += 0.65 * weight;
        }
        if FA_FUNCTION_WORDS.contains(&cleaned) {
            fa += 0.65 * weight;
        }
    };

    apply_token(surface, 1.0, true);
    if let Some(ctx) = context {
        for tok in ctx.split_whitespace().take(12) {
            apply_token(tok, 0.30, false);
        }
    }

    // Light lexicon prior boost if pack has direct surface/stem hit
    for &lang in candidates {
        if let Some(pack) = packs.get(&lang) {
            let norm = crate::normalize::normalize_for_language(surface, lang);
            let hit = pack.surface_contains(&norm) || pack.stem_lookup(&norm).is_some();
            if hit {
                match lang {
                    Language::Ar => ar += 0.15,
                    Language::Fa => fa += 0.15,
                    _ => {}
                }
            }
        }
    }

    if eliminate_ar {
        ar = 0.0;
    }

    candidates
        .iter()
        .map(|&l| match l {
            Language::Ar => (l, ar),
            Language::Fa => (l, fa),
            _ => (l, 0.1),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_supported_scripts() {
        assert_eq!(detect_script("Arbeitsvertragsrecht"), Script::Latin);
        assert_eq!(detect_script("Häuser"), Script::Latin);
        assert_eq!(detect_script("وبكتابهم"), Script::Arabic);
        assert_eq!(detect_script("كتب"), Script::Arabic);
        assert_eq!(detect_script("12345"), Script::Unknown);
        assert_eq!(detect_script("abcكتاب"), Script::Mixed);
    }

    #[test]
    fn rtl_matches_language_set() {
        assert!(Language::Ar.is_rtl_for_surface("کتاب"));
        assert!(Language::Fa.is_rtl_for_surface("کتاب"));
        assert!(!Language::De.is_rtl_for_surface("Haus"));
    }
}
