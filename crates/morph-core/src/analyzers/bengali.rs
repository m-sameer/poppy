//! Bengali (`bn`) morphological analyzer.
//!
//! Combines:
//! 1. Bengali script normalization (hasant/virama handling, conjunct consonants)
//! 2. Direct inflection lookup (`surface.fst` -> `morph_forms`)
//! 3. Verb stem decomposition (progressive, perfect, habitual, future aspects)
//! 4. Classifier system (জন, টা, গুলো, etc.)
//! 5. Context-window compound verb MWE detection (খেয়ে ফেলা, পড়ে যাওয়া).

use crate::normalize::normalize_bengali;
use crate::pack::{LemmaRow, LoadedPack, MorphFormRow};
use crate::schema::{
    CandidateParse, Language, MorphError, Morpheme, MorphemeType, PartOfSpeech, TextSpan,
};

/// Bengali classifiers (measure words)
const CLASSIFIERS: &[(&str, &str, &[&str])] = &[
    ("টা", "CLF.SG (general)", &["CLF", "SG"]),
    ("টি", "CLF.SG (small)", &["CLF", "SG", "DIM"]),
    ("গুলো", "CLF.PL (general)", &["CLF", "PL"]),
    ("গুলি", "CLF.PL (small)", &["CLF", "PL", "DIM"]),
    ("জন", "CLF.HUM", &["CLF", "HUM"]),
    ("বার", "CLF.TIMES", &["CLF", "TIMES"]),
    ("খানা", "CLF.OBJ", &["CLF", "OBJ"]),
    ("খানি", "CLF.OBJ.DIM", &["CLF", "OBJ", "DIM"]),
    ("জনকে", "CLF.HUM.OBJ", &["CLF", "HUM", "OBJ"]),
];

/// Progressive aspect markers
const PROGRESSIVE_MARKERS: &[(&str, &str, &[&str])] = &[
    ("চ্ছি", "1SG.PROG", &["1", "SG", "PROG"]),
    ("ছি", "1SG.PROG", &["1", "SG", "PROG"]),
    ("চ্ছ", "2SG.PROG", &["2", "SG", "PROG"]),
    ("ছ", "2SG.PROG", &["2", "SG", "PROG"]),
    ("চ্ছে", "3SG.PROG", &["3", "SG", "PROG"]),
    ("ছে", "3SG.PROG", &["3", "SG", "PROG"]),
    ("চ্ছিলাম", "1SG.PST.PROG", &["1", "SG", "PST", "PROG"]),
    ("ছিলাম", "1SG.PST.PROG", &["1", "SG", "PST", "PROG"]),
    ("চ্ছিলে", "2SG.PST.PROG", &["2", "SG", "PST", "PROG"]),
    ("ছিলে", "2SG.PST.PROG", &["2", "SG", "PST", "PROG"]),
    ("চ্ছিল", "3SG.PST.PROG", &["3", "SG", "PST", "PROG"]),
    ("ছিল", "3SG.PST.PROG", &["3", "SG", "PST", "PROG"]),
];

/// Perfect aspect markers
const PERFECT_MARKERS: &[(&str, &str, &[&str])] = &[
    ("েছি", "1SG.PR", &["1", "SG", "PRF"]),
    ("েছ", "2SG.PR", &["2", "SG", "PRF"]),
    ("েছে", "3SG.PR", &["3", "SG", "PRF"]),
    ("েছিলাম", "1SG.PST.PR", &["1", "SG", "PST", "PRF"]),
    ("েছিলে", "2SG.PST.PR", &["2", "SG", "PST", "PRF"]),
    ("েছিল", "3SG.PST.PR", &["3", "SG", "PST", "PRF"]),
];

/// Future tense markers
const FUTURE_MARKERS: &[(&str, &str, &[&str])] = &[
    ("ব", "1SG.FUT", &["1", "SG", "FUT"]),
    ("বে", "3SG.FUT", &["3", "SG", "FUT"]),
    ("বো", "1PL.FUT", &["1", "PL", "FUT"]),
    ("বি", "2SG.FUT", &["2", "SG", "FUT"]),
    ("বেন", "HON.FUT", &["HON", "FUT"]),
];

pub fn analyze(
    pack: &LoadedPack,
    surface: &str,
    context: Option<&str>,
) -> Result<Vec<CandidateParse>, MorphError> {
    let norm = normalize_bengali(surface);
    if norm.is_empty() {
        return Ok(Vec::new());
    }

    let mut parses: Vec<CandidateParse> = Vec::new();

    // 1. Direct lookup
    for row in pack.lookup_morph_forms(&norm)? {
        parses.push(parse_from_morph_row(&norm, &row));
    }

    // 2. Verbal decomposition (aspect markers)
    parses.extend(analyze_verb(pack, &norm)?);

    // 3. Nominal decomposition (classifiers)
    parses.extend(analyze_nominal(pack, &norm)?);

    // 4. Context-window compound verb MWE detection
    if let Some(ctx) = context {
        parses.extend(analyze_compound_verb_mwe(pack, &norm, ctx)?);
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
        language: Language::Bn,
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

    // Try progressive markers
    for &(suf, gloss, tags) in PROGRESSIVE_MARKERS {
        if let Some(stem) = norm.strip_suffix(suf) {
            if stem.chars().count() >= 2 {
                if let Some(lemma) = lookup_verb_root(pack, stem)? {
                    let mut morphemes = Vec::new();
                    let mut all_tags = vec!["V".to_string()];
                    all_tags.extend(tags.iter().map(|s| (*s).to_string()));

                    morphemes.push(mk_morpheme(
                        norm,
                        MorphemeType::Stem,
                        stem,
                        Some(&lemma.lemma),
                        &format!("{} (root)", short_gloss(&lemma.gloss, &lemma.lemma)),
                        vec!["V".into()],
                    ));
                    morphemes.push(mk_morpheme(
                        norm,
                        MorphemeType::Suffix,
                        suf,
                        Some(suf),
                        gloss,
                        tags.iter().map(|s| (*s).to_string()).collect(),
                    ));

                    out.push(CandidateParse {
                        rank: 0,
                        language: Language::Bn,
                        score: 0.94,
                        lemma: lemma.lemma.clone(),
                        lemma_unvocalized: lemma.lemma_unvocalized.clone(),
                        pos: PartOfSpeech::Verb,
                        gloss: lemma.gloss.clone(),
                        root: None,
                        pattern: None,
                        morphemes,
                        unimorph_tags: all_tags,
                        notes: Some("Progressive aspect".to_string()),
                        etymology: None,
                        literary_examples: Vec::new(),
                    });
                }
            }
        }
    }

    // Try perfect markers
    for &(suf, gloss, tags) in PERFECT_MARKERS {
        if let Some(stem) = norm.strip_suffix(suf) {
            if stem.chars().count() >= 2 {
                if let Some(lemma) = lookup_verb_root(pack, stem)? {
                    let mut morphemes = Vec::new();
                    let mut all_tags = vec!["V".to_string()];
                    all_tags.extend(tags.iter().map(|s| (*s).to_string()));

                    morphemes.push(mk_morpheme(
                        norm,
                        MorphemeType::Stem,
                        stem,
                        Some(&lemma.lemma),
                        &format!("{} (root)", short_gloss(&lemma.gloss, &lemma.lemma)),
                        vec!["V".into()],
                    ));
                    morphemes.push(mk_morpheme(
                        norm,
                        MorphemeType::Suffix,
                        suf,
                        Some(suf),
                        gloss,
                        tags.iter().map(|s| (*s).to_string()).collect(),
                    ));

                    out.push(CandidateParse {
                        rank: 0,
                        language: Language::Bn,
                        score: 0.94,
                        lemma: lemma.lemma.clone(),
                        lemma_unvocalized: lemma.lemma_unvocalized.clone(),
                        pos: PartOfSpeech::Verb,
                        gloss: lemma.gloss.clone(),
                        root: None,
                        pattern: None,
                        morphemes,
                        unimorph_tags: all_tags,
                        notes: Some("Perfect aspect".to_string()),
                        etymology: None,
                        literary_examples: Vec::new(),
                    });
                }
            }
        }
    }

    // Try future markers
    for &(suf, gloss, tags) in FUTURE_MARKERS {
        if let Some(stem) = norm.strip_suffix(suf) {
            if stem.chars().count() >= 2 {
                if let Some(lemma) = lookup_verb_root(pack, stem)? {
                    let mut morphemes = Vec::new();
                    let mut all_tags = vec!["V".to_string()];
                    all_tags.extend(tags.iter().map(|s| (*s).to_string()));

                    morphemes.push(mk_morpheme(
                        norm,
                        MorphemeType::Stem,
                        stem,
                        Some(&lemma.lemma),
                        &format!("{} (root)", short_gloss(&lemma.gloss, &lemma.lemma)),
                        vec!["V".into()],
                    ));
                    morphemes.push(mk_morpheme(
                        norm,
                        MorphemeType::Suffix,
                        suf,
                        Some(suf),
                        gloss,
                        tags.iter().map(|s| (*s).to_string()).collect(),
                    ));

                    out.push(CandidateParse {
                        rank: 0,
                        language: Language::Bn,
                        score: 0.93,
                        lemma: lemma.lemma.clone(),
                        lemma_unvocalized: lemma.lemma_unvocalized.clone(),
                        pos: PartOfSpeech::Verb,
                        gloss: lemma.gloss.clone(),
                        root: None,
                        pattern: None,
                        morphemes,
                        unimorph_tags: all_tags,
                        notes: Some("Future tense".to_string()),
                        etymology: None,
                        literary_examples: Vec::new(),
                    });
                }
            }
        }
    }

    Ok(out)
}

fn analyze_nominal(pack: &LoadedPack, norm: &str) -> Result<Vec<CandidateParse>, MorphError> {
    let mut out = Vec::new();

    // Try classifier suffixes
    for &(clf, clf_gloss, tags) in CLASSIFIERS {
        if let Some(stem) = norm.strip_suffix(clf) {
            if stem.chars().count() >= 2 {
                if let Some(lemma) = lookup_stem_lemma(pack, stem)? {
                    let mut morphemes = Vec::new();
                    let mut all_tags = vec!["N".to_string()];
                    all_tags.extend(tags.iter().map(|s| (*s).to_string()));

                    morphemes.push(mk_morpheme(
                        norm,
                        MorphemeType::Stem,
                        stem,
                        Some(&lemma.lemma),
                        &short_gloss(&lemma.gloss, &lemma.lemma),
                        vec!["N".into()],
                    ));
                    morphemes.push(mk_morpheme(
                        norm,
                        MorphemeType::Suffix,
                        clf,
                        Some(clf),
                        clf_gloss,
                        tags.iter().map(|s| (*s).to_string()).collect(),
                    ));

                    out.push(CandidateParse {
                        rank: 0,
                        language: Language::Bn,
                        score: 0.95,
                        lemma: lemma.lemma.clone(),
                        lemma_unvocalized: lemma.lemma_unvocalized.clone(),
                        pos: PartOfSpeech::Noun,
                        gloss: lemma.gloss.clone(),
                        root: None,
                        pattern: None,
                        morphemes,
                        unimorph_tags: all_tags,
                        notes: Some("Classifier construction".to_string()),
                        etymology: None,
                        literary_examples: Vec::new(),
                    });
                }
            }
        }
    }

    Ok(out)
}

fn analyze_compound_verb_mwe(
    pack: &LoadedPack,
    norm: &str,
    context: &str,
) -> Result<Vec<CandidateParse>, MorphError> {
    let mut out = Vec::new();
    let mut partner_lemmas: Vec<String> = Vec::new();

    for raw_tok in context.split_whitespace() {
        let cleaned = raw_tok.trim_matches(|c: char| {
            matches!(
                c,
                '.' | ',' | '।' | '॥' | '!' | ':' | '"' | '\'' | '(' | ')'
            )
        });
        if cleaned.is_empty() || cleaned == norm {
            continue;
        }

        // Check if context token is a light verb
        if let Some(l) = lookup_verb_root(pack, cleaned)? {
            partner_lemmas.push(l.lemma);
        }
    }

    partner_lemmas.sort();
    partner_lemmas.dedup();

    for partner in partner_lemmas {
        if let Some(mwe) = pack.lookup_mwe(norm, &partner)? {
            out.push(CandidateParse {
                rank: 0,
                language: Language::Bn,
                score: 0.92,
                lemma: mwe.combined_lemma.clone(),
                lemma_unvocalized: Some(mwe.combined_lemma.clone()),
                pos: mwe.pos,
                gloss: mwe.gloss.clone(),
                root: None,
                pattern: None,
                morphemes: vec![Morpheme {
                    morpheme_type: MorphemeType::Stem,
                    surface: norm.to_string(),
                    citation: Some(mwe.combined_lemma.clone()),
                    gloss: format!(
                        "{} (with {})",
                        short_gloss(&mwe.gloss, &mwe.combined_lemma),
                        partner
                    ),
                    span: Some(TextSpan::full_str(norm)),
                    is_non_concatenative: false,
                    features: vec!["N".into(), "SG".into()],
                }],
                unimorph_tags: vec!["N".into(), "SG".into()],
                notes: Some(format!("Compound verb MWE: {}", mwe.combined_lemma)),
                etymology: None,
                literary_examples: Vec::new(),
            });
        }
    }

    Ok(out)
}

fn lookup_verb_root(pack: &LoadedPack, stem: &str) -> Result<Option<LemmaRow>, MorphError> {
    if stem.is_empty() {
        return Ok(None);
    }
    // Check namespaced verb root (V: prefix)
    let key = format!("V:{}", stem);
    if let Some(packed) = pack.stem_lookup(&key) {
        let lid = (packed >> 8) as i64;
        return pack.lookup_lemma_by_id(lid);
    }
    // Also try direct stem lookup
    if let Some(packed) = pack.stem_lookup(stem) {
        let lid = (packed >> 8) as i64;
        return pack.lookup_lemma_by_id(lid);
    }
    Ok(None)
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
