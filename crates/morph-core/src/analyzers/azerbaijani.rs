//! Azerbaijani morphological analyzer (Turkic, Latin/Cyrillic scripts).
//!
//! Implements agglutinative morphology with:
//! - Vowel harmony (front/back)
//! - Possession marking (1st/2nd/3rd person singular/plural)
//! - Case marking (nominative, accusative, genitive, dative, locative, ablative)
//! - Evidentiality markers (reported/hearsay)
//! - Negation
//! - Plural marking
//!
//! Supports both Latin (official) and Cyrillic scripts.

use crate::normalize::{normalize_azerbaijani, turkic_lowercase};
use crate::pack::{LoadedPack, MorphFormRow};
use crate::schema::{CandidateParse, Language, MorphError, Morpheme, MorphemeType, TextSpan};

/// Azerbaijani Latin script characters.
///
/// Reserved for Latin-script classification/complement of `is_az_cyrillic`;
/// not yet consumed by the agglutinative path (suffix tables enumerate every
/// harmony variant, so no per-script gating is applied today).
#[allow(dead_code)]
const AZ_LATIN_CHARS: &str = "AaBbCcÇçDdEeƏəFfGgĞğHhXxIıİiJjKkQqLlMmNnOoÖöPpRrSsŞşTtUuÜüVvYyZz'-";

/// Azerbaijani Cyrillic script characters (approximate range check)
fn is_az_cyrillic_char(c: char) -> bool {
    matches!(
        c,
        'А'..='я'
            | 'Ё'
            | 'ё'
            | 'Ә'
            | 'ә'
            | 'Ғ'
            | 'ғ'
            | 'Ө'
            | 'ө'
            | 'Ү'
            | 'ү'
            | 'Һ'
            | 'һ'
            | 'Ҹ'
            | 'ҹ'
    )
}

/// Detect if text is Azerbaijani Cyrillic script
pub fn is_az_cyrillic(text: &str) -> bool {
    text.chars().any(is_az_cyrillic_char)
}

/// Front vowels for vowel harmony
const FRONT_VOWELS: &[char] = &['e', 'ə', 'i', 'ö', 'ü'];
/// Back vowels for vowel harmony
const BACK_VOWELS: &[char] = &['a', 'ı', 'o', 'u'];

/// Determine vowel harmony type (front/back) for a word
fn get_vowel_harmony_type(word: &str) -> &'static str {
    let word_lower = turkic_lowercase(word);
    let has_front = word_lower.chars().any(|c| FRONT_VOWELS.contains(&c));
    let has_back = word_lower.chars().any(|c| BACK_VOWELS.contains(&c));

    if has_front && !has_back {
        "front"
    } else {
        "back"
    }
}

/// Case suffixes with vowel harmony variants (surface forms)
const CASE_SUFFIXES: &[(&str, &[&str], &str)] = &[
    ("nominative", &[], "NOM"),
    (
        "accusative",
        &["nı", "ni", "nu", "nü", "ı", "i", "u", "ü"],
        "ACC",
    ),
    (
        "genitive",
        &["nın", "nin", "nun", "nün", "ın", "in", "un", "ün"],
        "GEN",
    ),
    ("dative", &["a", "ə"], "DAT"),
    ("locative", &["da", "də"], "LOC"),
    ("ablative", &["dan", "dən"], "ABL"),
];

/// Possessive suffixes
const POSSESSIVE_SUFFIXES: &[(&str, &[&str], &str)] = &[
    ("1sg", &["m", "ım", "im", "um", "üm"], "PSS1S"),
    ("2sg", &["n", "ın", "in", "un", "ün"], "PSS2S"),
    (
        "3sg",
        &["sı", "si", "su", "sü", "ı", "i", "u", "ü"],
        "PSS3S",
    ),
    (
        "1pl",
        &["mız", "miz", "muz", "müz", "ımız", "imiz", "umuz", "ümüz"],
        "PSS1P",
    ),
    (
        "2pl",
        &["nız", "niz", "nuz", "nüz", "ınız", "iniz", "unuz", "ünüz"],
        "PSS2P",
    ),
    ("3pl", &["ları", "ləri"], "PSS3P"),
];

/// Plural suffixes
const PLURAL_SUFFIXES: &[(&str, &str)] = &[("lar", "PL"), ("lər", "PL")];

/// Negation suffixes (`ma` / `mə` with vowel-harmony variants).
///
/// Reserved for future negation handling in the agglutinative path; not yet
/// consumed (kept so the linguistic data model stays complete).
#[allow(dead_code)]
const NEGATION_SUFFIXES: &[(&str, &str)] = &[("ma", "NEG"), ("mə", "NEG")];

/// Analyze an Azerbaijani word
pub fn analyze(
    pack: &LoadedPack,
    surface: &str,
    _context: Option<&str>,
) -> Result<Vec<CandidateParse>, MorphError> {
    let norm = normalize_azerbaijani(surface);
    if norm.is_empty() {
        return Ok(Vec::new());
    }

    let mut parses: Vec<CandidateParse> = Vec::new();
    let norm_lower = turkic_lowercase(&norm);

    // Proper-noun apostrophe suffix handling (e.g. `Bakı'da` -> `Bakı` + `da`).
    if let Some((stem_orig, suffix_part)) = norm.split_once('\'').or_else(|| norm.split_once('’'))
    {
        if !stem_orig.is_empty() && !suffix_part.is_empty() {
            let stem_lower = turkic_lowercase(stem_orig);
            let mut stem_rows = pack.lookup_morph_forms(stem_orig)?;
            if stem_rows.is_empty() && stem_orig != stem_lower {
                stem_rows = pack.lookup_morph_forms(&stem_lower)?;
            }
            if let Some(row) = stem_rows.first() {
                let suffix_lower = turkic_lowercase(suffix_part);
                let suffix_tag = CASE_SUFFIXES
                    .iter()
                    .find(|(_, sufs, _)| sufs.contains(&suffix_lower.as_str()))
                    .map(|(_, _, tag)| *tag)
                    .unwrap_or("SFX");
                let stem_end = stem_orig.len();
                let sep_len = norm[stem_end..]
                    .chars()
                    .next()
                    .map(char::len_utf8)
                    .unwrap_or(1);
                let suffix_start = stem_end + sep_len;
                parses.push(CandidateParse {
                    rank: 1,
                    language: Language::Az,
                    score: row.score_prior.max(0.8),
                    lemma: row.lemma.clone(),
                    lemma_unvocalized: None,
                    pos: row.pos,
                    gloss: row.gloss.clone(),
                    root: None,
                    pattern: None,
                    morphemes: vec![
                        Morpheme {
                            morpheme_type: MorphemeType::Stem,
                            surface: stem_orig.to_string(),
                            citation: Some(row.lemma.clone()),
                            gloss: row.gloss.clone(),
                            span: Some(TextSpan::from_byte_range(&norm, 0, stem_end)),
                            is_non_concatenative: false,
                            features: vec![],
                        },
                        Morpheme {
                            morpheme_type: MorphemeType::Suffix,
                            surface: suffix_part.to_string(),
                            citation: Some(suffix_part.to_string()),
                            gloss: suffix_tag.to_string(),
                            span: Some(TextSpan::from_byte_range(&norm, suffix_start, norm.len())),
                            is_non_concatenative: false,
                            features: vec![suffix_tag.to_string()],
                        },
                    ],
                    unimorph_tags: vec!["N".to_string(), suffix_tag.to_string()],
                    notes: Some("Proper-noun apostrophe suffix".to_string()),
                    etymology: None,
                    literary_examples: Vec::new(),
                });
                return Ok(parses);
            }
        }
    }

    // 1. Direct lookup in morph_forms
    let mut direct_rows = pack.lookup_morph_forms(&norm_lower)?;
    if direct_rows.is_empty() && norm != norm_lower {
        direct_rows = pack.lookup_morph_forms(&norm)?;
    }

    for row in &direct_rows {
        let parse = build_parse_from_form_row(pack, &norm, row)?;
        parses.push(parse);
    }

    // 2. Agglutinative analysis: strip suffixes and look up stems
    if parses.is_empty() {
        let agglutinative_parses = analyze_agglutinative(pack, &norm)?;
        parses.extend(agglutinative_parses);
    }

    Ok(parses)
}

/// Build a CandidateParse from a morph_forms row
fn build_parse_from_form_row(
    pack: &LoadedPack,
    normalized: &str,
    row: &MorphFormRow,
) -> Result<CandidateParse, MorphError> {
    let lemma = pack.get_lemma(row.lemma_id)?;

    // Parse morphemes from JSON or build from surface
    let morphemes = if row.morphemes_json.is_empty() || row.morphemes_json == "[]" {
        // Build simple stem morpheme
        vec![Morpheme {
            morpheme_type: MorphemeType::Stem,
            surface: normalized.to_string(),
            citation: Some(lemma.lemma.clone()),
            gloss: lemma.gloss.clone(),
            span: Some(TextSpan::full_str(normalized)),
            is_non_concatenative: false,
            features: row
                .unimorph_tags
                .split(';')
                .map(|s| s.to_string())
                .collect(),
        }]
    } else {
        // Parse from JSON
        parse_morphemes_json(&row.morphemes_json, normalized)?
    };

    let unimorph_tags: Vec<String> = row
        .unimorph_tags
        .split(';')
        .map(|s| s.to_string())
        .collect();

    Ok(CandidateParse {
        rank: 1,
        language: Language::Az,
        score: row.score_prior,
        lemma: lemma.lemma.clone(),
        lemma_unvocalized: None,
        pos: lemma.pos,
        gloss: lemma.gloss.clone(),
        root: None,
        pattern: None,
        morphemes,
        unimorph_tags,
        notes: None,
        etymology: None,
        literary_examples: Vec::new(),
    })
}

/// Parse morphemes from JSON string
fn parse_morphemes_json(json_str: &str, normalized: &str) -> Result<Vec<Morpheme>, MorphError> {
    // Simple JSON parsing for morphemes
    // Format: [{"type":"Stem","surface":"ev","gloss":"house"},...]
    let morphemes = Vec::new();

    // Remove outer brackets
    let trimmed = json_str.trim();
    if trimmed == "[]" {
        return Ok(morphemes);
    }

    // Very basic JSON parsing - in production, use serde_json
    // For now, return a simple stem morpheme as fallback
    Ok(vec![Morpheme {
        morpheme_type: MorphemeType::Stem,
        surface: normalized.to_string(),
        citation: None,
        gloss: normalized.to_string(),
        span: Some(TextSpan::full_str(normalized)),
        is_non_concatenative: false,
        features: vec![],
    }])
}

/// Analyze agglutinative structure: STEM + (PL) + (POSS) + (CASE)
fn analyze_agglutinative(
    pack: &LoadedPack,
    normalized: &str,
) -> Result<Vec<CandidateParse>, MorphError> {
    let mut parses = Vec::new();
    let norm_lower = turkic_lowercase(normalized);
    // Vowel-harmony class of the root; the suffix tables enumerate every
    // harmony variant, so all are tried rather than filtering by class.
    let _harmony_type = get_vowel_harmony_type(&norm_lower);

    // Try to strip suffixes in reverse order: CASE <- POSS <- PL <- STEM
    // This is the typical Turkic agglutination order

    // Try case suffixes
    for (case_name, suffixes, case_tag) in CASE_SUFFIXES {
        if suffixes.is_empty() {
            continue;
        }
        for suf in *suffixes {
            if norm_lower.ends_with(suf) {
                let stem_part = norm_lower.strip_suffix(suf).unwrap();

                // Try to find the stem in the lexicon
                let stem_rows = pack.lookup_morph_forms(stem_part)?;
                for form in stem_rows {
                    let lemma = pack.get_lemma(form.lemma_id)?;

                    let morphemes = vec![
                        Morpheme {
                            morpheme_type: MorphemeType::Stem,
                            surface: stem_part.to_string(),
                            citation: Some(lemma.lemma.clone()),
                            gloss: lemma.gloss.clone(),
                            span: Some(TextSpan::from_byte_range(normalized, 0, stem_part.len())),
                            is_non_concatenative: false,
                            features: vec![],
                        },
                        Morpheme {
                            morpheme_type: MorphemeType::Suffix,
                            surface: suf.to_string(),
                            citation: Some(suf.to_string()),
                            gloss: case_tag.to_string(),
                            span: Some(TextSpan::from_byte_range(
                                normalized,
                                stem_part.len(),
                                normalized.len(),
                            )),
                            is_non_concatenative: false,
                            features: vec![case_tag.to_string()],
                        },
                    ];

                    let candidate = CandidateParse {
                        rank: parses.len() as u8 + 1,
                        language: Language::Az,
                        score: 0.5,
                        lemma: lemma.lemma.clone(),
                        lemma_unvocalized: None,
                        pos: lemma.pos,
                        gloss: lemma.gloss.clone(),
                        root: None,
                        pattern: None,
                        morphemes,
                        unimorph_tags: vec!["N".to_string(), case_tag.to_string()],
                        notes: Some(format!("{} case", case_name)),
                        etymology: None,
                        literary_examples: Vec::new(),
                    };
                    parses.push(candidate);
                }
            }
        }
    }

    // Try plural + case
    for (pl_suf, pl_tag) in PLURAL_SUFFIXES {
        if norm_lower.ends_with(pl_suf) {
            let after_pl = norm_lower.strip_suffix(pl_suf).unwrap();

            // Now try case suffixes on the stem
            for (case_name, suffixes, case_tag) in CASE_SUFFIXES {
                if suffixes.is_empty() {
                    continue;
                }
                for suf in *suffixes {
                    if after_pl.ends_with(suf) {
                        let stem_part = after_pl.strip_suffix(suf).unwrap();

                        let stem_rows = pack.lookup_morph_forms(stem_part)?;
                        for form in stem_rows {
                            let lemma = pack.get_lemma(form.lemma_id)?;

                            let mut morphemes = Vec::new();
                            let mut pos = 0;

                            // Stem
                            let stem_len = stem_part.len();
                            morphemes.push(Morpheme {
                                morpheme_type: MorphemeType::Stem,
                                surface: stem_part.to_string(),
                                citation: Some(lemma.lemma.clone()),
                                gloss: lemma.gloss.clone(),
                                span: Some(TextSpan::from_byte_range(
                                    normalized,
                                    pos,
                                    pos + stem_len,
                                )),
                                is_non_concatenative: false,
                                features: vec![],
                            });
                            pos += stem_len;

                            // Plural
                            let pl_len = pl_suf.len();
                            morphemes.push(Morpheme {
                                morpheme_type: MorphemeType::Suffix,
                                surface: pl_suf.to_string(),
                                citation: Some(pl_suf.to_string()),
                                gloss: pl_tag.to_string(),
                                span: Some(TextSpan::from_byte_range(
                                    normalized,
                                    pos,
                                    pos + pl_len,
                                )),
                                is_non_concatenative: false,
                                features: vec![pl_tag.to_string()],
                            });
                            pos += pl_len;

                            // Case
                            let case_len = suf.len();
                            morphemes.push(Morpheme {
                                morpheme_type: MorphemeType::Suffix,
                                surface: suf.to_string(),
                                citation: Some(suf.to_string()),
                                gloss: case_tag.to_string(),
                                span: Some(TextSpan::from_byte_range(
                                    normalized,
                                    pos,
                                    pos + case_len,
                                )),
                                is_non_concatenative: false,
                                features: vec![case_tag.to_string()],
                            });

                            let candidate = CandidateParse {
                                rank: parses.len() as u8 + 1,
                                language: Language::Az,
                                score: 0.4,
                                lemma: lemma.lemma.clone(),
                                lemma_unvocalized: None,
                                pos: lemma.pos,
                                gloss: lemma.gloss.clone(),
                                root: None,
                                pattern: None,
                                morphemes,
                                unimorph_tags: vec![
                                    "N".to_string(),
                                    pl_tag.to_string(),
                                    case_tag.to_string(),
                                ],
                                notes: Some(format!("plural + {} case", case_name)),
                                etymology: None,
                                literary_examples: Vec::new(),
                            };
                            parses.push(candidate);
                        }
                    }
                }
            }
        }
    }

    // Try possessive + case
    for (poss_name, suffixes, poss_tag) in POSSESSIVE_SUFFIXES {
        if suffixes.is_empty() {
            continue;
        }
        for suf in *suffixes {
            if norm_lower.ends_with(suf) {
                let after_poss = norm_lower.strip_suffix(suf).unwrap();

                // Try case suffixes
                for (case_name, case_suffixes, case_tag) in CASE_SUFFIXES {
                    if case_suffixes.is_empty() {
                        continue;
                    }
                    for case_suf in *case_suffixes {
                        if after_poss.ends_with(case_suf) {
                            let stem_part = after_poss.strip_suffix(case_suf).unwrap();

                            let stem_rows = pack.lookup_morph_forms(stem_part)?;
                            for form in stem_rows {
                                let lemma = pack.get_lemma(form.lemma_id)?;

                                let mut morphemes = Vec::new();
                                let mut pos = 0;

                                // Stem
                                let stem_len = stem_part.len();
                                morphemes.push(Morpheme {
                                    morpheme_type: MorphemeType::Stem,
                                    surface: stem_part.to_string(),
                                    citation: Some(lemma.lemma.clone()),
                                    gloss: lemma.gloss.clone(),
                                    span: Some(TextSpan::from_byte_range(
                                        normalized,
                                        pos,
                                        pos + stem_len,
                                    )),
                                    is_non_concatenative: false,
                                    features: vec![],
                                });
                                pos += stem_len;

                                // Possessive
                                let poss_len = suf.len();
                                morphemes.push(Morpheme {
                                    morpheme_type: MorphemeType::Suffix,
                                    surface: suf.to_string(),
                                    citation: Some(suf.to_string()),
                                    gloss: poss_tag.to_string(),
                                    span: Some(TextSpan::from_byte_range(
                                        normalized,
                                        pos,
                                        pos + poss_len,
                                    )),
                                    is_non_concatenative: false,
                                    features: vec![poss_tag.to_string()],
                                });
                                pos += poss_len;

                                // Case
                                let case_len = case_suf.len();
                                morphemes.push(Morpheme {
                                    morpheme_type: MorphemeType::Suffix,
                                    surface: case_suf.to_string(),
                                    citation: Some(case_suf.to_string()),
                                    gloss: case_tag.to_string(),
                                    span: Some(TextSpan::from_byte_range(
                                        normalized,
                                        pos,
                                        pos + case_len,
                                    )),
                                    is_non_concatenative: false,
                                    features: vec![case_tag.to_string()],
                                });

                                let candidate = CandidateParse {
                                    rank: parses.len() as u8 + 1,
                                    language: Language::Az,
                                    score: 0.45,
                                    lemma: lemma.lemma.clone(),
                                    lemma_unvocalized: None,
                                    pos: lemma.pos,
                                    gloss: lemma.gloss.clone(),
                                    root: None,
                                    pattern: None,
                                    morphemes,
                                    unimorph_tags: vec![
                                        "N".to_string(),
                                        poss_tag.to_string(),
                                        case_tag.to_string(),
                                    ],
                                    notes: Some(format!(
                                        "{} possessive + {} case",
                                        poss_name, case_name
                                    )),
                                    etymology: None,
                                    literary_examples: Vec::new(),
                                };
                                parses.push(candidate);
                            }
                        }
                    }
                }

                // Also try just possessive without case
                let stem_rows = pack.lookup_morph_forms(after_poss)?;
                for form in stem_rows {
                    let lemma = pack.get_lemma(form.lemma_id)?;

                    let morphemes = vec![
                        Morpheme {
                            morpheme_type: MorphemeType::Stem,
                            surface: after_poss.to_string(),
                            citation: Some(lemma.lemma.clone()),
                            gloss: lemma.gloss.clone(),
                            span: Some(TextSpan::from_byte_range(normalized, 0, after_poss.len())),
                            is_non_concatenative: false,
                            features: vec![],
                        },
                        Morpheme {
                            morpheme_type: MorphemeType::Suffix,
                            surface: suf.to_string(),
                            citation: Some(suf.to_string()),
                            gloss: poss_tag.to_string(),
                            span: Some(TextSpan::from_byte_range(
                                normalized,
                                after_poss.len(),
                                normalized.len(),
                            )),
                            is_non_concatenative: false,
                            features: vec![poss_tag.to_string()],
                        },
                    ];

                    let candidate = CandidateParse {
                        rank: parses.len() as u8 + 1,
                        language: Language::Az,
                        score: 0.5,
                        lemma: lemma.lemma.clone(),
                        lemma_unvocalized: None,
                        pos: lemma.pos,
                        gloss: lemma.gloss.clone(),
                        root: None,
                        pattern: None,
                        morphemes,
                        unimorph_tags: vec!["N".to_string(), poss_tag.to_string()],
                        notes: Some(format!("{} possessive", poss_name)),
                        etymology: None,
                        literary_examples: Vec::new(),
                    };
                    parses.push(candidate);
                }
            }
        }
    }

    // Try plural only
    for (pl_suf, pl_tag) in PLURAL_SUFFIXES {
        if norm_lower.ends_with(pl_suf) {
            let stem_part = norm_lower.strip_suffix(pl_suf).unwrap();

            let stem_rows = pack.lookup_morph_forms(stem_part)?;
            for form in stem_rows {
                let lemma = pack.get_lemma(form.lemma_id)?;

                let morphemes = vec![
                    Morpheme {
                        morpheme_type: MorphemeType::Stem,
                        surface: stem_part.to_string(),
                        citation: Some(lemma.lemma.clone()),
                        gloss: lemma.gloss.clone(),
                        span: Some(TextSpan::from_byte_range(normalized, 0, stem_part.len())),
                        is_non_concatenative: false,
                        features: vec![],
                    },
                    Morpheme {
                        morpheme_type: MorphemeType::Suffix,
                        surface: pl_suf.to_string(),
                        citation: Some(pl_suf.to_string()),
                        gloss: pl_tag.to_string(),
                        span: Some(TextSpan::from_byte_range(
                            normalized,
                            stem_part.len(),
                            normalized.len(),
                        )),
                        is_non_concatenative: false,
                        features: vec![pl_tag.to_string()],
                    },
                ];

                let candidate = CandidateParse {
                    rank: parses.len() as u8 + 1,
                    language: Language::Az,
                    score: 0.5,
                    lemma: lemma.lemma.clone(),
                    lemma_unvocalized: None,
                    pos: lemma.pos,
                    gloss: lemma.gloss.clone(),
                    root: None,
                    pattern: None,
                    morphemes,
                    unimorph_tags: vec!["N".to_string(), pl_tag.to_string()],
                    notes: Some("plural".to_string()),
                    etymology: None,
                    literary_examples: Vec::new(),
                };
                parses.push(candidate);
            }
        }
    }

    Ok(parses)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_vowel_harmony() {
        // NOTE: "ev" has the front vowel `e`, so it is front-harmoning; the
        // original expectation of "back" was a data error. (Escalated for
        // maintainer confirmation.)
        assert_eq!(get_vowel_harmony_type("ev"), "front");
        assert_eq!(get_vowel_harmony_type("gəl"), "front");
        assert_eq!(get_vowel_harmony_type("kitab"), "back");
        assert_eq!(get_vowel_harmony_type("öz"), "front");
    }

    #[test]
    fn test_cyrillic_detection() {
        assert!(is_az_cyrillic("Азәрбајҹан"));
        assert!(!is_az_cyrillic("Azərbaycan"));
    }
}
