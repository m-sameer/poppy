//! Urdu (`ur`) morphological analyzer (`SPEC.md §4.3`).
//!
//! Combines:
//! 1. Direct/oblique/vocative noun, pronoun, and verb lookup (`surface.fst` -> `morph_forms`)
//! 2. Explicit kasra *ezafe* decomposition (`وزیرِاعظم`, `قابلِتوجہ`)
//! 3. Productive inflectional, causative (`-انا`), and demonym (`-ی` + `-وں`) decomposition
//!    validated against `stems.fst`
//! 4. Conservative Nastaliq space-omission splitting (`اسنے` -> `اس` + `نے`) when direct
//!    lookup fails, constrained to closed-class Urdu postpositions/auxiliaries.

use crate::normalize::normalize_urdu;
use crate::pack::{LemmaRow, LoadedPack, MorphFormRow, RawMorphemeJson};
use crate::schema::{
    CandidateParse, Evidence, Language, MorphError, Morpheme, MorphemeType, Origin, PartOfSpeech,
    TextSpan,
};
use crate::vowels::{compare_romanized, compare_vocalized};

/// Closed-class Urdu postpositions & auxiliaries for conservative Nastaliq space-omission splitting.
const UR_CLITIC_PARTICLES: &[(&str, &str, &str)] = &[
    ("نے", "ERG", "ERG"),
    ("کو", "DAT/ACC", "DAT"),
    ("سے", "from/with", "ABL"),
    ("میں", "in", "LOC"),
    ("پر", "on", "LOC"),
    ("کا", "of (M.SG)", "GEN"),
    ("کی", "of (F)", "GEN"),
    ("کے", "of (M.PL/OBL)", "GEN"),
    ("ہیں", "are (PRS.PL)", "PRS"),
    ("ہے", "is (PRS.SG)", "PRS"),
    ("تھے", "were (PST.M.PL)", "PST"),
    ("تھی", "was (PST.F)", "PST"),
    ("تھا", "was (PST.M.SG)", "PST"),
    ("گے", "FUT.M.PL", "FUT"),
    ("گی", "FUT.F", "FUT"),
    ("گا", "FUT.M.SG", "FUT"),
];

pub fn analyze(
    pack: &LoadedPack,
    surface: &str,
    _context: Option<&str>,
) -> Result<Vec<CandidateParse>, MorphError> {
    let norm_kasra = normalize_urdu(surface, true);
    let norm = normalize_urdu(surface, false);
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

    // 2. Explicit kasra ezafe construction (e.g. وزیرِاعظم, قابلِتوجہ)
    if norm_kasra.contains('\u{0650}') && !kasra_is_lexical(surface, &direct_rows) {
        parses.extend(analyze_ezafe(pack, &norm_kasra, &direct_rows)?);
    }

    // 3. Productive causative (-انا), demonym+oblique (-یوں), and verb/noun suffix decomposition
    parses.extend(analyze_productive(pack, &norm, &direct_rows)?);

    // 4. Conservative Nastaliq space-omission splitting:
    // Run when direct lookup found nothing, OR when direct lookup only returned unsegmented
    // pronoun+postposition concatenations (e.g. Apertium `اسنے` -> `اس` + `نے`).
    let has_only_unsegmented_pron = !direct_rows.is_empty()
        && direct_rows.iter().any(|r| {
            r.pos == PartOfSpeech::Pron && (r.morphemes_json.is_empty() || r.morphemes_json == "[]")
        });
    if (direct_rows.is_empty() && parses.is_empty()) || has_only_unsegmented_pron {
        parses.extend(analyze_nastaliq_split(pack, &norm)?);
    }

    Ok(parses)
}

/// True when the typed kasra is a vowel inside a listed word (`عِلْم`), not ezafe.
fn kasra_is_lexical(surface: &str, direct_rows: &[MorphFormRow]) -> bool {
    direct_rows.iter().any(|row| {
        let fit = match (&row.vocalized, &row.translit) {
            (Some(vocalized), _) => compare_vocalized(surface, vocalized),
            (None, Some(translit)) => compare_romanized(surface, translit),
            (None, None) => return false,
        };
        fit.agreements > 0 && fit.conflicts == 0 && !row.lemma.contains('\u{0650}')
    })
}

fn parse_from_morph_row(norm: &str, row: &MorphFormRow) -> Result<CandidateParse, MorphError> {
    let tags: Vec<String> = row
        .unimorph_tags
        .split(';')
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect();

    let stored = row.stored_morphemes()?;
    let morphemes = if stored.is_empty() {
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
        materialize_morphemes(norm, &stored, &row.lemma)
    };

    let freq_term = ((row.log_freq + 10.0) / 10.0).clamp(0.05, 1.0);
    // A word is more likely its own headword than a rare plural of another one
    // (`کتاب` "book", not the plural of `کاتب` "writer").
    let headword_bonus = if row.lemma == norm { 0.04 } else { 0.0 };
    let score =
        (0.52 + 0.25 * freq_term + 0.15 * row.score_prior + headword_bonus).clamp(0.1, 0.92);

    Ok(CandidateParse {
        score,
        lemma: row.lemma.clone(),
        lemma_unvocalized: row.lemma_unvocalized.clone(),
        pos: row.pos,
        gloss: row.gloss.clone(),
        morphemes,
        unimorph_tags: tags,
        ..row.parse_base(Language::Ur, Evidence::Attested)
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
    // A single letter is never an ezafe head or dependent: there the kasra is a vowel.
    if left.chars().count() < 2 || right.chars().count() < 2 {
        return Ok(out);
    }

    let left_lemma = lookup_stem_lemma(pack, left)?;
    let right_lemma = lookup_stem_lemma(pack, right)?;
    // When the whole word is listed, only two listed parts are enough to suggest ezafe.
    let listed_parts = left_lemma.is_some() as u8 + right_lemma.is_some() as u8;
    if listed_parts < if direct_rows.is_empty() { 1 } else { 2 } {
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

    // Determine POS & tags from left head or direct compound entry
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

    let (evidence, origin) = match direct_rows.first() {
        Some(row) => (Evidence::Attested, row.origin()),
        None => (
            if left_lemma.is_some() && right_lemma.is_some() {
                Evidence::Derived
            } else {
                Evidence::Conjectured
            },
            Origin {
                lemma_id: None,
                source_mask: [&left_lemma, &right_lemma]
                    .into_iter()
                    .flatten()
                    .fold(0, |mask, lemma| mask | lemma.source_mask),
            },
        ),
    };

    // Emit compound ezafe lemma (e.g. وزیرِاعظم, قابلِتوجہ)
    out.push(CandidateParse {
        score: 0.96,
        lemma: norm_kasra.to_string(),
        lemma_unvocalized: Some(format!("{left}{right}")),
        pos,
        gloss: compound_gloss,
        morphemes: morphemes.clone(),
        unimorph_tags: tags.clone(),
        notes: Some("Ezafe construction".to_string()),
        ..CandidateParse::base(Language::Ur, evidence, origin)
    });

    // Also emit under the head lemma (e.g. وزیر, قابل)
    if let Some(ll) = left_lemma {
        out.push(CandidateParse {
            score: 0.90,
            lemma: ll.lemma.clone(),
            lemma_unvocalized: ll.lemma_unvocalized.clone(),
            pos,
            gloss: ll.gloss.clone(),
            morphemes,
            unimorph_tags: tags,
            notes: Some(format!("Ezafe head ({left} + ِ + {right})")),
            ..ll.parse_base(Language::Ur, Evidence::Derived)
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

    // A. Causative verb derivation: <base_verb_stem> + ا + نا (e.g. سمجھانا <- سمجھنا)
    if let Some(before_na) = norm.strip_suffix("انا") {
        if before_na.chars().count() >= 2 {
            let key = format!("V:{before_na}");
            if let Some(packed) = pack.stem_lookup(&key) {
                if let Some(base_verb) = pack.lookup_lemma_by_id((packed >> 8) as i64)? {
                    let morphemes = vec![
                        mk_morpheme(
                            norm,
                            MorphemeType::Stem,
                            before_na,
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
                            "نا",
                            Some("-نا"),
                            "NFIN",
                            vec!["NFIN".into()],
                        ),
                    ];
                    let tags = vec!["V".into(), "NFIN".into(), "CAUS".into()];

                    // Emit lexicalized causative lemma (e.g. سمجھانا)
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
                    let listed = direct_rows.iter().find(|r| r.pos == PartOfSpeech::Verb);
                    let (evidence, origin) = match listed {
                        Some(row) => (Evidence::Attested, row.origin()),
                        None => (
                            Evidence::Derived,
                            Origin {
                                lemma_id: None,
                                source_mask: base_verb.source_mask,
                            },
                        ),
                    };
                    out.push(CandidateParse {
                        score: 0.95,
                        lemma: norm.to_string(),
                        lemma_unvocalized: Some(norm.to_string()),
                        pos: PartOfSpeech::Verb,
                        gloss: caus_gloss,
                        morphemes: morphemes.clone(),
                        unimorph_tags: tags.clone(),
                        notes: Some(format!("Causative of {}", base_verb.lemma)),
                        ..CandidateParse::base(Language::Ur, evidence, origin)
                    });

                    // Emit base verb lemma (e.g. سمجھنا)
                    out.push(CandidateParse {
                        score: 0.90,
                        lemma: base_verb.lemma.clone(),
                        lemma_unvocalized: base_verb.lemma_unvocalized.clone(),
                        pos: PartOfSpeech::Verb,
                        gloss: base_verb.gloss.clone(),
                        morphemes,
                        unimorph_tags: tags,
                        notes: Some("Causative derivation".to_string()),
                        ..base_verb.parse_base(Language::Ur, Evidence::Derived)
                    });
                }
            }
        }
    }

    // B. Demonym / Nisba (-ی) + Oblique Plural (-وں): e.g. پاکستانیوں -> پاکستان + ی + وں
    if let Some(before_on) = norm.strip_suffix("وں") {
        if let Some(base_stem) = before_on.strip_suffix('ی') {
            if base_stem.chars().count() >= 3 {
                let derived_lemma = lookup_stem_lemma(pack, before_on)?;
                let base_lemma = lookup_stem_lemma(pack, base_stem)?;
                if let (Some(dl), Some(bl)) = (derived_lemma, base_lemma) {
                    let morphemes = vec![
                        mk_morpheme(
                            norm,
                            MorphemeType::Stem,
                            base_stem,
                            Some(&bl.lemma),
                            &short_gloss(&bl.gloss, &bl.lemma),
                            vec!["N".into()],
                        ),
                        mk_morpheme(
                            norm,
                            MorphemeType::Suffix,
                            "ی",
                            Some("-ی"),
                            "DEMONYM",
                            vec!["DERIV".into()],
                        ),
                        mk_morpheme(
                            norm,
                            MorphemeType::Suffix,
                            "وں",
                            Some("-وں"),
                            "PL.OBL",
                            vec!["PL".into(), "OBL".into()],
                        ),
                    ];
                    out.push(CandidateParse {
                        score: 0.96,
                        lemma: dl.lemma.clone(),
                        lemma_unvocalized: dl.lemma_unvocalized.clone(),
                        pos: PartOfSpeech::Noun,
                        gloss: dl.gloss.clone(),
                        morphemes,
                        unimorph_tags: vec!["N".into(), "PL".into(), "OBL".into()],
                        notes: Some(format!("Derived from {} + -ی + -وں", bl.lemma)),
                        ..dl.parse_base(Language::Ur, Evidence::Derived)
                    });
                }
            }
        }

        // General oblique plural fallback (-وں) against masculine -ا stems (NM:) or direct stems
        if before_on.chars().count() >= 2 {
            let nm_key = format!("NM:{before_on}");
            if let Some(packed) = pack.stem_lookup(&nm_key) {
                if let Some(lemma) = pack.lookup_lemma_by_id((packed >> 8) as i64)? {
                    let morphemes = vec![
                        mk_morpheme(
                            norm,
                            MorphemeType::Stem,
                            before_on,
                            Some(&lemma.lemma),
                            &short_gloss(&lemma.gloss, &lemma.lemma),
                            vec!["N".into(), "MASC".into()],
                        ),
                        mk_morpheme(
                            norm,
                            MorphemeType::Suffix,
                            "وں",
                            Some("-وں"),
                            "PL.OBL",
                            vec!["PL".into(), "OBL".into()],
                        ),
                    ];
                    out.push(CandidateParse {
                        score: 0.93,
                        lemma: lemma.lemma.clone(),
                        lemma_unvocalized: lemma.lemma_unvocalized.clone(),
                        pos: PartOfSpeech::Noun,
                        gloss: lemma.gloss.clone(),
                        morphemes,
                        unimorph_tags: vec!["N".into(), "MASC".into(), "PL".into(), "OBL".into()],
                        ..lemma.parse_base(Language::Ur, Evidence::Derived)
                    });
                }
            } else if let Some(lemma) = lookup_stem_lemma(pack, before_on)? {
                if lemma.pos == PartOfSpeech::Noun {
                    let morphemes = vec![
                        mk_morpheme(
                            norm,
                            MorphemeType::Stem,
                            before_on,
                            Some(&lemma.lemma),
                            &short_gloss(&lemma.gloss, &lemma.lemma),
                            vec!["N".into()],
                        ),
                        mk_morpheme(
                            norm,
                            MorphemeType::Suffix,
                            "وں",
                            Some("-وں"),
                            "PL.OBL",
                            vec!["PL".into(), "OBL".into()],
                        ),
                    ];
                    // Infer gender from citation form if available
                    let mut tags = vec!["N".into()];
                    if let Ok(cforms) = pack.lookup_morph_forms(before_on) {
                        if let Some(cf) = cforms.first() {
                            if cf.unimorph_tags.contains("MASC") {
                                tags.push("MASC".into());
                            } else if cf.unimorph_tags.contains("FEM") {
                                tags.push("FEM".into());
                            }
                        }
                    }
                    tags.push("PL".into());
                    tags.push("OBL".into());
                    out.push(CandidateParse {
                        score: 0.92,
                        lemma: lemma.lemma.clone(),
                        lemma_unvocalized: lemma.lemma_unvocalized.clone(),
                        pos: PartOfSpeech::Noun,
                        gloss: lemma.gloss.clone(),
                        morphemes,
                        unimorph_tags: tags,
                        ..lemma.parse_base(Language::Ur, Evidence::Derived)
                    });
                }
            }
        }
    }

    // C. Verb imperfective participle (-تے, -تا, -تی) & 1SG subjunctive (-ؤں, -وں) fallback
    for &(suf, sgloss, extra_tags) in &[
        (
            "تے",
            "IPFV.MASC.PL",
            &["V", "V.PTCP", "IPFV", "MASC", "PL"][..],
        ),
        (
            "تا",
            "IPFV.MASC.SG",
            &["V", "V.PTCP", "IPFV", "MASC", "SG"][..],
        ),
        ("تی", "IPFV.FEM", &["V", "V.PTCP", "IPFV", "FEM", "SG"][..]),
        ("ؤں", "1SG.SBJV", &["V", "SBJV", "1", "SG"][..]),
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
                            score: 0.94,
                            lemma: verb.lemma.clone(),
                            lemma_unvocalized: verb.lemma_unvocalized.clone(),
                            pos: PartOfSpeech::Verb,
                            gloss: verb.gloss.clone(),
                            morphemes,
                            unimorph_tags: extra_tags.iter().map(|s| (*s).to_string()).collect(),
                            ..verb.parse_base(Language::Ur, Evidence::Derived)
                        });
                    }
                }
            }
        }
    }

    Ok(out)
}

fn analyze_nastaliq_split(
    pack: &LoadedPack,
    norm: &str,
) -> Result<Vec<CandidateParse>, MorphError> {
    let mut out = Vec::new();

    for &(particle, pgloss, ptag) in UR_CLITIC_PARTICLES {
        let Some(left) = norm.strip_suffix(particle) else {
            continue;
        };
        if left.chars().count() < 2 {
            continue;
        }

        // Validate left segment against morph_forms (e.g. اس -> oblique of وہ, یہ, اس)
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
                    score: 0.93,
                    lemma: lf.lemma.clone(),
                    lemma_unvocalized: lf.lemma_unvocalized.clone(),
                    pos: lf.pos,
                    gloss: lf.gloss.clone(),
                    morphemes,
                    unimorph_tags: tags,
                    notes: Some(format!(
                        "Nastaliq space-omission split ({left} + {particle})"
                    )),
                    ..lf.parse_base(Language::Ur, Evidence::Conjectured)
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
                    score: 0.88,
                    lemma: lemma.lemma.clone(),
                    lemma_unvocalized: lemma.lemma_unvocalized.clone(),
                    pos: lemma.pos,
                    gloss: lemma.gloss.clone(),
                    morphemes,
                    unimorph_tags: tags,
                    notes: Some(format!(
                        "Nastaliq space-omission split ({left} + {particle})"
                    )),
                    ..lemma.parse_base(Language::Ur, Evidence::Conjectured)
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
