//! Persian (`fa`) morphological analyzer (`SPEC.md §4.3`).
//!
//! Combines:
//! 1. `ك/ي -> ک/ی` orthographic normalization and `ZWNJ` (`U+200C`) tolerance/restoration
//! 2. Direct inflection lookup (`surface.fst` -> `morph_forms`)
//! 3. Hazm-backed verb stem decomposition (`VP:` past stems & `VR:` present stems in `stems.fst`)
//!    for imperfective (`می‌`), negation (`نـ`), personal endings, and present perfect (`ـه‌ام`)
//! 4. Nominal/adjectival suffix, compound (`-گاه`), plural (`-ها`/`-ان`), superlative (`-ترین`),
//!    epenthetic `-ی-`, ezafe, and possessive enclitic decomposition
//! 5. Context-window light-verb MWE detection (`mwe_patterns`, e.g. `انجام دادن`).

use crate::normalize::{normalize_persian, strip_zwnj};
use crate::pack::{LemmaRow, LoadedPack, MorphFormRow};
use crate::schema::{
    CandidateParse, Language, MorphError, Morpheme, MorphemeType, PartOfSpeech, TextSpan,
};

const VERB_ENDINGS: &[(&str, &str, &[&str])] = &[
    ("یم", "1PL", &["1", "PL"]),
    ("ید", "2PL", &["2", "PL"]),
    ("ند", "3PL", &["3", "PL"]),
    ("م", "1SG", &["1", "SG"]),
    ("ی", "2SG", &["2", "SG"]),
    ("د", "3SG", &["3", "SG"]),
];

const PRF_COPULA_ENCLITICS: &[(&str, &str, &[&str])] = &[
    ("است", "3SG.COP", &["3", "SG"]),
    ("ایم", "1PL.COP", &["1", "PL"]),
    ("اید", "2PL.COP", &["2", "PL"]),
    ("اند", "3PL.COP", &["3", "PL"]),
    ("ام", "1SG.COP", &["1", "SG"]),
    ("ای", "2SG.COP", &["2", "SG"]),
];

const POSS_ENCLITICS: &[(&str, &str, &str)] = &[
    ("مان", "our (PSS1P)", "PSS1P"),
    ("تان", "your (PSS2P)", "PSS2P"),
    ("شان", "their (PSS3P)", "PSS3P"),
    ("ام", "my (PSS1S)", "PSS1S"),
    ("ات", "your (PSS2S)", "PSS2S"),
    ("اش", "his/her (PSS3S)", "PSS3S"),
    ("م", "my (PSS1S)", "PSS1S"),
    ("ت", "your (PSS2S)", "PSS2S"),
    ("ش", "his/her (PSS3S)", "PSS3S"),
];

const DERIV_NOUN_SUFFIXES: &[(&str, &str)] = &[
    ("گاه", "place"),
    ("ستان", "land/place"),
    ("خانه", "house"),
    ("نامه", "book/letter"),
    ("گر", "agent"),
];

pub fn analyze(
    pack: &LoadedPack,
    surface: &str,
    context: Option<&str>,
) -> Result<Vec<CandidateParse>, MorphError> {
    let norm = normalize_persian(surface);
    let no_zwnj = strip_zwnj(&norm);
    if no_zwnj.is_empty() {
        return Ok(Vec::new());
    }

    let mut parses: Vec<CandidateParse> = Vec::new();

    // 1. Direct lookup (with ZWNJ and ZWNJ-stripped)
    let mut direct_rows = pack.lookup_morph_forms(&norm)?;
    if direct_rows.is_empty() && no_zwnj != norm {
        direct_rows = pack.lookup_morph_forms(&no_zwnj)?;
    }
    for row in &direct_rows {
        parses.push(parse_from_morph_row(&norm, row));
    }

    // 2. Verbal decomposition (imperfective, negative, present perfect, past/present stems)
    parses.extend(analyze_verb(pack, &norm, &no_zwnj)?);

    // 3. Nominal / adjectival decomposition (plurals, enclitics, ezafe, superlative, compounds)
    parses.extend(analyze_nominal_and_adj(pack, &norm, &no_zwnj)?);

    // 4. Context-window light-verb MWE detection (`mwe_patterns`)
    if let Some(ctx) = context {
        parses.extend(analyze_light_verb_mwe(pack, &norm, &no_zwnj, ctx)?);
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
        language: Language::Fa,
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

fn analyze_verb(
    pack: &LoadedPack,
    norm: &str,
    no_zwnj: &str,
) -> Result<Vec<CandidateParse>, MorphError> {
    let mut out = Vec::new();
    let zwnj_restored = !norm.contains('\u{200C}');

    // A. Present perfect: [neg] + past_stem + ه + [ZWNJ] + copula_enclitic (e.g. خورده‌ام)
    for &(cop, cop_gloss, cop_tags) in PRF_COPULA_ENCLITICS {
        if let Some(before_cop) = no_zwnj.strip_suffix(cop) {
            if let Some(before_h) = before_cop.strip_suffix('ه') {
                let (neg, stem_cand) = if let Some(s) = before_h.strip_prefix('ن') {
                    (true, s)
                } else {
                    (false, before_h)
                };
                if let Some(lemma) = lookup_verb_stem(pack, "VP:", stem_cand)? {
                    let mut morphemes = Vec::new();
                    let mut tags = vec!["V".to_string()];
                    if neg {
                        morphemes.push(mk_morpheme(
                            norm,
                            MorphemeType::Prefix,
                            "ن",
                            Some("نـ"),
                            "NEG",
                            vec!["NEG".into()],
                        ));
                        tags.push("NEG".into());
                    }
                    tags.push("PRF".into());
                    for &t in cop_tags {
                        tags.push(t.to_string());
                    }
                    morphemes.push(mk_morpheme(
                        norm,
                        MorphemeType::Stem,
                        stem_cand,
                        Some(&lemma.lemma),
                        &format!("{} (PST stem)", short_gloss(&lemma.gloss, &lemma.lemma)),
                        vec!["PST".into()],
                    ));
                    morphemes.push(mk_morpheme(
                        norm,
                        MorphemeType::Suffix,
                        "ه",
                        Some("-ه"),
                        "PST.PTCP",
                        vec!["V.PTCP".into(), "PST".into()],
                    ));
                    morphemes.push(mk_morpheme(
                        norm,
                        MorphemeType::Enclitic,
                        cop,
                        Some(cop),
                        cop_gloss,
                        cop_tags.iter().map(|s| (*s).to_string()).collect(),
                    ));
                    out.push(CandidateParse {
                        etymology: None,
                        literary_examples: Vec::new(),
                        rank: 0,
                        language: Language::Fa,
                        score: 0.94,
                        lemma: lemma.lemma.clone(),
                        lemma_unvocalized: lemma.lemma_unvocalized.clone(),
                        pos: PartOfSpeech::Verb,
                        gloss: lemma.gloss.clone(),
                        root: None,
                        pattern: None,
                        morphemes,
                        unimorph_tags: tags,
                        notes: if zwnj_restored {
                            Some("Present perfect (ZWNJ restored)".to_string())
                        } else {
                            Some("Present perfect".to_string())
                        },
                    });
                }
            }
        }
    }

    struct VerbPrefixCand<'a> {
        prefs: Vec<(&'static str, &'static str)>,
        rest: &'a str,
        is_neg: bool,
        is_ipfv: bool,
        is_sbjv: bool,
    }

    // B. Prefix + Stem (past or present) + Personal Ending
    let mut pref_cands: Vec<VerbPrefixCand<'_>> = Vec::new();
    if let Some(rest) = no_zwnj.strip_prefix("نمی") {
        pref_cands.push(VerbPrefixCand {
            prefs: vec![("ن", "NEG"), ("می", "IPFV")],
            rest,
            is_neg: true,
            is_ipfv: true,
            is_sbjv: false,
        });
    } else if let Some(rest) = no_zwnj.strip_prefix("می") {
        pref_cands.push(VerbPrefixCand {
            prefs: vec![("می", "IPFV")],
            rest,
            is_neg: false,
            is_ipfv: true,
            is_sbjv: false,
        });
    } else if let Some(rest) = no_zwnj.strip_prefix('ن') {
        pref_cands.push(VerbPrefixCand {
            prefs: vec![("ن", "NEG")],
            rest,
            is_neg: true,
            is_ipfv: false,
            is_sbjv: false,
        });
    } else if let Some(rest) = no_zwnj.strip_prefix('ب') {
        pref_cands.push(VerbPrefixCand {
            prefs: vec![("ب", "SBJV")],
            rest,
            is_neg: false,
            is_ipfv: false,
            is_sbjv: true,
        });
    }
    pref_cands.push(VerbPrefixCand {
        prefs: Vec::new(),
        rest: no_zwnj,
        is_neg: false,
        is_ipfv: false,
        is_sbjv: false,
    });

    for VerbPrefixCand {
        prefs,
        rest,
        is_neg,
        is_ipfv,
        is_sbjv,
    } in pref_cands
    {
        if rest.is_empty() {
            continue;
        }
        // Try personal endings + zero ending (for 3SG past)
        for &(end, end_gloss, end_tags) in VERB_ENDINGS {
            let Some(stem_cand) = rest.strip_suffix(end) else {
                continue;
            };
            if stem_cand.is_empty() {
                continue;
            }
            // Check present stem (VR:)
            if let Some(lemma) = lookup_verb_stem(pack, "VR:", stem_cand)? {
                let mut morphemes = Vec::new();
                for &(p, pg) in &prefs {
                    morphemes.push(mk_morpheme(
                        norm,
                        MorphemeType::Prefix,
                        p,
                        Some(p),
                        pg,
                        vec![pg.to_string()],
                    ));
                }
                morphemes.push(mk_morpheme(
                    norm,
                    MorphemeType::Stem,
                    stem_cand,
                    Some(&lemma.lemma),
                    &format!("{} (PRS stem)", short_gloss(&lemma.gloss, &lemma.lemma)),
                    vec!["PRS".into()],
                ));
                morphemes.push(mk_morpheme(
                    norm,
                    MorphemeType::Suffix,
                    end,
                    Some(end),
                    end_gloss,
                    end_tags.iter().map(|s| (*s).to_string()).collect(),
                ));

                let mut tags = vec!["V".to_string()];
                if is_neg {
                    tags.push("NEG".into());
                }
                if is_sbjv {
                    tags.push("SBJV".into());
                } else {
                    tags.push("IND".into());
                }
                tags.push("PRS".into());
                for &t in end_tags {
                    tags.push(t.to_string());
                }

                let score = if is_ipfv || is_sbjv || is_neg {
                    0.95
                } else {
                    0.82
                };
                out.push(CandidateParse {
                    etymology: None,
                    literary_examples: Vec::new(),
                    rank: 0,
                    language: Language::Fa,
                    score,
                    lemma: lemma.lemma.clone(),
                    lemma_unvocalized: lemma.lemma_unvocalized.clone(),
                    pos: PartOfSpeech::Verb,
                    gloss: lemma.gloss.clone(),
                    root: None,
                    pattern: None,
                    morphemes,
                    unimorph_tags: tags,
                    notes: if is_ipfv && zwnj_restored {
                        Some("ZWNJ restored".to_string())
                    } else {
                        None
                    },
                });
            }

            // Check past stem (VP:)
            if let Some(lemma) = lookup_verb_stem(pack, "VP:", stem_cand)? {
                let mut morphemes = Vec::new();
                for &(p, pg) in &prefs {
                    morphemes.push(mk_morpheme(
                        norm,
                        MorphemeType::Prefix,
                        p,
                        Some(p),
                        pg,
                        vec![pg.to_string()],
                    ));
                }
                morphemes.push(mk_morpheme(
                    norm,
                    MorphemeType::Stem,
                    stem_cand,
                    Some(&lemma.lemma),
                    &format!("{} (PST stem)", short_gloss(&lemma.gloss, &lemma.lemma)),
                    vec!["PST".into()],
                ));
                morphemes.push(mk_morpheme(
                    norm,
                    MorphemeType::Suffix,
                    end,
                    Some(end),
                    end_gloss,
                    end_tags.iter().map(|s| (*s).to_string()).collect(),
                ));

                let mut tags = vec!["V".to_string()];
                if is_neg {
                    tags.push("NEG".into());
                }
                if is_ipfv {
                    tags.push("IPFV".into());
                }
                tags.push("PST".into());
                for &t in end_tags {
                    tags.push(t.to_string());
                }

                out.push(CandidateParse {
                    etymology: None,
                    literary_examples: Vec::new(),
                    rank: 0,
                    language: Language::Fa,
                    score: 0.94,
                    lemma: lemma.lemma.clone(),
                    lemma_unvocalized: lemma.lemma_unvocalized.clone(),
                    pos: PartOfSpeech::Verb,
                    gloss: lemma.gloss.clone(),
                    root: None,
                    pattern: None,
                    morphemes,
                    unimorph_tags: tags,
                    notes: if is_ipfv && zwnj_restored {
                        Some("ZWNJ restored".to_string())
                    } else {
                        None
                    },
                });
            }
        }
    }

    Ok(out)
}

fn analyze_nominal_and_adj(
    pack: &LoadedPack,
    norm: &str,
    no_zwnj: &str,
) -> Result<Vec<CandidateParse>, MorphError> {
    let mut out = Vec::new();
    let zwnj_restored = !norm.contains('\u{200C}');

    // A. Superlative / Comparative adjectives: -ترین, -تر (with or without ZWNJ)
    for &(suf, gloss, tag) in &[("ترین", "SPRL", "SPRL"), ("تر", "CMPR", "CMPR")] {
        if let Some(stem_cand) = no_zwnj.strip_suffix(suf) {
            if stem_cand.chars().count() >= 2 {
                if let Some(lemma) = lookup_stem_lemma(pack, stem_cand)? {
                    let morphemes = vec![
                        mk_morpheme(
                            norm,
                            MorphemeType::Stem,
                            stem_cand,
                            Some(&lemma.lemma),
                            &short_gloss(&lemma.gloss, &lemma.lemma),
                            vec!["ADJ".into()],
                        ),
                        mk_morpheme(
                            norm,
                            MorphemeType::Suffix,
                            suf,
                            Some(suf),
                            gloss,
                            vec![tag.into()],
                        ),
                    ];
                    out.push(CandidateParse {
                        etymology: None,
                        literary_examples: Vec::new(),
                        rank: 0,
                        language: Language::Fa,
                        score: 0.94,
                        lemma: lemma.lemma.clone(),
                        lemma_unvocalized: lemma.lemma_unvocalized.clone(),
                        pos: PartOfSpeech::Adj,
                        gloss: lemma.gloss.clone(),
                        root: None,
                        pattern: None,
                        morphemes,
                        unimorph_tags: vec!["ADJ".into(), tag.into()],
                        notes: if zwnj_restored {
                            Some("ZWNJ restored".to_string())
                        } else {
                            None
                        },
                    });
                }
            }
        }
    }

    // B. Peel optional enclitic (possessive or ezafe -ی) + optional plural (-ها / -ان)
    // Case B1: plural + epenthetic ی + possessive enclitic (e.g. کتابهایمان)
    for &(enc, enc_gloss, enc_tag) in POSS_ENCLITICS {
        if let Some(before_enc) = no_zwnj.strip_suffix(enc) {
            // Subcase: stem + ها + ی + enclitic
            if let Some(before_y) = before_enc.strip_suffix("های") {
                if before_y.chars().count() >= 2 {
                    if let Some(lemma) = lookup_stem_lemma(pack, before_y)? {
                        let mut morphemes = split_compound_noun_stem(pack, norm, before_y, &lemma);
                        morphemes.push(mk_morpheme(
                            norm,
                            MorphemeType::Suffix,
                            "ها",
                            Some("ها"),
                            "PL",
                            vec!["PL".into()],
                        ));
                        morphemes.push(mk_morpheme(
                            norm,
                            MorphemeType::LinkingElement,
                            "ی",
                            Some("ی"),
                            "epenthetic y",
                            vec!["LNK".into()],
                        ));
                        morphemes.push(mk_morpheme(
                            norm,
                            MorphemeType::Enclitic,
                            enc,
                            Some(enc),
                            enc_gloss,
                            vec![enc_tag.into()],
                        ));
                        out.push(CandidateParse {
                            etymology: None,
                            literary_examples: Vec::new(),
                            rank: 0,
                            language: Language::Fa,
                            score: 0.95,
                            lemma: lemma.lemma.clone(),
                            lemma_unvocalized: lemma.lemma_unvocalized.clone(),
                            pos: PartOfSpeech::Noun,
                            gloss: lemma.gloss.clone(),
                            root: None,
                            pattern: None,
                            morphemes,
                            unimorph_tags: vec!["N".into(), "PL".into(), enc_tag.into()],
                            notes: if zwnj_restored {
                                Some("ZWNJ restored".to_string())
                            } else {
                                None
                            },
                        });
                    }
                }
            }

            // Subcase: stem + ان (animate plural) + enclitic (e.g. دوستانم)
            if let Some(before_an) = before_enc.strip_suffix("ان") {
                if before_an.chars().count() >= 2 {
                    if let Some(lemma) = lookup_stem_lemma(pack, before_an)? {
                        let mut morphemes = split_compound_noun_stem(pack, norm, before_an, &lemma);
                        morphemes.push(mk_morpheme(
                            norm,
                            MorphemeType::Suffix,
                            "ان",
                            Some("ان"),
                            "PL.ANIM",
                            vec!["PL".into()],
                        ));
                        morphemes.push(mk_morpheme(
                            norm,
                            MorphemeType::Enclitic,
                            enc,
                            Some(enc),
                            enc_gloss,
                            vec![enc_tag.into()],
                        ));
                        out.push(CandidateParse {
                            rank: 0,
                            language: Language::Fa,
                            score: 0.94,
                            lemma: lemma.lemma.clone(),
                            lemma_unvocalized: lemma.lemma_unvocalized.clone(),
                            pos: PartOfSpeech::Noun,
                            gloss: lemma.gloss.clone(),
                            root: None,
                            pattern: None,
                            morphemes,
                            unimorph_tags: vec!["N".into(), "PL".into(), enc_tag.into()],
                            notes: None,
                            etymology: None,
                            literary_examples: Vec::new(),
                        });
                    }
                }
            }

            // Subcase: stem + enclitic directly (e.g. خانه‌اش -> خانه + اش)
            if before_enc.chars().count() >= 2 {
                // Only allow vocalic enclitics (ام/ات/اش) after silent-ه or ZWNJ
                let valid_vocalic = !matches!(enc, "ام" | "ات" | "اش")
                    || before_enc.ends_with('ه')
                    || norm.contains('\u{200C}');
                if valid_vocalic {
                    if let Some(lemma) = lookup_stem_lemma(pack, before_enc)? {
                        let mut morphemes =
                            split_compound_noun_stem(pack, norm, before_enc, &lemma);
                        morphemes.push(mk_morpheme(
                            norm,
                            MorphemeType::Enclitic,
                            enc,
                            Some(enc),
                            enc_gloss,
                            vec![enc_tag.into()],
                        ));
                        out.push(CandidateParse {
                            rank: 0,
                            language: Language::Fa,
                            score: 0.93,
                            lemma: lemma.lemma.clone(),
                            lemma_unvocalized: lemma.lemma_unvocalized.clone(),
                            pos: PartOfSpeech::Noun,
                            gloss: lemma.gloss.clone(),
                            root: None,
                            pattern: None,
                            morphemes,
                            unimorph_tags: vec!["N".into(), "SG".into(), enc_tag.into()],
                            notes: None,
                            etymology: None,
                            literary_examples: Vec::new(),
                        });
                    }
                }
            }
        }
    }

    // Case B2: stem + ها + ی (plural + orthographic ezafe, e.g. دانشگاه‌های)
    if let Some(stem_cand) = no_zwnj.strip_suffix("های") {
        if stem_cand.chars().count() >= 2 {
            if let Some(lemma) = lookup_stem_lemma(pack, stem_cand)? {
                let mut morphemes = split_compound_noun_stem(pack, norm, stem_cand, &lemma);
                morphemes.push(mk_morpheme(
                    norm,
                    MorphemeType::Suffix,
                    "ها",
                    Some("ها"),
                    "PL",
                    vec!["PL".into()],
                ));
                morphemes.push(mk_morpheme(
                    norm,
                    MorphemeType::Enclitic,
                    "ی",
                    Some("ی"),
                    "EZ",
                    vec!["EZ".into()],
                ));
                out.push(CandidateParse {
                    rank: 0,
                    language: Language::Fa,
                    score: 0.95,
                    lemma: lemma.lemma.clone(),
                    lemma_unvocalized: lemma.lemma_unvocalized.clone(),
                    pos: PartOfSpeech::Noun,
                    gloss: lemma.gloss.clone(),
                    root: None,
                    pattern: None,
                    morphemes,
                    unimorph_tags: vec!["N".into(), "PL".into(), "EZ".into()],
                    notes: None,
                    etymology: None,
                    literary_examples: Vec::new(),
                });
            }
        }
    }

    // Case B3: stem + ها (plural, with or without ZWNJ: کتابها / کتاب‌ها)
    if let Some(stem_cand) = no_zwnj.strip_suffix("ها") {
        if stem_cand.chars().count() >= 2 {
            if let Some(lemma) = lookup_stem_lemma(pack, stem_cand)? {
                let mut morphemes = split_compound_noun_stem(pack, norm, stem_cand, &lemma);
                morphemes.push(mk_morpheme(
                    norm,
                    MorphemeType::Suffix,
                    "ها",
                    Some("ها"),
                    "PL",
                    vec!["PL".into()],
                ));
                out.push(CandidateParse {
                    etymology: None,
                    literary_examples: Vec::new(),
                    rank: 0,
                    language: Language::Fa,
                    score: 0.94,
                    lemma: lemma.lemma.clone(),
                    lemma_unvocalized: lemma.lemma_unvocalized.clone(),
                    pos: PartOfSpeech::Noun,
                    gloss: lemma.gloss.clone(),
                    root: None,
                    pattern: None,
                    morphemes,
                    unimorph_tags: vec!["N".into(), "PL".into()],
                    notes: if zwnj_restored {
                        Some("ZWNJ restored".to_string())
                    } else {
                        None
                    },
                });
            }
        }
    }

    // Case B4: stem + ان (animate plural, e.g. دوستان)
    if let Some(stem_cand) = no_zwnj.strip_suffix("ان") {
        if stem_cand.chars().count() >= 3 {
            if let Some(lemma) = lookup_stem_lemma(pack, stem_cand)? {
                let mut morphemes = split_compound_noun_stem(pack, norm, stem_cand, &lemma);
                morphemes.push(mk_morpheme(
                    norm,
                    MorphemeType::Suffix,
                    "ان",
                    Some("ان"),
                    "PL.ANIM",
                    vec!["PL".into()],
                ));
                out.push(CandidateParse {
                    rank: 0,
                    language: Language::Fa,
                    score: 0.91,
                    lemma: lemma.lemma.clone(),
                    lemma_unvocalized: lemma.lemma_unvocalized.clone(),
                    pos: PartOfSpeech::Noun,
                    gloss: lemma.gloss.clone(),
                    root: None,
                    pattern: None,
                    morphemes,
                    unimorph_tags: vec!["N".into(), "PL".into()],
                    notes: None,
                    etymology: None,
                    literary_examples: Vec::new(),
                });
            }
        }
    }

    Ok(out)
}

fn split_compound_noun_stem(
    pack: &LoadedPack,
    norm: &str,
    stem_str: &str,
    lemma: &LemmaRow,
) -> Vec<Morpheme> {
    for &(suf, sgloss) in DERIV_NOUN_SUFFIXES {
        if let Some(base) = stem_str.strip_suffix(suf) {
            if base.chars().count() >= 2 && pack.stem_lookup(base).is_some() {
                let base_gloss = pack
                    .stem_lookup(base)
                    .and_then(|p| pack.lookup_lemma_by_id((p >> 8) as i64).ok().flatten())
                    .map(|r| short_gloss(&r.gloss, &r.lemma))
                    .unwrap_or_else(|| base.to_string());
                return vec![
                    mk_morpheme(
                        norm,
                        MorphemeType::Stem,
                        base,
                        Some(base),
                        &base_gloss,
                        vec!["N".into()],
                    ),
                    mk_morpheme(
                        norm,
                        MorphemeType::Suffix,
                        suf,
                        Some(suf),
                        sgloss,
                        vec!["NMLZ".into()],
                    ),
                ];
            }
        }
    }
    vec![mk_morpheme(
        norm,
        MorphemeType::Stem,
        stem_str,
        Some(&lemma.lemma),
        &short_gloss(&lemma.gloss, &lemma.lemma),
        vec!["N".into()],
    )]
}

fn analyze_light_verb_mwe(
    pack: &LoadedPack,
    norm: &str,
    no_zwnj: &str,
    context: &str,
) -> Result<Vec<CandidateParse>, MorphError> {
    let mut out = Vec::new();
    let mut partner_lemmas: Vec<String> = Vec::new();

    for raw_tok in context.split_whitespace() {
        let cleaned = raw_tok.trim_matches(|c: char| {
            matches!(
                c,
                '.' | ',' | '،' | '؛' | '؟' | '!' | ':' | '"' | '\'' | '(' | ')'
            )
        });
        let tok_norm = strip_zwnj(&normalize_persian(cleaned));
        if tok_norm.is_empty() || tok_norm == no_zwnj {
            continue;
        }
        // Check if context token is a past/present verb stem or inflected form of a light verb
        if let Some(l) = lookup_verb_stem(pack, "VP:", &tok_norm)? {
            partner_lemmas.push(l.lemma);
            continue;
        }
        if let Some(l) = lookup_verb_stem(pack, "VR:", &tok_norm)? {
            partner_lemmas.push(l.lemma);
            continue;
        }
        // Strip common verb prefix/ending to identify light verb lemma (e.g. می‌دهد -> دادن)
        let stripped_pref = tok_norm
            .strip_prefix("نمی")
            .or_else(|| tok_norm.strip_prefix("می"))
            .or_else(|| tok_norm.strip_prefix('ن'))
            .or_else(|| tok_norm.strip_prefix('ب'))
            .unwrap_or(&tok_norm);
        for &(end, _, _) in VERB_ENDINGS {
            if let Some(st) = stripped_pref.strip_suffix(end) {
                if let Some(l) = lookup_verb_stem(pack, "VP:", st)? {
                    partner_lemmas.push(l.lemma);
                } else if let Some(l) = lookup_verb_stem(pack, "VR:", st)? {
                    partner_lemmas.push(l.lemma);
                }
            }
        }
        // Also direct lookup
        if let Some(l) = lookup_stem_lemma(pack, &tok_norm)? {
            if l.pos == PartOfSpeech::Verb {
                partner_lemmas.push(l.lemma);
            }
        }
    }

    partner_lemmas.sort();
    partner_lemmas.dedup();

    for partner in partner_lemmas {
        if let Some(mwe) = pack.lookup_mwe(no_zwnj, &partner)? {
            out.push(CandidateParse {
                rank: 0,
                language: Language::Fa,
                score: 0.92,
                lemma: mwe.combined_lemma.clone(),
                lemma_unvocalized: Some(strip_zwnj(&mwe.combined_lemma)),
                pos: mwe.pos,
                gloss: mwe.gloss.clone(),
                root: None,
                pattern: None,
                morphemes: vec![Morpheme {
                    morpheme_type: MorphemeType::Stem,
                    surface: norm.to_string(),
                    citation: Some(mwe.combined_lemma.clone()),
                    gloss: format!(
                        "{} (with {partner})",
                        short_gloss(&mwe.gloss, &mwe.combined_lemma)
                    ),
                    span: Some(TextSpan::full_str(norm)),
                    is_non_concatenative: false,
                    features: vec!["N".into(), "SG".into()],
                }],
                unimorph_tags: vec!["N".into(), "SG".into()],
                notes: Some(format!("Light verb MWE in context: {}", mwe.combined_lemma)),
                etymology: None,
                literary_examples: Vec::new(),
            });
        }
    }

    Ok(out)
}

fn lookup_verb_stem(
    pack: &LoadedPack,
    prefix: &str,
    stem: &str,
) -> Result<Option<LemmaRow>, MorphError> {
    if stem.is_empty() {
        return Ok(None);
    }
    let key = format!("{prefix}{stem}");
    if let Some(packed) = pack.stem_lookup(&key) {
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
