//! Unicode script detection and language routing (`SPEC.md §6`).

use std::collections::HashMap;

use crate::pack::LoadedPack;
use crate::schema::{Language, LanguageScore, Script};

/// Detect dominant script of a token per `SPEC.md §6.1`.
pub fn detect_script(surface: &str) -> Script {
    let mut latin = false;
    let mut arabic = false;
    let mut hebrew = false;
    let mut devanagari = false;
    let mut bengali = false;
    let mut gurmukhi = false;
    let mut cyrillic = false;

    for ch in surface.chars() {
        let cp = ch as u32;
        if is_latin_letter(cp) {
            latin = true;
        } else if is_arabic_script(cp) {
            arabic = true;
        } else if is_hebrew_script(cp) {
            hebrew = true;
        } else if is_devanagari_script(cp) {
            devanagari = true;
        } else if is_bengali_script(cp) {
            bengali = true;
        } else if is_gurmukhi_script(cp) {
            gurmukhi = true;
        } else if is_cyrillic_script(cp) {
            cyrillic = true;
        }
    }

    let count = (latin as u8)
        + (arabic as u8)
        + (hebrew as u8)
        + (devanagari as u8)
        + (bengali as u8)
        + (gurmukhi as u8)
        + (cyrillic as u8);

    match count {
        0 => Script::Unknown,
        1 => {
            if latin {
                Script::Latin
            } else if arabic {
                Script::Arabic
            } else if hebrew {
                Script::Hebrew
            } else if devanagari {
                Script::Devanagari
            } else if bengali {
                Script::Bengali
            } else if gurmukhi {
                Script::Gurmukhi
            } else {
                Script::Cyrillic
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

#[inline]
fn is_hebrew_script(cp: u32) -> bool {
    matches!(cp, 0x0590..=0x05FF)
}

#[inline]
fn is_devanagari_script(cp: u32) -> bool {
    matches!(cp, 0x0900..=0x097F)
}

#[inline]
fn is_bengali_script(cp: u32) -> bool {
    matches!(cp, 0x0980..=0x09FF)
}

#[inline]
fn is_gurmukhi_script(cp: u32) -> bool {
    matches!(cp, 0x0A00..=0x0A7F)
}

#[inline]
fn is_cyrillic_script(cp: u32) -> bool {
    matches!(cp, 0x0400..=0x04FF)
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
        Script::Latin => [Language::De, Language::En, Language::Tr, Language::Az]
            .into_iter()
            .filter(|l| packs.contains_key(l))
            .collect(),
        Script::Arabic => [
            Language::Ar,
            Language::Fa,
            Language::Ur,
            Language::Sd,
            Language::Pa,
        ]
        .into_iter()
        .filter(|l| packs.contains_key(l))
        .collect(),
        Script::Hebrew => [Language::He]
            .into_iter()
            .filter(|l| packs.contains_key(l))
            .collect(),
        Script::Devanagari => [Language::Hi]
            .into_iter()
            .filter(|l| packs.contains_key(l))
            .collect(),
        Script::Bengali => [Language::Bn]
            .into_iter()
            .filter(|l| packs.contains_key(l))
            .collect(),
        Script::Gurmukhi => [Language::Pa]
            .into_iter()
            .filter(|l| packs.contains_key(l))
            .collect(),
        Script::Cyrillic => [Language::Az]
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
        Script::Arabic => score_arabic_script(surface, context, &candidate_langs, packs),
        Script::Hebrew
        | Script::Devanagari
        | Script::Bengali
        | Script::Gurmukhi
        | Script::Cyrillic
        | Script::Mixed
        | Script::Unknown => candidate_langs.iter().map(|&l| (l, 1.0)).collect(),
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

    let has_az_schwa = surface.chars().any(|c| matches!(c, 'ə' | 'Ə'));
    if has_az_schwa {
        if let Some(s) = scores.get_mut(&Language::Az) {
            *s += 0.90;
        }
    }

    let has_turkic_chars = surface
        .chars()
        .any(|c| matches!(c, 'ğ' | 'Ğ' | 'ı' | 'İ' | 'ş' | 'Ş'));
    if has_turkic_chars {
        if let Some(s) = scores.get_mut(&Language::Tr) {
            *s += 0.65;
        }
        if let Some(s) = scores.get_mut(&Language::Az) {
            *s += 0.55;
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
    let low = crate::normalize::turkic_lowercase(surface);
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

const UR_FUNCTION_WORDS: &[&str] = &[
    "ہے", "ہیں", "میں", "کا", "کی", "کے", "نے", "سے", "کو", "پر", "تھا", "تھی", "تھے", "گا", "گی",
    "گے", "یہ", "وہ", "اور", "بھی", "نہیں", "کر", "ہو", "رہا", "رہی", "رہے", "بہت", "ابھی", "ان",
    "اس",
];

const HE_FUNCTION_WORDS: &[&str] = &[
    "ה",
    "ו",
    "ב",
    "ל",
    "כ",
    "מן",
    "על",
    "את",
    "של",
    "זה",
    "זאת",
    "אלה",
    "אלו",
    "הוא",
    "היא",
    "הם",
    "הן",
    "אני",
    "אתה",
    "את",
    "אנחנו",
    "אתם",
    "אתן",
    "יש",
    "אין",
    "לא",
    "כן",
    "אבל",
    "או",
    "אם",
    "כי",
    "ש",
    "עם",
    "בין",
    "עבור",
    "מ",
    "עד",
    "אחרי",
    "לפני",
];

const SD_FUNCTION_WORDS: &[&str] = &[
    "آهي", "آهن", "۽", "ته", "جي", "جو", "جا", "۾", "تي", "کان", "سان", "کي", "لا", "ھڪ", "هڪ",
    "هو", "هي", "اهو", "اها", "نه", "ٿو", "ٿي", "ٿا",
];

const PA_SHAHMUKHI_FUNCTION_WORDS: &[&str] = &[
    "اے",
    "نے",
    "تے",
    "دا",
    "دی",
    "دے",
    "وچ",
    "توں",
    "نوں",
    "سی",
    "سن",
    "ہویا",
    "نئیں",
    "کیتا",
    "ایہہ",
    "اوہ",
    "اک",
    "مینوں",
    "تینوں",
];

fn score_arabic_script(
    surface: &str,
    context: Option<&str>,
    candidates: &[Language],
    packs: &HashMap<Language, LoadedPack>,
) -> Vec<(Language, f32)> {
    let mut ar = 0.5f32;
    let mut fa = 0.5f32;
    let mut ur = 0.5f32;
    let mut sd = 0.5f32;
    let mut pa = 0.5f32;
    let mut he = 0.5f32;
    let mut eliminate_ar = false;
    let mut eliminate_fa = false;
    let mut eliminate_he = false;

    let mut apply_token = |tok: &str, weight: f32, is_target: bool| {
        // Check for Hebrew-specific characters (Hebrew block)
        let has_hebrew = tok.chars().any(|c| is_hebrew_script(c as u32));
        let has_arabic = tok.chars().any(|c| is_arabic_script(c as u32));

        if has_hebrew && !has_arabic {
            // Pure Hebrew text
            he += 1.0 * weight;
            if is_target {
                eliminate_ar = true;
                eliminate_fa = true;
                eliminate_he = false;
            }
        } else if has_arabic && !has_hebrew {
            // Pure Arabic script (Arabic/Persian/Urdu/Sindhi/Shahmukhi)
            for ch in tok.chars() {
                match ch {
                    // Sindhi implosives & Sindhi-exclusive codepoints
                    'ٻ' | 'ڄ' | 'ڏ' | 'ڳ' | 'ڱ' | 'ٺ' | 'ڦ' | 'ڇ' | 'ڌ' | 'ڍ' | 'ڙ' | 'ڻ' | 'ڪ' =>
                    {
                        sd += 1.10 * weight;
                        if is_target {
                            eliminate_ar = true;
                            eliminate_fa = true;
                        }
                    }
                    // Shahmukhi-exclusive codepoints
                    'ݨ' | 'ݪ' => {
                        pa += 1.10 * weight;
                        if is_target {
                            eliminate_ar = true;
                            eliminate_fa = true;
                        }
                    }
                    // Urdu-exclusive codepoints (SPEC.md §6.2)
                    '\u{0679}' | '\u{0688}' | '\u{0691}' | '\u{06BA}' | '\u{06D2}' | '\u{06C1}'
                    | '\u{06BE}' | '\u{06C2}' | '\u{06D3}' => {
                        ur += 1.00 * weight;
                        if is_target {
                            eliminate_ar = true;
                            eliminate_fa = true;
                        } else {
                            ar -= 0.40 * weight;
                            fa -= 0.40 * weight;
                        }
                    }
                    // Perso-Urdu codepoints (SPEC.md §6.2)
                    '\u{067E}' | '\u{0686}' | '\u{0698}' | '\u{06AF}' => {
                        fa += 0.50 * weight;
                        ur += 0.50 * weight;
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
            if tok.starts_with("ال") && tok.chars().count() >= 4 {
                ar += 0.35 * weight;
                fa += 0.05 * weight;
                ur += 0.05 * weight;
            }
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
        if UR_FUNCTION_WORDS.contains(&cleaned) {
            ur += 0.65 * weight;
        }
        if SD_FUNCTION_WORDS.contains(&cleaned) {
            sd += 0.65 * weight;
        }
        if PA_SHAHMUKHI_FUNCTION_WORDS.contains(&cleaned) {
            pa += 0.65 * weight;
        }
        if HE_FUNCTION_WORDS.contains(&cleaned) {
            he += 0.65 * weight;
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
                    Language::Ur => ur += 0.15,
                    Language::Sd => sd += 0.15,
                    Language::Pa => pa += 0.15,
                    Language::He => he += 0.15,
                    _ => {}
                }
            }
        }
    }

    if eliminate_ar {
        ar = 0.0;
    }
    if eliminate_fa {
        fa = 0.0;
    }
    if eliminate_he {
        he = 0.0;
    }

    candidates
        .iter()
        .map(|&l| match l {
            Language::Ar => (l, ar),
            Language::Fa => (l, fa),
            Language::Ur => (l, ur),
            Language::Sd => (l, sd),
            Language::Pa => (l, pa),
            Language::He => (l, he),
            _ => (l, 0.1),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_all_supported_scripts() {
        assert_eq!(detect_script("Arbeitsvertragsrecht"), Script::Latin);
        assert_eq!(detect_script("Häuser"), Script::Latin);
        assert_eq!(detect_script("وبكتابهم"), Script::Arabic);
        assert_eq!(detect_script("كتب"), Script::Arabic);
        assert_eq!(detect_script("שלום"), Script::Hebrew);
        assert_eq!(detect_script("किताब"), Script::Devanagari);
        assert_eq!(detect_script("বই"), Script::Bengali);
        assert_eq!(detect_script("ਕਿਤਾਬ"), Script::Gurmukhi);
        assert_eq!(detect_script("Азәрбајҹан"), Script::Cyrillic);
        assert_eq!(detect_script("12345"), Script::Unknown);
        assert_eq!(detect_script("abcكتاب"), Script::Mixed);
    }

    #[test]
    fn pa_is_rtl_for_surface_matches_script() {
        assert!(!Language::Pa.is_rtl_for_surface("ਕਿਤਾਬ"));
        assert!(Language::Pa.is_rtl_for_surface("کتاب"));
        assert!(Language::Ar.is_rtl_for_surface("کتاب"));
        assert!(!Language::Tr.is_rtl_for_surface("İstanbul"));
    }
}
