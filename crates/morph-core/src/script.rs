//! Unicode script detection and language routing (`SPEC.md §6`).

use std::collections::HashMap;

use crate::pack::LoadedPack;
use crate::schema::{Language, LanguageScore, Script};

/// Detect dominant script of a token per `SPEC.md §6.1`.
pub fn detect_script(surface: &str) -> Script {
    let mut latin = 0usize;
    let mut arabic = 0usize;

    for ch in surface.chars() {
        let cp = ch as u32;
        if is_latin_letter(cp) {
            latin += 1;
        } else if is_arabic_script(cp) {
            arabic += 1;
        }
    }

    match (latin > 0, arabic > 0) {
        (true, false) => Script::Latin,
        (false, true) => Script::Arabic,
        (true, true) => Script::Mixed,
        (false, false) => Script::Unknown,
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
        0x0600..=0x06FF | 0x0750..=0x077F | 0xFB50..=0xFDFF | 0xFE70..=0xFEFF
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
        Script::Latin => [Language::De, Language::En]
            .into_iter()
            .filter(|l| packs.contains_key(l))
            .collect(),
        Script::Arabic => [Language::Ar, Language::Fa, Language::Ur]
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
        Script::Latin => score_latin(surface, context, &candidate_langs, packs),
        Script::Arabic => score_arabic_script(surface, context, &candidate_langs),
        Script::Mixed | Script::Unknown => candidate_langs.iter().map(|&l| (l, 1.0)).collect(),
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
    out.sort_by(|a, b| {
        b.score
            .partial_cmp(&a.score)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    out
}

fn score_latin(
    surface: &str,
    context: Option<&str>,
    candidates: &[Language],
    packs: &HashMap<Language, LoadedPack>,
) -> Vec<(Language, f32)> {
    let mut scores: HashMap<Language, f32> = candidates.iter().map(|&l| (l, 0.5)).collect();

    let has_de_chars = surface
        .chars()
        .any(|c| matches!(c, 'ä' | 'ö' | 'ü' | 'ß' | 'Ä' | 'Ö' | 'Ü'));
    if has_de_chars {
        if let Some(s) = scores.get_mut(&Language::De) {
            *s += 0.80;
        }
    }

    // Mid-sentence title-case noun heuristic (`SPEC.md §6.1`).
    if let Some(ctx) = context {
        if surface.chars().next().is_some_and(|c| c.is_uppercase()) {
            let trimmed = ctx.trim_start();
            if !trimmed.starts_with(surface) {
                if let Some(s) = scores.get_mut(&Language::De) {
                    *s += 0.35;
                }
            }
        }
    }

    // Fast FST membership check.
    let low = surface.to_lowercase();
    for &lang in candidates {
        if let Some(pack) = packs.get(&lang) {
            if pack.surface_contains(surface) || pack.stem_lookup(&low).is_some() {
                if let Some(s) = scores.get_mut(&lang) {
                    *s += 0.45;
                }
            }
        }
    }

    candidates
        .iter()
        .map(|&l| (l, *scores.get(&l).unwrap_or(&0.1)))
        .collect()
}

fn score_arabic_script(
    surface: &str,
    context: Option<&str>,
    candidates: &[Language],
) -> Vec<(Language, f32)> {
    let mut ar = 0.5f32;
    let mut fa = 0.5f32;
    let mut ur = 0.5f32;

    let mut apply_token = |tok: &str, weight: f32| {
        for ch in tok.chars() {
            match ch {
                // Urdu-exclusive codepoints
                '\u{0679}' | '\u{0688}' | '\u{0691}' | '\u{06BA}' | '\u{06D2}' | '\u{06C1}'
                | '\u{06BE}' | '\u{06C2}' | '\u{06D3}' => {
                    ur += 1.00 * weight;
                    ar = 0.0;
                    fa = 0.0;
                }
                // Perso-Urdu codepoints
                '\u{067E}' | '\u{0686}' | '\u{0698}' | '\u{06AF}' => {
                    fa += 0.50 * weight;
                    ur += 0.50 * weight;
                    ar = 0.0;
                }
                // Persian-standard kaf/ya
                '\u{06A9}' | '\u{06CC}' => {
                    ar -= 0.30 * weight;
                    fa += 0.35 * weight;
                    ur += 0.35 * weight;
                }
                // Arabic-standard kaf/ya/ta-marbuta
                '\u{0643}' | '\u{064A}' | '\u{0629}' => {
                    ar += 0.45 * weight;
                    fa -= 0.15 * weight;
                    ur -= 0.20 * weight;
                }
                // ZWNJ
                '\u{200C}' => {
                    ar -= 0.20 * weight;
                    fa += 0.60 * weight;
                    ur += 0.10 * weight;
                }
                _ => {}
            }
        }
        if tok.starts_with("ال") {
            ar += 0.35 * weight;
            fa += 0.05 * weight;
            ur += 0.05 * weight;
        }
    };

    apply_token(surface, 1.0);
    if let Some(ctx) = context {
        for tok in ctx.split_whitespace().take(12) {
            apply_token(tok, 0.25);
        }
    }

    candidates
        .iter()
        .map(|&l| match l {
            Language::Ar => (l, ar),
            Language::Fa => (l, fa),
            Language::Ur => (l, ur),
            _ => (l, 0.1),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_latin_and_arabic_scripts() {
        assert_eq!(detect_script("Arbeitsvertragsrecht"), Script::Latin);
        assert_eq!(detect_script("Häuser"), Script::Latin);
        assert_eq!(detect_script("وبكتابهم"), Script::Arabic);
        assert_eq!(detect_script("كتب"), Script::Arabic);
        assert_eq!(detect_script("12345"), Script::Unknown);
        assert_eq!(detect_script("abcكتاب"), Script::Mixed);
    }
}
