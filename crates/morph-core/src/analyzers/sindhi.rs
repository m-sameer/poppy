//! Sindhi (`sd`) morphological analyzer (`SPEC.md §4.3`).
//!
//! Combines:
//! 1. Direct/oblique/vocative noun, pronoun, and verb lookup (`surface.fst` -> `morph_forms`)
//! 2. Explicit kasra *ezafe*-like decomposition (Arabic script)
//! 3. Productive inflectional, causative, and demonym decomposition validated against `stems.fst`
//! 4. Implosive consonant handling (ٻ, ڄ, ڏ, ڳ, ڱ)
//! 5. Ergative case marking (postposition 'ني' / '-ne')
//! 6. Conservative space-omission splitting for common concatenations

use crate::normalize::{normalize_sindhi, normalize_sindhi_keep_kasra};
use crate::pack::{LemmaRow, LoadedPack, MorphFormRow, RawMorphemeJson};
use crate::schema::{
    CandidateParse, Language, MorphError, Morpheme, MorphemeType, PartOfSpeech, TextSpan,
};

/// Sindhi implosive consonants (unique to Sindhi in Arabic script)
/// ٻ (U+067B), ڄ (U+0684), ڏ (U+068F), ڳ (U+06B3), ڱ (U+06B1)
const SD_IMPLOSIVES: &[char] = &['ٻ', 'ڄ', 'ڏ', 'ڳ', 'ڱ'];

/// Closed-class Sindhi postpositions & auxiliaries for conservative space-omission splitting.
const SD_CLITIC_PARTICLES: &[(&str, &str, &str)] = &[
    ("ني", "ERG", "ERG"),               // Ergative postposition -ne
    ("کو", "DAT/ACC", "DAT"),           // Accusative/dative -ko
    ("سان", "with", "ABL"),             // Ablative/comitative -saan
    ("م۾", "in", "LOC"),                // Locative -mẽ
    ("تي", "on", "LOC"),                // Locative -te
    ("جو", "of (M.SG)", "GEN"),         // Genitive -jo
    ("جي", "of (F)", "GEN"),            // Genitive -ji
    ("جا", "of (M.PL)", "GEN"),         // Genitive -jaa
    ("آهي", "is (PRS.SG)", "PRS"),      // Present copula -aahi
    ("آهن", "are (PRS.PL)", "PRS"),     // Present copula -aahn
    ("هيو", "was (PST.M.SG)", "PST"),   // Past copula -hayo
    ("هيون", "were (PST.F.PL)", "PST"), // Past copula -hayun
];

pub fn analyze(
    pack: &LoadedPack,
    surface: &str,
    _context: Option<&str>,
) -> Result<Vec<CandidateParse>, MorphError> {
    // Preserve the original Sindhi heh (ه/ہ) and yeh (ي/ى/ی) codepoints so the
    // FST lookup keys and returned morpheme surfaces match the canonical
    // spellings stored in the pack (SPEC.md defines no Urdu-style remap for sd).
    let norm_kasra = normalize_sindhi_keep_kasra(surface);
    let norm = normalize_sindhi(surface);
    if norm.is_empty() {
        return Ok(Vec::new());
    }

    let mut parses: Vec<CandidateParse> = Vec::new();

    // 1. Direct lookup (`surface.fst` -> `morph_forms`)
    let direct_rows = pack.lookup_morph_forms(&norm)?;
    for row in &direct_rows {
        parses.push(parse_from_morph_row(&norm, row)?);
    }
    if norm_kasra != norm {
        let kasra_rows = pack.lookup_morph_forms(&norm_kasra)?;
        for row in &kasra_rows {
            parses.push(parse_from_morph_row(&norm_kasra, row)?);
        }
    }

    // 2. Explicit kasra ezafe-like construction (Arabic script)
    if norm_kasra.contains('\u{0650}') {
        parses.extend(analyze_ezafe(pack, &norm_kasra, &direct_rows)?);
    }

    // 3. Productive inflectional, causative, and ergative decomposition
    parses.extend(analyze_productive(pack, &norm, &direct_rows)?);

    // 4. Conservative space-omission splitting (ergative constructions)
    let has_only_unsegmented_pron = !direct_rows.is_empty()
        && direct_rows.iter().any(|r| {
            r.pos == PartOfSpeech::Pron && (r.morphemes_json.is_empty() || r.morphemes_json == "[]")
        });
    if (direct_rows.is_empty() && parses.is_empty()) || has_only_unsegmented_pron {
        parses.extend(analyze_clitic_split(pack, &norm)?);
    }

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
                message: format!("invalid Sindhi morphemes_json: {e}"),
            })?;
        materialize_morphemes(norm, &raw_list, &row.lemma)
    };

    let freq_term = ((row.log_freq + 10.0) / 10.0).clamp(0.05, 1.0);
    let score = (0.52 + 0.25 * freq_term + 0.15 * row.score_prior).clamp(0.1, 0.92);

    Ok(CandidateParse {
        rank: 0,
        language: Language::Sd,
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

fn analyze_ezafe(
    pack: &LoadedPack,
    norm_kasra: &str,
    direct_rows: &[MorphFormRow],
) -> Result<Vec<CandidateParse>, MorphError> {
    let mut out = Vec::new();
    let Some((left_raw, right_raw)) = norm_kasra.split_once('\u{0650}') else {
        return Ok(out);
    };
    let left = left_raw.trim();
    let right = right_raw.trim().trim_matches('\u{0650}');
    if left.is_empty() || right.is_empty() {
        return Ok(out);
    }

    let left_lemma = lookup_stem_lemma(pack, left)?;
    let right_lemma = lookup_stem_lemma(pack, right)?;
    if left_lemma.is_none() && right_lemma.is_none() {
        return Ok(out);
    }

    let left_gloss = left_lemma
        .as_ref()
        .map(|l| short_gloss(&l.gloss, &l.lemma))
        .unwrap_or_else(|| left.to_string());
    let right_gloss = right_lemma
        .as_ref()
        .map(|l| short_gloss(&l.gloss, &l.lemma))
        .unwrap_or_else(|| right.to_string());

    let kasra_pos = left_raw.len();
    let kasra_end = kasra_pos + '\u{0650}'.len_utf8();
    let morphemes = vec![
        Morpheme {
            morpheme_type: MorphemeType::Stem,
            surface: left.to_string(),
            citation: Some(
                left_lemma
                    .as_ref()
                    .map(|l| l.lemma.clone())
                    .unwrap_or_else(|| left.to_string()),
            ),
            gloss: left_gloss.clone(),
            span: Some(TextSpan::from_byte_range(norm_kasra, 0, left.len())),
            is_non_concatenative: false,
            features: Vec::new(),
        },
        Morpheme {
            morpheme_type: MorphemeType::Enclitic,
            surface: "\u{0650}".to_string(),
            citation: Some("\u{0650}".to_string()),
            gloss: "of (ezafe)".to_string(),
            span: Some(TextSpan::from_byte_range(norm_kasra, kasra_pos, kasra_end)),
            is_non_concatenative: false,
            features: vec!["EZ".into()],
        },
        Morpheme {
            morpheme_type: MorphemeType::Stem,
            surface: right.to_string(),
            citation: Some(
                right_lemma
                    .as_ref()
                    .map(|l| l.lemma.clone())
                    .unwrap_or_else(|| right.to_string()),
            ),
            gloss: right_gloss.clone(),
            span: Some(TextSpan::from_byte_range(
                norm_kasra,
                kasra_end,
                norm_kasra.len(),
            )),
            is_non_concatenative: false,
            features: Vec::new(),
        },
    ];

    let head_forms = pack.lookup_morph_forms(left)?;
    let (pos, mut tags) = if let Some(hf) = head_forms.first() {
        let t: Vec<String> = hf
            .unimorph_tags
            .split(';')
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .collect();
        (hf.pos, t)
    } else if let Some(ll) = &left_lemma {
        let base_tag = match ll.pos {
            PartOfSpeech::Adj => vec!["ADJ".into()],
            PartOfSpeech::Noun => vec!["N".into(), "SG".into()],
            _ => vec!["N".into()],
        };
        (ll.pos, base_tag)
    } else {
        (PartOfSpeech::Noun, vec!["N".into(), "SG".into()])
    };
    if !tags.iter().any(|t| t == "EZ") {
        tags.push("EZ".into());
    }

    let compound_gloss = direct_rows
        .first()
        .map(|r| r.gloss.clone())
        .unwrap_or_else(|| format!("{left_gloss} of {right_gloss}"));

    out.push(CandidateParse {
        rank: 0,
        language: Language::Sd,
        score: 0.96,
        lemma: norm_kasra.to_string(),
        lemma_unvocalized: Some(format!("{left}{right}")),
        pos,
        gloss: compound_gloss,
        root: None,
        pattern: None,
        morphemes: morphemes.clone(),
        unimorph_tags: tags.clone(),
        notes: Some("Ezafe-like construction".to_string()),
        etymology: None,
        literary_examples: Vec::new(),
    });

    if let Some(ll) = left_lemma {
        out.push(CandidateParse {
            rank: 0,
            language: Language::Sd,
            score: 0.90,
            lemma: ll.lemma.clone(),
            lemma_unvocalized: ll.lemma_unvocalized.clone(),
            pos,
            gloss: ll.gloss.clone(),
            root: None,
            pattern: None,
            morphemes,
            unimorph_tags: tags,
            notes: Some(format!("Ezafe head ({left} + ِ + {right})")),
            etymology: None,
            literary_examples: Vec::new(),
        });
    }

    Ok(out)
}

fn analyze_productive(
    pack: &LoadedPack,
    norm: &str,
    direct_rows: &[MorphFormRow],
) -> Result<Vec<CandidateParse>, MorphError> {
    let mut out = Vec::new();

    // A. Causative verb derivation: <base_verb_stem> + ا + ڻو (e.g. ڪرڻ -> ڪرائڻ)
    if let Some(before_no) = norm.strip_suffix("ڻو") {
        if before_no.chars().count() >= 2 {
            // Try with implosive-aware stem lookup
            let key = format!("V:{before_no}");
            if let Some(packed) = pack.stem_lookup(&key) {
                if let Some(base_verb) = pack.lookup_lemma_by_id((packed >> 8) as i64)? {
                    let morphemes = vec![
                        mk_morpheme(
                            norm,
                            MorphemeType::Stem,
                            before_no,
                            Some(&base_verb.lemma),
                            &short_gloss(&base_verb.gloss, &base_verb.lemma),
                            vec!["V".into()],
                        ),
                        mk_morpheme(
                            norm,
                            MorphemeType::Suffix,
                            "ا",
                            Some("-ا"),
                            "CAUS",
                            vec!["CAUS".into()],
                        ),
                        mk_morpheme(
                            norm,
                            MorphemeType::Suffix,
                            "ڻو",
                            Some("-ڻو"),
                            "NFIN",
                            vec!["NFIN".into()],
                        ),
                    ];
                    let tags = vec!["V".into(), "NFIN".into(), "CAUS".into()];

                    let caus_gloss =
                        direct_rows
                            .first()
                            .map(|r| r.gloss.clone())
                            .unwrap_or_else(|| {
                                format!(
                                    "cause to {}",
                                    short_gloss(&base_verb.gloss, &base_verb.lemma)
                                )
                            });
                    out.push(CandidateParse {
                        rank: 0,
                        language: Language::Sd,
                        score: 0.95,
                        lemma: norm.to_string(),
                        lemma_unvocalized: Some(norm.to_string()),
                        pos: PartOfSpeech::Verb,
                        gloss: caus_gloss,
                        root: None,
                        pattern: None,
                        morphemes: morphemes.clone(),
                        unimorph_tags: tags.clone(),
                        notes: Some(format!("Causative of {}", base_verb.lemma)),
                        etymology: None,
                        literary_examples: Vec::new(),
                    });

                    out.push(CandidateParse {
                        rank: 0,
                        language: Language::Sd,
                        score: 0.90,
                        lemma: base_verb.lemma.clone(),
                        lemma_unvocalized: base_verb.lemma_unvocalized.clone(),
                        pos: PartOfSpeech::Verb,
                        gloss: base_verb.gloss.clone(),
                        root: None,
                        pattern: None,
                        morphemes,
                        unimorph_tags: tags,
                        notes: Some("Causative derivation".to_string()),
                        etymology: None,
                        literary_examples: Vec::new(),
                    });
                }
            }
        }
    }

    // B. Ergative case marking: noun + ني (-ne)
    if let Some(before_ne) = norm.strip_suffix("ني") {
        if before_ne.chars().count() >= 2 {
            let erg_lemma = lookup_stem_lemma(pack, before_ne)?;
            if let Some(el) = erg_lemma {
                let morphemes = vec![
                    mk_morpheme(
                        norm,
                        MorphemeType::Stem,
                        before_ne,
                        Some(&el.lemma),
                        &short_gloss(&el.gloss, &el.lemma),
                        vec!["N".into()],
                    ),
                    mk_morpheme(
                        norm,
                        MorphemeType::Enclitic,
                        "ني",
                        Some("-ني"),
                        "ERG",
                        vec!["ERG".into()],
                    ),
                ];
                out.push(CandidateParse {
                    rank: 0,
                    language: Language::Sd,
                    score: 0.94,
                    lemma: el.lemma.clone(),
                    lemma_unvocalized: el.lemma_unvocalized.clone(),
                    pos: PartOfSpeech::Noun,
                    gloss: el.gloss.clone(),
                    root: None,
                    pattern: None,
                    morphemes,
                    unimorph_tags: vec!["N".into(), "ERG".into()],
                    notes: Some("Ergative case marking".to_string()),
                    etymology: None,
                    literary_examples: Vec::new(),
                });
            }
        }
    }

    // C. Oblique plural -ن (-an) / -ؤن (-un)
    for &(suf, sgloss, tags_str) in &[
        ("ن", "PL.OBL", &["PL".into(), "OBL".into()][..]),
        ("ؤن", "PL.OBL", &["PL".into(), "OBL".into()][..]),
    ] {
        if let Some(before_suf) = norm.strip_suffix(suf) {
            if before_suf.chars().count() >= 2 {
                let pl_lemma = lookup_stem_lemma(pack, before_suf)?;
                if let Some(pl) = pl_lemma {
                    let morphemes = vec![
                        mk_morpheme(
                            norm,
                            MorphemeType::Stem,
                            before_suf,
                            Some(&pl.lemma),
                            &short_gloss(&pl.gloss, &pl.lemma),
                            vec!["N".into()],
                        ),
                        mk_morpheme(
                            norm,
                            MorphemeType::Suffix,
                            suf,
                            Some(suf),
                            sgloss,
                            tags_str.to_vec(),
                        ),
                    ];
                    out.push(CandidateParse {
                        rank: 0,
                        language: Language::Sd,
                        score: 0.93,
                        lemma: pl.lemma.clone(),
                        lemma_unvocalized: pl.lemma_unvocalized.clone(),
                        pos: PartOfSpeech::Noun,
                        gloss: pl.gloss.clone(),
                        root: None,
                        pattern: None,
                        morphemes,
                        unimorph_tags: {
                            let mut t = vec!["N".into()];
                            t.extend(tags_str.iter().cloned());
                            t
                        },
                        notes: None,
                        etymology: None,
                        literary_examples: Vec::new(),
                    });
                }
            }
        }
    }

    // D. Verb imperfective participle (-ندو/-ندي/-ندا) & past participle (-يو/-يا)
    for &(suf, sgloss, extra_tags) in &[
        (
            "ندو",
            "IPFV.MASC.SG",
            &["V", "V.PTCP", "IPFV", "MASC", "SG"][..],
        ),
        (
            "ندي",
            "IPFV.FEM.SG",
            &["V", "V.PTCP", "IPFV", "FEM", "SG"][..],
        ),
        (
            "ندا",
            "IPFV.MASC.PL",
            &["V", "V.PTCP", "IPFV", "MASC", "PL"][..],
        ),
        (
            "يو",
            "PST.MASC.SG",
            &["V", "V.PTCP", "PST", "MASC", "SG"][..],
        ),
        ("يا", "PST.FEM.SG", &["V", "V.PTCP", "PST", "FEM", "SG"][..]),
    ] {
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
                                extra_tags[1..].iter().map(|s| (*s).to_string()).collect(),
                            ),
                        ];
                        out.push(CandidateParse {
                            rank: 0,
                            language: Language::Sd,
                            score: 0.94,
                            lemma: verb.lemma.clone(),
                            lemma_unvocalized: verb.lemma_unvocalized.clone(),
                            pos: PartOfSpeech::Verb,
                            gloss: verb.gloss.clone(),
                            root: None,
                            pattern: None,
                            morphemes,
                            unimorph_tags: extra_tags.iter().map(|s| (*s).to_string()).collect(),
                            notes: None,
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

fn analyze_clitic_split(pack: &LoadedPack, norm: &str) -> Result<Vec<CandidateParse>, MorphError> {
    let mut out = Vec::new();

    for &(particle, pgloss, ptag) in SD_CLITIC_PARTICLES {
        let Some(left) = norm.strip_suffix(particle) else {
            continue;
        };
        if left.chars().count() < 2 {
            continue;
        }

        let left_forms = pack.lookup_morph_forms(left)?;
        let mut emitted_lemmas = std::collections::HashSet::new();
        if !left_forms.is_empty() {
            for lf in left_forms {
                let mut tags: Vec<String> = lf
                    .unimorph_tags
                    .split(';')
                    .filter(|s| !s.is_empty())
                    .map(str::to_string)
                    .collect();
                if lf.pos == PartOfSpeech::Pron {
                    if !tags.iter().any(|t| t == "3") {
                        tags.push("3".into());
                    }
                    if !tags.iter().any(|t| t == "SG") {
                        tags.push("SG".into());
                    }
                    if !tags.iter().any(|t| t == "OBL") {
                        tags.push("OBL".into());
                    }
                }
                if !tags.iter().any(|t| t == ptag) {
                    tags.push(ptag.to_string());
                }

                let morphemes = vec![
                    mk_morpheme(
                        norm,
                        MorphemeType::Stem,
                        left,
                        Some(&lf.lemma),
                        &short_gloss(&lf.gloss, &lf.lemma),
                        tags.clone(),
                    ),
                    mk_morpheme(
                        norm,
                        MorphemeType::Enclitic,
                        particle,
                        Some(particle),
                        pgloss,
                        vec![ptag.to_string()],
                    ),
                ];

                emitted_lemmas.insert(lf.lemma.clone());
                out.push(CandidateParse {
                    rank: 0,
                    language: Language::Sd,
                    score: 0.93,
                    lemma: lf.lemma.clone(),
                    lemma_unvocalized: lf.lemma_unvocalized.clone(),
                    pos: lf.pos,
                    gloss: lf.gloss.clone(),
                    root: None,
                    pattern: None,
                    morphemes,
                    unimorph_tags: tags,
                    notes: Some(format!("Space-omission split ({left} + {particle})")),
                    etymology: None,
                    literary_examples: Vec::new(),
                });
            }
        }
        if !emitted_lemmas.contains(left) {
            if let Some(lemma) = lookup_stem_lemma(pack, left)? {
                let mut tags = match lemma.pos {
                    PartOfSpeech::Pron => {
                        vec!["PRON".into(), "3".into(), "SG".into(), "OBL".into()]
                    }
                    PartOfSpeech::Verb => vec!["V".into()],
                    PartOfSpeech::Adj => vec!["ADJ".into()],
                    _ => vec!["N".into()],
                };
                if !tags.iter().any(|t| t == ptag) {
                    tags.push(ptag.to_string());
                }
                let morphemes = vec![
                    mk_morpheme(
                        norm,
                        MorphemeType::Stem,
                        left,
                        Some(&lemma.lemma),
                        &short_gloss(&lemma.gloss, &lemma.lemma),
                        tags.clone(),
                    ),
                    mk_morpheme(
                        norm,
                        MorphemeType::Enclitic,
                        particle,
                        Some(particle),
                        pgloss,
                        vec![ptag.to_string()],
                    ),
                ];
                out.push(CandidateParse {
                    rank: 0,
                    language: Language::Sd,
                    score: 0.88,
                    lemma: lemma.lemma.clone(),
                    lemma_unvocalized: lemma.lemma_unvocalized.clone(),
                    pos: lemma.pos,
                    gloss: lemma.gloss.clone(),
                    root: None,
                    pattern: None,
                    morphemes,
                    unimorph_tags: tags,
                    notes: Some(format!("Space-omission split ({left} + {particle})")),
                    etymology: None,
                    literary_examples: Vec::new(),
                });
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

/// Check if a character is a Sindhi implosive consonant
pub fn is_implosive(c: char) -> bool {
    SD_IMPLOSIVES.contains(&c)
}

/// Check if text contains Sindhi implosive consonants (indicates Arabic script Sindhi)
pub fn contains_implosives(text: &str) -> bool {
    text.chars().any(is_implosive)
}
