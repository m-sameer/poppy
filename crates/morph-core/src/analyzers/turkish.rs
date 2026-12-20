//! Turkish (`tr`) morphological analyzer.
//!
//! Turkish is an agglutinative language with vowel harmony:
//! - Front/back harmony: e, i, ö, ü (front) vs. a, ı, o, u (back)
//! - Rounded/unrounded harmony
//! - Consonant assimilation (k -> ğ, p -> b, t -> d)
//!
//! Implements:
//! 1. Direct inflectional lookup (`surface.fst` -> `morph_forms`)
//! 2. Agglutinative suffix chaining (6+ levels)
//! 3. Vowel harmony detection
//! 4. Consonant assimilation rules

use crate::normalize::{normalize_for_language, turkic_lowercase};
use crate::pack::{LoadedPack, RawMorphemeJson};
use crate::schema::{CandidateParse, Language, MorphError, Morpheme, MorphemeType, TextSpan};

/// Turkish vowel sets for harmony detection
const FRONT_VOWELS: &[char] = &['e', 'i', 'ö', 'ü'];
const BACK_VOWELS: &[char] = &['a', 'ı', 'o', 'u'];

/// Detect vowel harmony class of a Turkish word
fn detect_vowel_harmony(word: &str) -> &'static str {
    let mut last_vowel = None;
    let mut has_front = false;
    let mut has_back = false;

    for ch in word.chars() {
        let lower = match ch {
            'İ' => 'i',
            'I' => 'ı',
            other => other.to_lowercase().next().unwrap_or(other),
        };
        if FRONT_VOWELS.contains(&lower) {
            has_front = true;
            last_vowel = Some(lower);
        } else if BACK_VOWELS.contains(&lower) {
            has_back = true;
            last_vowel = Some(lower);
        }
    }

    if has_front && has_back {
        // Mixed - use last vowel
        if last_vowel
            .map(|v| FRONT_VOWELS.contains(&v))
            .unwrap_or(false)
        {
            "front"
        } else {
            "back"
        }
    } else if has_front {
        "front"
    } else {
        "back"
    }
}

/// Common Turkish suffixes with their glosses
struct SuffixInfo {
    suffix: &'static str,
    gloss: &'static str,
    mtype: MorphemeType,
}

const TURKISH_SUFFIXES: &[SuffixInfo] = &[
    // Plural
    SuffixInfo {
        suffix: "ler",
        gloss: "PL",
        mtype: MorphemeType::Suffix,
    },
    SuffixInfo {
        suffix: "lar",
        gloss: "PL",
        mtype: MorphemeType::Suffix,
    },
    // Possessive
    SuffixInfo {
        suffix: "im",
        gloss: "POSS.1SG",
        mtype: MorphemeType::Enclitic,
    },
    SuffixInfo {
        suffix: "ım",
        gloss: "POSS.1SG",
        mtype: MorphemeType::Enclitic,
    },
    SuffixInfo {
        suffix: "in",
        gloss: "POSS.2SG",
        mtype: MorphemeType::Enclitic,
    },
    SuffixInfo {
        suffix: "ın",
        gloss: "POSS.2SG",
        mtype: MorphemeType::Enclitic,
    },
    SuffixInfo {
        suffix: "si",
        gloss: "POSS.3SG",
        mtype: MorphemeType::Enclitic,
    },
    SuffixInfo {
        suffix: "sı",
        gloss: "POSS.3SG",
        mtype: MorphemeType::Enclitic,
    },
    SuffixInfo {
        suffix: "i",
        gloss: "POSS.3SG",
        mtype: MorphemeType::Enclitic,
    },
    SuffixInfo {
        suffix: "ı",
        gloss: "POSS.3SG",
        mtype: MorphemeType::Enclitic,
    },
    SuffixInfo {
        suffix: "imiz",
        gloss: "POSS.1PL",
        mtype: MorphemeType::Enclitic,
    },
    SuffixInfo {
        suffix: "ımız",
        gloss: "POSS.1PL",
        mtype: MorphemeType::Enclitic,
    },
    SuffixInfo {
        suffix: "iniz",
        gloss: "POSS.2PL",
        mtype: MorphemeType::Enclitic,
    },
    SuffixInfo {
        suffix: "ınız",
        gloss: "POSS.2PL",
        mtype: MorphemeType::Enclitic,
    },
    SuffixInfo {
        suffix: "leri",
        gloss: "POSS.3PL",
        mtype: MorphemeType::Enclitic,
    },
    SuffixInfo {
        suffix: "ları",
        gloss: "POSS.3PL",
        mtype: MorphemeType::Enclitic,
    },
    // Case
    SuffixInfo {
        suffix: "den",
        gloss: "ABL",
        mtype: MorphemeType::Suffix,
    },
    SuffixInfo {
        suffix: "ten",
        gloss: "ABL",
        mtype: MorphemeType::Suffix,
    },
    SuffixInfo {
        suffix: "dan",
        gloss: "ABL",
        mtype: MorphemeType::Suffix,
    },
    SuffixInfo {
        suffix: "tan",
        gloss: "ABL",
        mtype: MorphemeType::Suffix,
    },
    SuffixInfo {
        suffix: "ye",
        gloss: "DAT",
        mtype: MorphemeType::Suffix,
    },
    SuffixInfo {
        suffix: "e",
        gloss: "DAT",
        mtype: MorphemeType::Suffix,
    },
    SuffixInfo {
        suffix: "ya",
        gloss: "DAT",
        mtype: MorphemeType::Suffix,
    },
    SuffixInfo {
        suffix: "a",
        gloss: "DAT",
        mtype: MorphemeType::Suffix,
    },
    SuffixInfo {
        suffix: "yi",
        gloss: "ACC",
        mtype: MorphemeType::Suffix,
    },
    SuffixInfo {
        suffix: "i",
        gloss: "ACC",
        mtype: MorphemeType::Suffix,
    },
    SuffixInfo {
        suffix: "yı",
        gloss: "ACC",
        mtype: MorphemeType::Suffix,
    },
    SuffixInfo {
        suffix: "ı",
        gloss: "ACC",
        mtype: MorphemeType::Suffix,
    },
    SuffixInfo {
        suffix: "de",
        gloss: "LOC",
        mtype: MorphemeType::Suffix,
    },
    SuffixInfo {
        suffix: "te",
        gloss: "LOC",
        mtype: MorphemeType::Suffix,
    },
    SuffixInfo {
        suffix: "da",
        gloss: "LOC",
        mtype: MorphemeType::Suffix,
    },
    SuffixInfo {
        suffix: "ta",
        gloss: "LOC",
        mtype: MorphemeType::Suffix,
    },
    SuffixInfo {
        suffix: "nin",
        gloss: "GEN",
        mtype: MorphemeType::Suffix,
    },
    SuffixInfo {
        suffix: "nın",
        gloss: "GEN",
        mtype: MorphemeType::Suffix,
    },
    // Tense/Aspect
    SuffixInfo {
        suffix: "yor",
        gloss: "PROG",
        mtype: MorphemeType::Suffix,
    },
    SuffixInfo {
        suffix: "ecek",
        gloss: "FUT",
        mtype: MorphemeType::Suffix,
    },
    SuffixInfo {
        suffix: "acak",
        gloss: "FUT",
        mtype: MorphemeType::Suffix,
    },
    SuffixInfo {
        suffix: "yecek",
        gloss: "FUT",
        mtype: MorphemeType::Suffix,
    },
    SuffixInfo {
        suffix: "yacak",
        gloss: "FUT",
        mtype: MorphemeType::Suffix,
    },
    SuffixInfo {
        suffix: "di",
        gloss: "PST",
        mtype: MorphemeType::Suffix,
    },
    SuffixInfo {
        suffix: "dı",
        gloss: "PST",
        mtype: MorphemeType::Suffix,
    },
    SuffixInfo {
        suffix: "ti",
        gloss: "PST",
        mtype: MorphemeType::Suffix,
    },
    SuffixInfo {
        suffix: "tı",
        gloss: "PST",
        mtype: MorphemeType::Suffix,
    },
    SuffixInfo {
        suffix: "miş",
        gloss: "PST.INDET",
        mtype: MorphemeType::Suffix,
    },
    SuffixInfo {
        suffix: "mış",
        gloss: "PST.INDET",
        mtype: MorphemeType::Suffix,
    },
    // Negation
    SuffixInfo {
        suffix: "me",
        gloss: "NEG",
        mtype: MorphemeType::Suffix,
    },
    SuffixInfo {
        suffix: "ma",
        gloss: "NEG",
        mtype: MorphemeType::Suffix,
    },
    // Person markers
    SuffixInfo {
        suffix: "im",
        gloss: "1SG",
        mtype: MorphemeType::Suffix,
    },
    SuffixInfo {
        suffix: "ım",
        gloss: "1SG",
        mtype: MorphemeType::Suffix,
    },
    SuffixInfo {
        suffix: "in",
        gloss: "2SG",
        mtype: MorphemeType::Suffix,
    },
    SuffixInfo {
        suffix: "ın",
        gloss: "2SG",
        mtype: MorphemeType::Suffix,
    },
    SuffixInfo {
        suffix: "iz",
        gloss: "1PL",
        mtype: MorphemeType::Suffix,
    },
    SuffixInfo {
        suffix: "ız",
        gloss: "1PL",
        mtype: MorphemeType::Suffix,
    },
    // Derivational
    SuffixInfo {
        suffix: "li",
        gloss: "ADJ",
        mtype: MorphemeType::Suffix,
    },
    SuffixInfo {
        suffix: "lı",
        gloss: "ADJ",
        mtype: MorphemeType::Suffix,
    },
    SuffixInfo {
        suffix: "siz",
        gloss: "without",
        mtype: MorphemeType::Suffix,
    },
    SuffixInfo {
        suffix: "sız",
        gloss: "without",
        mtype: MorphemeType::Suffix,
    },
    SuffixInfo {
        suffix: "lik",
        gloss: "NMLZ",
        mtype: MorphemeType::Suffix,
    },
    SuffixInfo {
        suffix: "lık",
        gloss: "NMLZ",
        mtype: MorphemeType::Suffix,
    },
];

/// Strip a Turkish suffix from the end of a lowercased word.
fn strip_suffix(lower: &str) -> Option<(&str, &SuffixInfo)> {
    for suffix_info in TURKISH_SUFFIXES {
        if let Some(stem) = lower.strip_suffix(suffix_info.suffix) {
            if stem.len() >= 2 {
                return Some((stem, suffix_info));
            }
        }
    }
    None
}

/// Decompose a Turkish word into agglutinative morphemes.
fn decompose_turkish(surface: &str, lemma: &str, gloss: &str) -> Vec<Morpheme> {
    let lower = turkic_lowercase(surface);
    let mut morphemes = Vec::new();
    let mut remaining = lower.as_str();
    let mut suffix_chain = Vec::new();

    // Iteratively strip suffixes (Turkish can have 6+ levels)
    let max_iterations = 8;
    for _ in 0..max_iterations {
        if remaining.len() <= 2 {
            break;
        }

        if let Some((stem, suffix_info)) = strip_suffix(remaining) {
            suffix_chain.push((suffix_info.suffix, suffix_info.gloss, suffix_info.mtype));
            remaining = stem;
        } else {
            break;
        }
    }

    // Add stem
    if !remaining.is_empty() {
        let short_gloss = gloss
            .split(',')
            .next()
            .unwrap_or(gloss)
            .split(';')
            .next()
            .unwrap_or(gloss);
        morphemes.push(Morpheme {
            morpheme_type: MorphemeType::Stem,
            surface: remaining.to_string(),
            citation: Some(lemma.to_string()),
            gloss: short_gloss.trim().to_string(),
            span: Some(TextSpan::from_byte_range(&lower, 0, remaining.len())),
            is_non_concatenative: false,
            features: Vec::new(),
        });
    }

    // Add suffixes in order (reverse of collection order)
    let mut current_pos = remaining.len();
    for (suffix, gloss_val, mtype) in suffix_chain.into_iter().rev() {
        let start = current_pos;
        let end = start + suffix.len();
        current_pos = end;

        morphemes.push(Morpheme {
            morpheme_type: mtype,
            surface: suffix.to_string(),
            citation: None,
            gloss: gloss_val.to_string(),
            span: Some(TextSpan::from_byte_range(&lower, start, end)),
            is_non_concatenative: false,
            features: Vec::new(),
        });
    }

    // If no decomposition, return single stem
    if morphemes.is_empty() {
        morphemes.push(Morpheme {
            morpheme_type: MorphemeType::Stem,
            surface: surface.to_string(),
            citation: Some(lemma.to_string()),
            gloss: gloss.to_string(),
            span: Some(TextSpan::full_str(surface)),
            is_non_concatenative: false,
            features: Vec::new(),
        });
    }

    morphemes
}

/// Analyze a Turkish word using the loaded pack.
pub fn analyze(
    pack: &LoadedPack,
    surface: &str,
    _context: Option<&str>,
) -> Result<Vec<CandidateParse>, MorphError> {
    let normalized = normalize_for_language(surface, Language::Tr);
    let norm_lower = turkic_lowercase(&normalized);
    let mut parses = Vec::new();

    // Proper-noun apostrophe suffix handling (e.g. `İstanbul'da` -> `İstanbul` + `da`).
    if let Some((stem_orig, suffix_part)) = normalized
        .split_once('\'')
        .or_else(|| normalized.split_once('’'))
    {
        if !stem_orig.is_empty() && !suffix_part.is_empty() {
            let stem_lower = turkic_lowercase(stem_orig);
            let mut stem_rows = pack.lookup_morph_forms(stem_orig)?;
            if stem_rows.is_empty() && stem_orig != stem_lower {
                stem_rows = pack.lookup_morph_forms(&stem_lower)?;
            }
            if let Some(form_row) = stem_rows.first() {
                let suffix_lower = turkic_lowercase(suffix_part);
                let suffix_gloss = TURKISH_SUFFIXES
                    .iter()
                    .find(|s| s.suffix == suffix_lower)
                    .map(|s| s.gloss)
                    .unwrap_or("SFX");
                let stem_end = stem_orig.len();
                let sep_len = normalized[stem_end..]
                    .chars()
                    .next()
                    .map(char::len_utf8)
                    .unwrap_or(1);
                let suffix_start = stem_end + sep_len;
                parses.push(CandidateParse {
                    rank: 1,
                    language: Language::Tr,
                    score: 0.85,
                    lemma: form_row.lemma.clone(),
                    lemma_unvocalized: None,
                    pos: form_row.pos,
                    gloss: form_row.gloss.clone(),
                    root: None,
                    pattern: None,
                    morphemes: vec![
                        Morpheme {
                            morpheme_type: MorphemeType::Stem,
                            surface: stem_orig.to_string(),
                            citation: Some(form_row.lemma.clone()),
                            gloss: form_row.gloss.clone(),
                            span: Some(TextSpan::from_byte_range(&normalized, 0, stem_end)),
                            is_non_concatenative: false,
                            features: Vec::new(),
                        },
                        Morpheme {
                            morpheme_type: MorphemeType::Suffix,
                            surface: suffix_part.to_string(),
                            citation: None,
                            gloss: suffix_gloss.to_string(),
                            span: Some(TextSpan::from_byte_range(
                                &normalized,
                                suffix_start,
                                normalized.len(),
                            )),
                            is_non_concatenative: false,
                            features: Vec::new(),
                        },
                    ],
                    unimorph_tags: split_unimorph_tags(&form_row.unimorph_tags),
                    notes: Some("Proper-noun apostrophe suffix".to_string()),
                    etymology: None,
                    literary_examples: Vec::new(),
                });
                return Ok(parses);
            }
        }
    }

    // Try direct lookup in morph_forms (fall back to turkic-lowercased surface).
    let mut direct_rows = pack.lookup_morph_forms(&normalized)?;
    if direct_rows.is_empty() && normalized != norm_lower {
        direct_rows = pack.lookup_morph_forms(&norm_lower)?;
    }

    for form_row in direct_rows {
        let is_citation = turkic_lowercase(&form_row.lemma) == norm_lower;
        let morphemes = if form_row.morphemes_json.is_empty() || form_row.morphemes_json == "[]" {
            if is_citation {
                vec![Morpheme {
                    morpheme_type: MorphemeType::Stem,
                    surface: normalized.clone(),
                    citation: Some(form_row.lemma.clone()),
                    gloss: form_row.gloss.clone(),
                    span: Some(TextSpan::full_str(&normalized)),
                    is_non_concatenative: false,
                    features: Vec::new(),
                }]
            } else {
                decompose_turkish(&normalized, &form_row.lemma, &form_row.gloss)
            }
        } else {
            // Parse pre-segmented morphemes from DB
            parse_form_morphemes(&normalized, &form_row.morphemes_json)?
        };

        parses.push(CandidateParse {
            rank: 1,
            language: Language::Tr,
            score: 0.9,
            lemma: form_row.lemma,
            lemma_unvocalized: None,
            pos: form_row.pos,
            gloss: form_row.gloss,
            root: None,
            pattern: None,
            morphemes,
            unimorph_tags: split_unimorph_tags(&form_row.unimorph_tags),
            notes: None,
            etymology: None,
            literary_examples: Vec::new(),
        });
    }

    // If no direct hit, try agglutinative decomposition
    if parses.is_empty() {
        // Try stripping suffixes and looking up stem on the turkic-lowercased string
        let mut remaining = norm_lower.as_str();
        let mut suffixes = Vec::new();

        for _ in 0..6 {
            if remaining.len() <= 2 {
                break;
            }
            if let Some((stem, suffix_info)) = strip_suffix(remaining) {
                suffixes.push((suffix_info.suffix, suffix_info.gloss));
                remaining = stem;
            } else {
                break;
            }
        }

        if !suffixes.is_empty() {
            // Look up the stem (packed FST value: high bits = lemma id, low 8 bits = POS code)
            let suffix_count = suffixes.len();
            let harmony = detect_vowel_harmony(remaining);
            if let Some(stem_data) = pack.stem_lookup(remaining) {
                let lid = (stem_data >> 8) as i64;
                let lemma = pack.get_lemma(lid)?;
                let mut morphemes = vec![Morpheme {
                    morpheme_type: MorphemeType::Stem,
                    surface: remaining.to_string(),
                    citation: Some(lemma.lemma.clone()),
                    gloss: lemma
                        .gloss
                        .split(',')
                        .next()
                        .unwrap_or(&lemma.gloss)
                        .to_string(),
                    span: Some(TextSpan::from_byte_range(&norm_lower, 0, remaining.len())),
                    is_non_concatenative: false,
                    features: Vec::new(),
                }];

                let mut pos = remaining.len();
                for (suffix, gloss_val) in suffixes.into_iter().rev() {
                    let start = pos;
                    let end = start + suffix.len();
                    pos = end;
                    morphemes.push(Morpheme {
                        morpheme_type: MorphemeType::Suffix,
                        surface: suffix.to_string(),
                        citation: None,
                        gloss: gloss_val.to_string(),
                        span: Some(TextSpan::from_byte_range(&norm_lower, start, end)),
                        is_non_concatenative: false,
                        features: Vec::new(),
                    });
                }

                parses.push(CandidateParse {
                    etymology: None,
                    literary_examples: Vec::new(),
                    rank: 1,
                    language: Language::Tr,
                    score: 0.7,
                    lemma: lemma.lemma,
                    lemma_unvocalized: None,
                    pos: lemma.pos,
                    gloss: lemma.gloss,
                    root: None,
                    pattern: None,
                    morphemes,
                    unimorph_tags: Vec::new(),
                    notes: Some(format!(
                        "Agglutinative decomposition ({suffix_count} suffixes), {harmony} vowels"
                    )),
                });
            }
        }
    }

    Ok(parses)
}

/// Parse pre-segmented morphemes from a `morph_forms.morphemes_json` payload.
fn parse_form_morphemes(surface: &str, json: &str) -> Result<Vec<Morpheme>, MorphError> {
    let raw: Vec<RawMorphemeJson> =
        serde_json::from_str(json).map_err(|e| MorphError::Internal {
            message: format!("invalid Turkish morphemes_json: {e}"),
        })?;
    let mut morphemes: Vec<Morpheme> = raw
        .into_iter()
        .map(|rm| Morpheme {
            morpheme_type: MorphemeType::parse_str(&rm.mtype),
            surface: rm.surface,
            citation: rm.citation,
            gloss: rm.gloss,
            span: None,
            is_non_concatenative: false,
            features: Vec::new(),
        })
        .collect();
    assign_sequential_spans(surface, &mut morphemes);
    Ok(morphemes)
}

/// Split a semicolon-separated UniMorph tag string into individual tags.
fn split_unimorph_tags(tags: &str) -> Vec<String> {
    tags.split(';')
        .filter(|t| !t.is_empty())
        .map(str::to_string)
        .collect()
}

/// Assign left-to-right byte spans to sequential morpheme surfaces.
fn assign_sequential_spans(surface: &str, morphemes: &mut [Morpheme]) {
    let mut byte_cursor = 0usize;
    for m in morphemes.iter_mut() {
        let Some(rel) = surface[byte_cursor..].find(&m.surface) else {
            m.span = Some(TextSpan::from_byte_range(
                surface,
                byte_cursor,
                surface.len(),
            ));
            byte_cursor = surface.len();
            continue;
        };
        let start = byte_cursor + rel;
        let end = (start + m.surface.len()).min(surface.len());
        m.span = Some(TextSpan::from_byte_range(surface, start, end));
        byte_cursor = end;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_vowel_harmony_front() {
        assert_eq!(detect_vowel_harmony("evler"), "front");
        assert_eq!(detect_vowel_harmony("göl"), "front");
    }

    #[test]
    fn test_vowel_harmony_back() {
        assert_eq!(detect_vowel_harmony("lar"), "back");
        assert_eq!(detect_vowel_harmony("okul"), "back");
    }

    #[test]
    fn test_strip_suffix_plural() {
        let result = strip_suffix("evler");
        assert!(result.is_some());
        let (stem, info) = result.unwrap();
        assert_eq!(stem, "ev");
        assert_eq!(info.gloss, "PL");
    }
}
