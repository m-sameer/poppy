//! Hindi (`hi`) morphological analyzer (`SPEC.md §4.3`).
//!
//! Combines:
//! 1. Direct inflectional lookup (`surface.fst` -> `morph_forms`)
//! 2. Schwa deletion handling (implicit vowel removal in word-final position)
//! 3. Compound verb analysis (V1+V2 constructions like जा रहा है)
//! 4. Honorific marking (आप vs तू verb forms)
//! 5. Case inflections (direct, oblique, vocative)
//! 6. Plural marking (-ें, -ों, -याँ)
//! 7. Devanagari conjunct consonant handling

use crate::normalize::normalize_hindi;
use crate::pack::{LemmaRow, LoadedPack, MorphFormRow, RawMorphemeJson};
use crate::schema::{
    CandidateParse, Language, MorphError, Morpheme, MorphemeType, PartOfSpeech, TextSpan,
};

/// Hindi closed-class postpositions and auxiliaries for compound verb analysis.
///
/// Reserved for future postposition-driven decomposition; not yet consumed by
/// the current `analyze` path (kept so the Hindi data model stays complete).
#[allow(dead_code)]
const HI_POSTPOSITIONS: &[(&str, &str, &str)] = &[
    ("ने", "ERG", "ERG"),
    ("को", "DAT/ACC", "DAT"),
    ("से", "from/with", "ABL"),
    ("में", "in", "LOC"),
    ("पर", "on", "LOC"),
    ("का", "of (M.SG)", "GEN"),
    ("की", "of (F)", "GEN"),
    ("के", "of (M.PL/OBL)", "GEN"),
];

/// Hindi auxiliary verbs for compound verb constructions.
const HI_AUXILIARIES: &[&str] = &[
    "है",
    "हैं",
    "था",
    "थी",
    "थे",
    "हो",
    "हों",
    "था",
    "हुआ",
    "हुई",
    "हुए",
];

/// Imperfective participle suffixes.
const HI_IPFV_SUFFIXES: &[(&str, &str, &[&str])] = &[
    ("ता", "IPFV.MASC.SG", &["IPFV", "MASC", "SG"]),
    ("ती", "IPFV.FEM.SG", &["IPFV", "FEM", "SG"]),
    ("ते", "IPFV.MASC.PL", &["IPFV", "MASC", "PL"]),
];

/// Perfective participle suffixes (`-ा` / `-ी` / `-े`).
///
/// Reserved for future perfective-participle decomposition parallel to
/// `HI_IPFV_SUFFIXES`; not yet consumed (kept for data-model completeness).
#[allow(dead_code)]
const HI_PRF_SUFFIXES: &[(&str, &str, &[&str])] = &[
    ("ा", "PST.M.SG", &["PST", "MASC", "SG"]),
    ("ी", "PST.F.SG", &["PST", "FEM", "SG"]),
    ("े", "PST.M.PL", &["PST", "MASC", "PL"]),
];

pub fn analyze(
    pack: &LoadedPack,
    surface: &str,
    _context: Option<&str>,
) -> Result<Vec<CandidateParse>, MorphError> {
    let norm = normalize_hindi(surface);
    if norm.is_empty() {
        return Ok(Vec::new());
    }

    let mut parses: Vec<CandidateParse> = Vec::new();

    // 1. Direct lookup (`surface.fst` -> `morph_forms`)
    let direct_rows = pack.lookup_morph_forms(&norm)?;
    for row in &direct_rows {
        parses.push(parse_from_morph_row(&norm, row)?);
    }

    // 2. Schwa deletion variants (try with schwa restored)
    // Hindi schwa deletion: word-final implicit 'a' is often dropped
    // e.g. राम -> रामा, कृष्ण -> कृष्णा
    if !norm.ends_with('ा') && !norm.ends_with('ी') && !norm.ends_with('ु') {
        let schwa_restored = format!("{}ा", norm);
        let schwa_rows = pack.lookup_morph_forms(&schwa_restored)?;
        for row in &schwa_rows {
            parses.push(parse_from_morph_row(&schwa_restored, row)?);
        }
    }

    // 3. Productive inflectional decomposition (plural, case, aspect)
    parses.extend(analyze_productive_inflection(pack, &norm, &direct_rows)?);

    // 4. Compound verb analysis (V1 + V2 constructions)
    parses.extend(analyze_compound_verb(pack, &norm)?);

    Ok(parses)
}

fn parse_from_morph_row(norm: &str, row: &MorphFormRow) -> Result<CandidateParse, MorphError> {
    let tags: Vec<String> = row
        .unimorph_tags
        .split(';')
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect();

    let morphemes = if row.morphemes_json.is_empty() || row.morphemes_json == "[]" {
        vec![Morpheme {
            morpheme_type: MorphemeType::Stem,
            surface: norm.to_string(),
            citation: Some(row.lemma.clone()),
            gloss: short_gloss(&row.gloss, &row.lemma),
            span: Some(TextSpan::full_str(norm)),
            is_non_concatenative: false,
            features: tags.clone(),
        }]
    } else {
        let raw_list: Vec<RawMorphemeJson> =
            serde_json::from_str(&row.morphemes_json).map_err(|e| MorphError::Internal {
                message: format!("invalid Hindi morphemes_json: {e}"),
            })?;
        materialize_morphemes(norm, &raw_list, &row.lemma)
    };

    let freq_term = ((row.log_freq + 10.0) / 10.0).clamp(0.05, 1.0);
    let score = (0.52 + 0.25 * freq_term + 0.15 * row.score_prior).clamp(0.1, 0.92);

    Ok(CandidateParse {
        rank: 0,
        language: Language::Hi,
        score,
        lemma: row.lemma.clone(),
        lemma_unvocalized: row.lemma_unvocalized.clone(),
        pos: row.pos,
        gloss: row.gloss.clone(),
        root: None,
        pattern: None,
        morphemes,
        unimorph_tags: tags,
        notes: None,
        etymology: None,
        literary_examples: Vec::new(),
    })
}

fn analyze_productive_inflection(
    pack: &LoadedPack,
    norm: &str,
    _direct_rows: &[MorphFormRow],
) -> Result<Vec<CandidateParse>, MorphError> {
    let mut out = Vec::new();

    // A. Feminine plural -ें (e.g. किताबें)
    if let Some(stem) = norm.strip_suffix("ें") {
        if stem.chars().count() >= 2 {
            if let Some(lemma) = lookup_stem_lemma(pack, stem)? {
                let morphemes = vec![
                    mk_morpheme(
                        norm,
                        MorphemeType::Stem,
                        stem,
                        Some(&lemma.lemma),
                        &short_gloss(&lemma.gloss, &lemma.lemma),
                        vec!["N".into()],
                    ),
                    mk_morpheme(
                        norm,
                        MorphemeType::Suffix,
                        "ें",
                        Some("-ें"),
                        "FEM.PL.NOM",
                        vec!["FEM".into(), "PL".into(), "NOM".into()],
                    ),
                ];
                out.push(CandidateParse {
                    rank: 0,
                    language: Language::Hi,
                    score: 0.95,
                    lemma: lemma.lemma.clone(),
                    lemma_unvocalized: lemma.lemma_unvocalized.clone(),
                    pos: PartOfSpeech::Noun,
                    gloss: lemma.gloss.clone(),
                    root: None,
                    pattern: None,
                    morphemes,
                    unimorph_tags: vec!["N".into(), "FEM".into(), "PL".into(), "NOM".into()],
                    notes: Some("Feminine plural -ें".to_string()),
                    etymology: None,
                    literary_examples: Vec::new(),
                });
            }
        }
    }

    // B. Oblique plural -ों (e.g. किताबों, लड़कों)
    if let Some(stem) = norm.strip_suffix("ों") {
        if stem.chars().count() >= 2 {
            if let Some(lemma) = lookup_stem_lemma(pack, stem)? {
                let morphemes = vec![
                    mk_morpheme(
                        norm,
                        MorphemeType::Stem,
                        stem,
                        Some(&lemma.lemma),
                        &short_gloss(&lemma.gloss, &lemma.lemma),
                        vec!["N".into()],
                    ),
                    mk_morpheme(
                        norm,
                        MorphemeType::Suffix,
                        "ों",
                        Some("-ों"),
                        "PL.OBL",
                        vec!["PL".into(), "OBL".into()],
                    ),
                ];
                out.push(CandidateParse {
                    rank: 0,
                    language: Language::Hi,
                    score: 0.94,
                    lemma: lemma.lemma.clone(),
                    lemma_unvocalized: lemma.lemma_unvocalized.clone(),
                    pos: PartOfSpeech::Noun,
                    gloss: lemma.gloss.clone(),
                    root: None,
                    pattern: None,
                    morphemes,
                    unimorph_tags: vec!["N".into(), "PL".into(), "OBL".into()],
                    notes: Some("Oblique plural -ों".to_string()),
                    etymology: None,
                    literary_examples: Vec::new(),
                });
            }
        }
    }

    // C. Feminine plural -याँ (e.g. लड़कियाँ)
    if let Some(stem) = norm.strip_suffix("याँ") {
        if stem.chars().count() >= 2 {
            if let Some(lemma) = lookup_stem_lemma(pack, stem)? {
                let morphemes = vec![
                    mk_morpheme(
                        norm,
                        MorphemeType::Stem,
                        stem,
                        Some(&lemma.lemma),
                        &short_gloss(&lemma.gloss, &lemma.lemma),
                        vec!["N".into(), "FEM".into()],
                    ),
                    mk_morpheme(
                        norm,
                        MorphemeType::Suffix,
                        "याँ",
                        Some("-याँ"),
                        "FEM.PL.NOM",
                        vec!["FEM".into(), "PL".into(), "NOM".into()],
                    ),
                ];
                out.push(CandidateParse {
                    rank: 0,
                    language: Language::Hi,
                    score: 0.95,
                    lemma: lemma.lemma.clone(),
                    lemma_unvocalized: lemma.lemma_unvocalized.clone(),
                    pos: PartOfSpeech::Noun,
                    gloss: lemma.gloss.clone(),
                    root: None,
                    pattern: None,
                    morphemes,
                    unimorph_tags: vec!["N".into(), "FEM".into(), "PL".into(), "NOM".into()],
                    notes: Some("Feminine plural -याँ".to_string()),
                    etymology: None,
                    literary_examples: Vec::new(),
                });
            }
        }
    }

    // D. Verb imperfective participle -ता/-ती/-ते
    for &(suf, sgloss, extra_tags) in HI_IPFV_SUFFIXES {
        if let Some(vstem) = norm.strip_suffix(suf) {
            if vstem.chars().count() >= 2 {
                let key = format!("V:{vstem}");
                if let Some(packed) = pack.stem_lookup(&key) {
                    if let Some(verb) = pack.lookup_lemma_by_id((packed >> 8) as i64)? {
                        let morphemes = vec![
                            mk_morpheme(
                                norm,
                                MorphemeType::Stem,
                                vstem,
                                Some(&verb.lemma),
                                &short_gloss(&verb.gloss, &verb.lemma),
                                vec!["V".into()],
                            ),
                            mk_morpheme(
                                norm,
                                MorphemeType::Suffix,
                                suf,
                                Some(suf),
                                sgloss,
                                extra_tags.iter().map(|s| (*s).to_string()).collect(),
                            ),
                        ];
                        let mut tags = vec!["V".into(), "V.PTCP".into()];
                        tags.extend(extra_tags.iter().map(|s| (*s).to_string()));
                        out.push(CandidateParse {
                            rank: 0,
                            language: Language::Hi,
                            score: 0.93,
                            lemma: verb.lemma.clone(),
                            lemma_unvocalized: verb.lemma_unvocalized.clone(),
                            pos: PartOfSpeech::Verb,
                            gloss: verb.gloss.clone(),
                            root: None,
                            pattern: None,
                            morphemes,
                            unimorph_tags: tags,
                            notes: Some("Imperfective participle".to_string()),
                            etymology: None,
                            literary_examples: Vec::new(),
                        });
                    }
                }
            }
        }
    }

    // E. 1SG present/future -ूँ/-ूं (e.g. जाऊँ, लिखूँ)
    for suf in &["ूँ", "ूं"] {
        if let Some(vstem) = norm.strip_suffix(suf) {
            if vstem.chars().count() >= 2 {
                let key = format!("V:{vstem}");
                if let Some(packed) = pack.stem_lookup(&key) {
                    if let Some(verb) = pack.lookup_lemma_by_id((packed >> 8) as i64)? {
                        let morphemes = vec![
                            mk_morpheme(
                                norm,
                                MorphemeType::Stem,
                                vstem,
                                Some(&verb.lemma),
                                &short_gloss(&verb.gloss, &verb.lemma),
                                vec!["V".into()],
                            ),
                            mk_morpheme(
                                norm,
                                MorphemeType::Suffix,
                                suf,
                                Some(suf),
                                "1SG",
                                vec!["1".into(), "SG".into()],
                            ),
                        ];
                        out.push(CandidateParse {
                            rank: 0,
                            language: Language::Hi,
                            score: 0.94,
                            lemma: verb.lemma.clone(),
                            lemma_unvocalized: verb.lemma_unvocalized.clone(),
                            pos: PartOfSpeech::Verb,
                            gloss: verb.gloss.clone(),
                            root: None,
                            pattern: None,
                            morphemes,
                            unimorph_tags: vec!["V".into(), "1".into(), "SG".into()],
                            notes: Some("1SG present/future".to_string()),
                            etymology: None,
                            literary_examples: Vec::new(),
                        });
                    }
                }
            }
        }
    }

    Ok(out)
}

fn analyze_compound_verb(pack: &LoadedPack, norm: &str) -> Result<Vec<CandidateParse>, MorphError> {
    let mut out = Vec::new();

    // Check if the surface ends with an auxiliary (है, हैं, था, etc.)
    for &aux in HI_AUXILIARIES {
        if let Some(left) = norm.strip_suffix(aux) {
            if left.chars().count() < 2 {
                continue;
            }
            // Remove trailing whitespace if any
            let left = left.trim();
            if left.is_empty() {
                continue;
            }

            // Check if left part is an imperfective participle (-ता/-ती/-ते)
            for &(suf, _, _) in HI_IPFV_SUFFIXES {
                if let Some(v1_stem) = left.strip_suffix(suf) {
                    let key = format!("V:{v1_stem}");
                    if let Some(packed) = pack.stem_lookup(&key) {
                        if let Some(v1_verb) = pack.lookup_lemma_by_id((packed >> 8) as i64)? {
                            let aux_lemma = lookup_stem_lemma(pack, aux)?;
                            let compound_gloss = format!(
                                "{} (progressive/continuous with {})",
                                short_gloss(&v1_verb.gloss, &v1_verb.lemma),
                                aux
                            );

                            let morphemes = vec![
                                mk_morpheme(
                                    norm,
                                    MorphemeType::Stem,
                                    &format!("{v1_stem}{suf}"),
                                    Some(&v1_verb.lemma),
                                    &short_gloss(&v1_verb.gloss, &v1_verb.lemma),
                                    vec!["V".into(), "IPFV".into()],
                                ),
                                mk_morpheme(
                                    norm,
                                    MorphemeType::Stem,
                                    aux,
                                    aux_lemma.as_ref().map(|l| l.lemma.as_str()).or(Some(aux)),
                                    aux,
                                    vec!["AUX".into()],
                                ),
                            ];

                            out.push(CandidateParse {
                                rank: 0,
                                language: Language::Hi,
                                score: 0.92,
                                lemma: format!("{} {}", v1_verb.lemma, aux),
                                lemma_unvocalized: Some(norm.to_string()),
                                pos: PartOfSpeech::Verb,
                                gloss: compound_gloss,
                                root: None,
                                pattern: None,
                                morphemes,
                                unimorph_tags: vec!["V".into(), "IPFV".into(), "PRS".into()],
                                notes: Some(format!("Compound verb (V1 + auxiliary {})", aux)),
                                etymology: None,
                                literary_examples: Vec::new(),
                            });
                        }
                    }
                }
            }
        }
    }

    Ok(out)
}

fn lookup_stem_lemma(pack: &LoadedPack, stem: &str) -> Result<Option<LemmaRow>, MorphError> {
    if stem.is_empty() {
        return Ok(None);
    }
    if let Some(packed) = pack.stem_lookup(stem) {
        let lid = (packed >> 8) as i64;
        return pack.lookup_lemma_by_id(lid);
    }
    Ok(None)
}

fn materialize_morphemes(surface: &str, raw: &[RawMorphemeJson], lemma: &str) -> Vec<Morpheme> {
    let mut out = Vec::with_capacity(raw.len());
    let mut cursor = 0usize;

    for item in raw {
        let mtype = MorphemeType::parse_str(&item.mtype);
        let span = surface[cursor..].find(&item.surface).map(|rel| {
            let start = cursor + rel;
            let end = (start + item.surface.len()).min(surface.len());
            cursor = end;
            TextSpan::from_byte_range(surface, start, end)
        });
        let citation = item.citation.clone().or_else(|| {
            if mtype == MorphemeType::Stem {
                Some(lemma.to_string())
            } else {
                None
            }
        });
        out.push(Morpheme {
            morpheme_type: mtype,
            surface: item.surface.clone(),
            citation,
            gloss: item.gloss.clone(),
            span,
            is_non_concatenative: false,
            features: Vec::new(),
        });
    }
    out
}

fn mk_morpheme(
    full_norm: &str,
    mtype: MorphemeType,
    surf: &str,
    citation: Option<&str>,
    gloss: &str,
    features: Vec<String>,
) -> Morpheme {
    let span = full_norm
        .find(surf)
        .map(|start| TextSpan::from_byte_range(full_norm, start, start + surf.len()));
    Morpheme {
        morpheme_type: mtype,
        surface: surf.to_string(),
        citation: citation.map(str::to_string),
        gloss: gloss.to_string(),
        span,
        is_non_concatenative: false,
        features,
    }
}

fn short_gloss(gloss: &str, fallback: &str) -> String {
    let s = gloss.split([',', ';']).next().unwrap_or("").trim();
    if s.is_empty() {
        fallback.to_string()
    } else {
        s.chars().take(32).collect()
    }
}
