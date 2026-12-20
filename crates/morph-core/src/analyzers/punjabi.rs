//! Punjabi (`pa`) morphological analyzer (`SPEC.md §4.3`).
//!
//! Supports both Gurmukhi (U+0A00..U+0A7F) and Shahmukhi (Perso-Arabic) scripts.
//!
//! Combines:
//! 1. Script detection (Gurmukhi vs Shahmukhi) and orthographic normalization
//! 2. Direct inflection lookup (`surface.fst` -> `morph_forms`)
//! 3. Verb stem decomposition for tense/aspect/person marking
//! 4. Noun inflection (gender, number, case: direct/oblique/vocative)
//! 5. Causative derivation (ਆ, ਵਾ suffixes)
//! 6. Context-window postposition detection for case analysis.
//!
//! Punjabi linguistic features:
//! - Tonal system (high, mid, low) - unique among Indo-Aryan languages
//! - Ergative-absolutive alignment in past tense
//! - Gender (masc/fem), number (sg/pl), case (direct/oblique/vocative)
//! - Causative suffixes: -ਆ (-ā), -ਵਾ (-vā)

use crate::normalize::{is_gurmukhi, normalize_punjabi};
use crate::pack::{LoadedPack, MorphFormRow};
use crate::schema::{
    CandidateParse, Language, MorphError, Morpheme, MorphemeType, PartOfSpeech, TextSpan,
};

const VERB_ENDINGS: &[(&str, &str, &[&str])] = &[
    ("ਾਂ", "1PL", &["1", "PL"]),
    ("ੋ", "2PL", &["2", "PL"]),
    ("ਦੇ", "2PL.HAB", &["2", "PL", "HAB"]),
    ("ਦਾ", "MSG.HAB", &["MASC", "SG", "HAB"]),
    ("ਦੀ", "FSG.HAB", &["FEM", "SG", "HAB"]),
    ("ਦੇ", "MPL.HAB", &["MASC", "PL", "HAB"]),
    ("ਦੀਆਂ", "FPL.HAB", &["FEM", "PL", "HAB"]),
    ("ਮ", "1SG", &["1", "SG"]),
    ("ਏਂ", "1SG", &["1", "SG"]),
    ("ਏ", "2SG", &["2", "SG"]),
    ("ਐ", "3SG", &["3", "SG"]),
    ("ਦੇ", "3PL", &["3", "PL"]),
    ("ਦੀਆਂ", "3FPL", &["3", "FEM", "PL"]),
];

/// Possessive enclitics (`-ਣੀਏ` / `-ਣা` / `-ਣਾਂ`).
///
/// Reserved for future possessive-enclitic decomposition; not yet consumed by
/// the current `analyze` path (kept for data-model completeness).
#[allow(dead_code)]
const POSS_ENCLITICS: &[(&str, &str, &str)] = &[
    ("ਣੀਏ", "our (PSS1P)", "PSS1P"),
    ("ਣਾ", "your (PSS2P)", "PSS2P"),
    ("ਣਾਂ", "their (PSS3P)", "PSS3P"),
    ("ਣਾ", "my (PSS1S)", "PSS1S"),
    ("ਣੀ", "your (PSS2S)", "PSS2S"),
    ("ਣਾ", "his/her (PSS3S)", "PSS3S"),
];

/// Derivational noun-forming suffixes (`-ਵਾਦ` / `-ਤ` / `-ਪਣ`).
///
/// Reserved for future derivational-noun decomposition; not yet consumed by
/// the current `analyze` path (kept for data-model completeness).
#[allow(dead_code)]
const DERIV_NOUN_SUFFIXES: &[(&str, &str)] = &[
    ("ਵਾਦ", "ism/philosophy"),
    ("ਤਾ", "ness/quality"),
    ("ਪਣ", "ness/state"),
    ("ਈ", "ness/quality"),
    ("ਤ", "ness"),
];

pub fn analyze(
    pack: &LoadedPack,
    surface: &str,
    context: Option<&str>,
) -> Result<Vec<CandidateParse>, MorphError> {
    let norm = normalize_punjabi(surface);
    if norm.is_empty() {
        return Ok(Vec::new());
    }

    let mut parses: Vec<CandidateParse> = Vec::new();

    // 1. Direct lookup
    let direct_rows = pack.lookup_morph_forms(&norm)?;
    for row in &direct_rows {
        parses.push(parse_from_morph_row(&norm, row));
    }

    // 2. Verbal decomposition (tense/aspect/person)
    parses.extend(analyze_verb(pack, &norm)?);

    // 3. Nominal / adjectival decomposition (gender, number, case)
    parses.extend(analyze_nominal_and_adj(pack, &norm)?);

    // 4. Causative derivation analysis
    parses.extend(analyze_causative(pack, &norm)?);

    // 5. Context-window postposition detection for case analysis
    if let Some(ctx) = context {
        parses.extend(analyze_with_postpositions(pack, &norm, ctx)?);
    }

    Ok(parses)
}

fn parse_from_morph_row(norm: &str, row: &MorphFormRow) -> CandidateParse {
    let tags: Vec<String> = row
        .unimorph_tags
        .split(';')
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect();
    let freq_term = ((row.log_freq + 10.0) / 10.0).clamp(0.05, 1.0);
    let score = (0.50 + 0.25 * freq_term + 0.15 * row.score_prior).clamp(0.1, 0.90);

    CandidateParse {
        rank: 0,
        language: Language::Pa,
        score,
        lemma: row.lemma.clone(),
        lemma_unvocalized: row.lemma_unvocalized.clone(),
        pos: row.pos,
        gloss: row.gloss.clone(),
        root: None,
        pattern: None,
        morphemes: vec![Morpheme {
            morpheme_type: MorphemeType::Stem,
            surface: norm.to_string(),
            citation: Some(row.lemma.clone()),
            gloss: short_gloss(&row.gloss, &row.lemma),
            span: Some(TextSpan::full_str(norm)),
            is_non_concatenative: false,
            features: tags.clone(),
        }],
        unimorph_tags: tags,
        notes: None,
        etymology: None,
        literary_examples: Vec::new(),
    }
}

fn analyze_verb(pack: &LoadedPack, norm: &str) -> Result<Vec<CandidateParse>, MorphError> {
    let mut out = Vec::new();

    // Detect script for proper suffix matching
    let is_gurm = is_gurmukhi(norm);

    // Try verb endings for person/number/tense
    for &(end, end_gloss, end_tags) in VERB_ENDINGS {
        if let Some(stem_cand) = norm.strip_suffix(end) {
            if stem_cand.is_empty() {
                continue;
            }

            // Check if stem exists in stems.fst
            if let Some(packed) = pack.stem_lookup(stem_cand) {
                let lid = (packed >> 8) as i64;
                if let Some(lemma) = pack.lookup_lemma_by_id(lid)? {
                    if lemma.pos != PartOfSpeech::Verb {
                        continue;
                    }

                    let mut morphemes = Vec::new();
                    let mut tags = vec!["V".to_string()];

                    morphemes.push(Morpheme {
                        morpheme_type: MorphemeType::Stem,
                        surface: stem_cand.to_string(),
                        citation: Some(lemma.lemma.clone()),
                        gloss: short_gloss(&lemma.gloss, &lemma.lemma),
                        span: Some(TextSpan::from_byte_range(norm, 0, stem_cand.len())),
                        is_non_concatenative: false,
                        features: vec!["V".into()],
                    });

                    morphemes.push(Morpheme {
                        morpheme_type: MorphemeType::Suffix,
                        surface: end.to_string(),
                        citation: Some(end.to_string()),
                        gloss: end_gloss.to_string(),
                        span: Some(TextSpan::from_byte_range(norm, stem_cand.len(), norm.len())),
                        is_non_concatenative: false,
                        features: end_tags.iter().map(|s| (*s).to_string()).collect(),
                    });

                    for &t in end_tags {
                        tags.push(t.to_string());
                    }

                    out.push(CandidateParse {
                        etymology: None,
                        literary_examples: Vec::new(),
                        rank: 0,
                        language: Language::Pa,
                        score: 0.92,
                        lemma: lemma.lemma.clone(),
                        lemma_unvocalized: lemma.lemma_unvocalized.clone(),
                        pos: PartOfSpeech::Verb,
                        gloss: lemma.gloss.clone(),
                        root: None,
                        pattern: None,
                        morphemes,
                        unimorph_tags: tags,
                        notes: if is_gurm {
                            Some("Gurmukhi script".to_string())
                        } else {
                            Some("Shahmukhi script".to_string())
                        },
                    });
                }
            }
        }
    }

    // Check for infinitive forms (-ਣਾ / -نا)
    for &(inf_suf, inf_gloss) in &[("ਣਾ", "NFIN"), ("نا", "NFIN")] {
        if let Some(stem_cand) = norm.strip_suffix(inf_suf) {
            if let Some(packed) = pack.stem_lookup(&format!("V:{}", stem_cand)) {
                let lid = (packed >> 8) as i64;
                if let Some(lemma) = pack.lookup_lemma_by_id(lid)? {
                    let morphemes = vec![
                        Morpheme {
                            morpheme_type: MorphemeType::Stem,
                            surface: stem_cand.to_string(),
                            citation: Some(lemma.lemma.clone()),
                            gloss: short_gloss(&lemma.gloss, &lemma.lemma),
                            span: Some(TextSpan::from_byte_range(norm, 0, stem_cand.len())),
                            is_non_concatenative: false,
                            features: vec!["V".into()],
                        },
                        Morpheme {
                            morpheme_type: MorphemeType::Suffix,
                            surface: inf_suf.to_string(),
                            citation: Some(inf_suf.to_string()),
                            gloss: inf_gloss.to_string(),
                            span: Some(TextSpan::from_byte_range(
                                norm,
                                stem_cand.len(),
                                norm.len(),
                            )),
                            is_non_concatenative: false,
                            features: vec!["NFIN".into()],
                        },
                    ];

                    out.push(CandidateParse {
                        rank: 0,
                        language: Language::Pa,
                        score: 0.90,
                        lemma: lemma.lemma.clone(),
                        lemma_unvocalized: lemma.lemma_unvocalized.clone(),
                        pos: PartOfSpeech::Verb,
                        gloss: lemma.gloss.clone(),
                        root: None,
                        pattern: None,
                        morphemes,
                        unimorph_tags: vec!["V".into(), "NFIN".into()],
                        notes: Some("Infinitive form".to_string()),
                        etymology: None,
                        literary_examples: Vec::new(),
                    });
                }
            }
        }
    }

    Ok(out)
}

fn analyze_nominal_and_adj(
    pack: &LoadedPack,
    norm: &str,
) -> Result<Vec<CandidateParse>, MorphError> {
    let mut out = Vec::new();
    let is_gurm = is_gurmukhi(norm);

    // Noun inflections: direct/oblique/vocative, singular/plural
    // Masculine -ਾ nouns: direct sg -ਾ, oblique sg -ੇ, direct pl -ੇ, oblique pl -ਾਂ
    // Feminine -ੀ nouns: direct sg -ੀ, oblique sg -ੀ, direct pl -ੀਆਂ, oblique pl -ੀਆਂ

    // Try oblique plural -ਾਂ (āṁ)
    if let Some(stem_cand) = norm.strip_suffix("ਾਂ") {
        if let Some(lemma) = lookup_stem_lemma(pack, stem_cand)? {
            let morphemes = vec![
                Morpheme {
                    morpheme_type: MorphemeType::Stem,
                    surface: stem_cand.to_string(),
                    citation: Some(lemma.lemma.clone()),
                    gloss: short_gloss(&lemma.gloss, &lemma.lemma),
                    span: Some(TextSpan::from_byte_range(norm, 0, stem_cand.len())),
                    is_non_concatenative: false,
                    features: vec![lemma.pos.as_str().to_string()],
                },
                Morpheme {
                    morpheme_type: MorphemeType::Suffix,
                    surface: "ਾਂ".to_string(),
                    citation: Some("ਾਂ".to_string()),
                    gloss: "PL.OBL".to_string(),
                    span: Some(TextSpan::from_byte_range(norm, stem_cand.len(), norm.len())),
                    is_non_concatenative: false,
                    features: vec!["PL".into(), "OBL".into()],
                },
            ];

            out.push(CandidateParse {
                etymology: None,
                literary_examples: Vec::new(),
                rank: 0,
                language: Language::Pa,
                score: 0.93,
                lemma: lemma.lemma.clone(),
                lemma_unvocalized: lemma.lemma_unvocalized.clone(),
                pos: lemma.pos,
                gloss: lemma.gloss.clone(),
                root: None,
                pattern: None,
                morphemes,
                unimorph_tags: vec!["N".into(), "PL".into(), "OBL".into()],
                notes: if is_gurm {
                    Some("Gurmukhi oblique plural".to_string())
                } else {
                    Some("Shahmukhi oblique plural".to_string())
                },
            });
        }
    }

    // Try masculine direct plural -ੇ (e)
    if let Some(stem_cand) = norm.strip_suffix("ੇ") {
        if let Some(lemma) = lookup_stem_lemma(pack, stem_cand)? {
            let morphemes = vec![
                Morpheme {
                    morpheme_type: MorphemeType::Stem,
                    surface: stem_cand.to_string(),
                    citation: Some(lemma.lemma.clone()),
                    gloss: short_gloss(&lemma.gloss, &lemma.lemma),
                    span: Some(TextSpan::from_byte_range(norm, 0, stem_cand.len())),
                    is_non_concatenative: false,
                    features: vec![lemma.pos.as_str().to_string()],
                },
                Morpheme {
                    morpheme_type: MorphemeType::Suffix,
                    surface: "ੇ".to_string(),
                    citation: Some("ੇ".to_string()),
                    gloss: "MASC.PL.NOM".to_string(),
                    span: Some(TextSpan::from_byte_range(norm, stem_cand.len(), norm.len())),
                    is_non_concatenative: false,
                    features: vec!["MASC".into(), "PL".into(), "NOM".into()],
                },
            ];

            out.push(CandidateParse {
                rank: 0,
                language: Language::Pa,
                score: 0.92,
                lemma: lemma.lemma.clone(),
                lemma_unvocalized: lemma.lemma_unvocalized.clone(),
                pos: lemma.pos,
                gloss: lemma.gloss.clone(),
                root: None,
                pattern: None,
                morphemes,
                unimorph_tags: vec!["N".into(), "MASC".into(), "PL".into(), "NOM".into()],
                notes: Some("Masculine direct plural".to_string()),
                etymology: None,
                literary_examples: Vec::new(),
            });
        }
    }

    // Try feminine plural -ੀਆਂ (īāṁ)
    if let Some(stem_cand) = norm.strip_suffix("ੀਆਂ") {
        if let Some(lemma) = lookup_stem_lemma(pack, stem_cand)? {
            let morphemes = vec![
                Morpheme {
                    morpheme_type: MorphemeType::Stem,
                    surface: stem_cand.to_string(),
                    citation: Some(lemma.lemma.clone()),
                    gloss: short_gloss(&lemma.gloss, &lemma.lemma),
                    span: Some(TextSpan::from_byte_range(norm, 0, stem_cand.len())),
                    is_non_concatenative: false,
                    features: vec![lemma.pos.as_str().to_string()],
                },
                Morpheme {
                    morpheme_type: MorphemeType::Suffix,
                    surface: "ੀਆਂ".to_string(),
                    citation: Some("ੀਆਂ".to_string()),
                    gloss: "FEM.PL".to_string(),
                    span: Some(TextSpan::from_byte_range(norm, stem_cand.len(), norm.len())),
                    is_non_concatenative: false,
                    features: vec!["FEM".into(), "PL".into()],
                },
            ];

            out.push(CandidateParse {
                rank: 0,
                language: Language::Pa,
                score: 0.92,
                lemma: lemma.lemma.clone(),
                lemma_unvocalized: lemma.lemma_unvocalized.clone(),
                pos: lemma.pos,
                gloss: lemma.gloss.clone(),
                root: None,
                pattern: None,
                morphemes,
                unimorph_tags: vec!["N".into(), "FEM".into(), "PL".into()],
                notes: Some("Feminine plural".to_string()),
                etymology: None,
                literary_examples: Vec::new(),
            });
        }
    }

    Ok(out)
}

fn analyze_causative(pack: &LoadedPack, norm: &str) -> Result<Vec<CandidateParse>, MorphError> {
    let mut out = Vec::new();

    // Try causative suffixes -ਆ (-ā) and -ਵਾ (-vā)
    for &(caus_suf, caus_gloss) in &[
        ("ਆ", "CAUS1"),
        ("ਵਾ", "CAUS2"),
        ("ਾ", "CAUS"),
        ("وا", "CAUS"),
    ] {
        if let Some(base_cand) = norm.strip_suffix(caus_suf) {
            if base_cand.is_empty() {
                continue;
            }

            // Check if base exists
            if let Some(lemma) = lookup_stem_lemma(pack, base_cand)? {
                if lemma.pos == PartOfSpeech::Verb {
                    let morphemes = vec![
                        Morpheme {
                            morpheme_type: MorphemeType::Stem,
                            surface: base_cand.to_string(),
                            citation: Some(lemma.lemma.clone()),
                            gloss: short_gloss(&lemma.gloss, &lemma.lemma),
                            span: Some(TextSpan::from_byte_range(norm, 0, base_cand.len())),
                            is_non_concatenative: false,
                            features: vec!["V".into()],
                        },
                        Morpheme {
                            morpheme_type: MorphemeType::Suffix,
                            surface: caus_suf.to_string(),
                            citation: Some(caus_suf.to_string()),
                            gloss: caus_gloss.to_string(),
                            span: Some(TextSpan::from_byte_range(
                                norm,
                                base_cand.len(),
                                norm.len(),
                            )),
                            is_non_concatenative: false,
                            features: vec!["CAUS".into()],
                        },
                    ];

                    out.push(CandidateParse {
                        rank: 0,
                        language: Language::Pa,
                        score: 0.88,
                        lemma: format!("{} (causative)", lemma.lemma),
                        lemma_unvocalized: lemma.lemma_unvocalized.clone(),
                        pos: PartOfSpeech::Verb,
                        gloss: format!("cause to {}", lemma.gloss),
                        root: None,
                        pattern: None,
                        morphemes,
                        unimorph_tags: vec!["V".into(), "CAUS".into()],
                        notes: Some("Causative derivation".to_string()),
                        etymology: None,
                        literary_examples: Vec::new(),
                    });
                }
            }
        }
    }

    Ok(out)
}

fn analyze_with_postpositions(
    pack: &LoadedPack,
    norm: &str,
    context: &str,
) -> Result<Vec<CandidateParse>, MorphError> {
    let mut out = Vec::new();

    // Check for common Punjabi postpositions in context
    let postpositions = ["ਨੇ", "ਨੂੰ", "ਤੋਂ", "ਵਿੱਚ", "ਉੱਤੇ", "ਨਾਲ", "ਲਈ", "ਬਾਰੇ"];

    for postp in &postpositions {
        if context.contains(postp) {
            // Add case marking notes to existing parses
            if let Some(lemma) = lookup_stem_lemma(pack, norm)? {
                let case = match *postp {
                    "ਨੇ" => "ERG",
                    "ਨੂੰ" => "DAT",
                    "ਤੋਂ" => "ABL",
                    "ਵਿੱਚ" | "ਉੱਤੇ" => "LOC",
                    "ਨਾਲ" => "COM",
                    "ਲਈ" => "BEN",
                    "ਬਾਰੇ" => "ABOUT",
                    _ => continue,
                };

                let morphemes = vec![Morpheme {
                    morpheme_type: MorphemeType::Stem,
                    surface: norm.to_string(),
                    citation: Some(lemma.lemma.clone()),
                    gloss: short_gloss(&lemma.gloss, &lemma.lemma),
                    span: Some(TextSpan::full_str(norm)),
                    is_non_concatenative: false,
                    features: vec!["N".into(), case.to_string()],
                }];

                out.push(CandidateParse {
                    rank: 0,
                    language: Language::Pa,
                    score: 0.85,
                    lemma: lemma.lemma.clone(),
                    lemma_unvocalized: lemma.lemma_unvocalized.clone(),
                    pos: lemma.pos,
                    gloss: lemma.gloss.clone(),
                    root: None,
                    pattern: None,
                    morphemes,
                    unimorph_tags: vec!["N".into(), case.to_string()],
                    notes: Some(format!("Context: postposition '{}'", postp)),
                    etymology: None,
                    literary_examples: Vec::new(),
                });
            }
        }
    }

    Ok(out)
}

fn lookup_stem_lemma(
    pack: &LoadedPack,
    stem: &str,
) -> Result<Option<crate::pack::LemmaRow>, MorphError> {
    if stem.is_empty() {
        return Ok(None);
    }
    if let Some(packed) = pack.stem_lookup(stem) {
        let lid = (packed >> 8) as i64;
        return pack.lookup_lemma_by_id(lid);
    }
    Ok(None)
}

fn short_gloss(gloss: &str, fallback: &str) -> String {
    let s = gloss.split([',', ';']).next().unwrap_or("").trim();
    if s.is_empty() {
        fallback.to_string()
    } else {
        s.chars().take(32).collect()
    }
}
