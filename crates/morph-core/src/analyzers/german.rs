//! German (`de`) morphological analyzer (`SPEC.md §4.1`).
//!
//! Combines:
//! 1. Direct inflectional lookup (`surface.fst` -> `morph_forms`)
//! 2. Separable verb prefix resolution (`ge-` participle infix & `-zu-` infinitive)
//! 3. Recursive compound splitting with CharSplit n-gram boundary scores + Fugenlaute
//! 4. Productive derivational prefix/suffix decomposition validated against `stems.fst`

use std::collections::{HashMap, HashSet};

use crate::normalize::normalize_german;
use crate::pack::{LoadedPack, MorphFormRow};
use crate::schema::{
    CandidateParse, Evidence, Language, MorphError, Morpheme, MorphemeType, Origin, PartOfSpeech,
    TextSpan,
};

const SEPARABLE_PREFIXES: &[(&str, &str)] = &[
    ("auseinander", "apart"),
    ("gegenüber", "opposite"),
    ("entgegen", "toward"),
    ("zusammen", "together"),
    ("hinunter", "down"),
    ("herunter", "down"),
    ("zurück", "back"),
    ("hinauf", "up"),
    ("herauf", "up"),
    ("hinaus", "out"),
    ("heraus", "out"),
    ("hinein", "into"),
    ("herein", "in"),
    ("weiter", "further"),
    ("wieder", "again"),
    ("vorbei", "past"),
    ("voraus", "ahead"),
    ("vorher", "before"),
    ("nieder", "down"),
    ("unter", "under"),
    ("über", "over"),
    ("durch", "through"),
    ("herum", "around"),
    ("daher", "along"),
    ("dabei", "with"),
    ("dazu", "thereto"),
    ("fort", "away"),
    ("frei", "free"),
    ("fest", "firm"),
    ("heim", "home"),
    ("hoch", "high"),
    ("nach", "after"),
    ("raus", "out"),
    ("rein", "in"),
    ("teil", "part"),
    ("voll", "full"),
    ("ab", "off/from"),
    ("an", "at/on"),
    ("auf", "open/up"),
    ("aus", "out"),
    ("bei", "by"),
    ("dar", "there"),
    ("ein", "in"),
    ("her", "hither"),
    ("hin", "thither"),
    ("los", "loose"),
    ("mit", "with"),
    ("vor", "before"),
    ("weg", "away"),
    ("zu", "to/closed"),
];

const DERIVATIONAL_PREFIXES: &[(&str, &str)] = &[
    ("zurück", "back"),
    ("zusammen", "together"),
    ("gegen", "against"),
    ("wider", "against"),
    ("unter", "under"),
    ("durch", "through"),
    ("über", "over"),
    ("miss", "mis-"),
    ("ver", "ver-"),
    ("ent", "de-/away"),
    ("zer", "apart"),
    ("aus", "out"),
    ("auf", "up/open"),
    ("ein", "in"),
    ("mit", "with"),
    ("vor", "before"),
    ("un", "un-/not"),
    ("ab", "off/from"),
    ("an", "at/on"),
    ("be", "be-"),
    ("er", "er-"),
    ("ge", "ge-"),
    ("um", "around"),
    ("zu", "to"),
];

struct DerivSuffix {
    suffix: &'static str,
    gloss: &'static str,
    pos: PartOfSpeech,
    gender: Option<&'static str>,
    feature: &'static str,
}

const DERIVATIONAL_SUFFIXES: &[DerivSuffix] = &[
    DerivSuffix {
        suffix: "schaft",
        gloss: "-ship",
        pos: PartOfSpeech::Noun,
        gender: Some("FEM"),
        feature: "NMLZ",
    },
    DerivSuffix {
        suffix: "keit",
        gloss: "NMLZ",
        pos: PartOfSpeech::Noun,
        gender: Some("FEM"),
        feature: "NMLZ",
    },
    DerivSuffix {
        suffix: "heit",
        gloss: "NMLZ",
        pos: PartOfSpeech::Noun,
        gender: Some("FEM"),
        feature: "NMLZ",
    },
    DerivSuffix {
        suffix: "lich",
        gloss: "ADJ",
        pos: PartOfSpeech::Adj,
        gender: None,
        feature: "ADJ",
    },
    DerivSuffix {
        suffix: "isch",
        gloss: "ADJ",
        pos: PartOfSpeech::Adj,
        gender: None,
        feature: "ADJ",
    },
    DerivSuffix {
        suffix: "haft",
        gloss: "ADJ",
        pos: PartOfSpeech::Adj,
        gender: None,
        feature: "ADJ",
    },
    DerivSuffix {
        suffix: "ung",
        gloss: "NMLZ",
        pos: PartOfSpeech::Noun,
        gender: Some("FEM"),
        feature: "NMLZ",
    },
    DerivSuffix {
        suffix: "bar",
        gloss: "ADJ",
        pos: PartOfSpeech::Adj,
        gender: None,
        feature: "ADJ",
    },
    DerivSuffix {
        suffix: "los",
        gloss: "-less",
        pos: PartOfSpeech::Adj,
        gender: None,
        feature: "ADJ",
    },
    DerivSuffix {
        suffix: "sam",
        gloss: "ADJ",
        pos: PartOfSpeech::Adj,
        gender: None,
        feature: "ADJ",
    },
    DerivSuffix {
        suffix: "tum",
        gloss: "NMLZ",
        pos: PartOfSpeech::Noun,
        gender: Some("NEUT"),
        feature: "NMLZ",
    },
    DerivSuffix {
        suffix: "nis",
        gloss: "NMLZ",
        pos: PartOfSpeech::Noun,
        gender: Some("NEUT"),
        feature: "NMLZ",
    },
    DerivSuffix {
        suffix: "ig",
        gloss: "ADJ",
        pos: PartOfSpeech::Adj,
        gender: None,
        feature: "ADJ",
    },
];

/// Linking elements (Fugenlaute) ordered by productivity.
const FUGENLAUTE: &[&str] = &["", "s", "es", "n", "en", "er", "e"];

pub fn analyze(
    pack: &LoadedPack,
    surface: &str,
    context: Option<&str>,
) -> Result<Vec<CandidateParse>, MorphError> {
    let norm = normalize_german(surface);
    if norm.is_empty() {
        return Ok(Vec::new());
    }

    let mut parses: Vec<CandidateParse> = Vec::new();
    let context_case = infer_german_case_from_context(&norm, context);

    // 1. Direct inflectional lookup in surface.fst -> morph_forms.
    let mut direct_rows = pack.lookup_morph_forms(&norm)?;
    if direct_rows.is_empty() {
        let lower = norm.to_lowercase();
        if lower != norm {
            direct_rows = pack.lookup_morph_forms(&lower)?;
        }
    }

    for row in &direct_rows {
        let mut parse = build_parse_from_form_row(pack, &norm, row, context_case)?;
        // If this is a known noun/adj lemma with a trivial 1-stem morpheme list,
        // enrich its morpheme breakdown via compound splitting or derivational peel.
        if parse.morphemes.len() == 1 && norm.chars().count() >= 6 {
            // A verb form is never a noun compound (gingen is not Gin + Gen).
            let compound = row.pos != PartOfSpeech::Verb;
            if let Some((decomp, note)) = decompose_german_surface(pack, &norm, compound)? {
                if decomp.len() > 1 {
                    parse.morphemes = decomp;
                    if parse.notes.is_none() {
                        parse.notes = note;
                    }
                    parse.score += 0.10;
                }
            }
        } else if parse.morphemes.len() == 2
            && parse.morphemes[0].morpheme_type == MorphemeType::Stem
            && parse.morphemes[1].morpheme_type == MorphemeType::Suffix
            && parse.morphemes[0].surface.chars().count() >= 6
        {
            // Also decompose derivational stems inside inflected nouns (e.g. Freundschaft + en -> Freund + schaft + en).
            let stem_surf = parse.morphemes[0].surface.clone();
            if let Some(mut inner) = peel_derivation(pack, &stem_surf, 0)? {
                if inner.len() > 1 {
                    restore_initial_case(&norm, &mut inner);
                    inner.push(parse.morphemes[1].clone());
                    assign_sequential_spans(&norm, &mut inner);
                    parse.morphemes = inner;
                    parse.score += 0.08;
                }
            }
        }
        parses.push(parse);
    }

    // 2. Separable verb resolution (ge- participle and -zu- infinitive).
    if let Some(sep_parse) = try_separable_verb(pack, &norm)? {
        parses.push(sep_parse);
    }

    // 3. Recursive compound splitting (CharSplit + Fugenlaute + stems.fst) for OOV or compounds.
    if parses.is_empty() && norm.chars().count() >= 6 {
        if let Some(comp_parse) = analyze_oov_compound_or_derivation(pack, &norm, context_case)? {
            parses.push(comp_parse);
        }
    }

    Ok(parses)
}

fn build_parse_from_form_row(
    _pack: &LoadedPack,
    surface: &str,
    row: &MorphFormRow,
    context_case: Option<&'static str>,
) -> Result<CandidateParse, MorphError> {
    let mut tags: Vec<String> = row
        .unimorph_tags
        .split(';')
        .filter(|t| !t.is_empty())
        .map(str::to_string)
        .collect();

    // Ensure verbal forms (including UniMorph V.PTCP participles) carry the canonical "V" POS tag.
    if row.pos == PartOfSpeech::Verb && !tags.iter().any(|t| t == "V") {
        tags.insert(0, "V".to_string());
    }

    // Apply context-inferred grammatical case for nouns if the form is case-syncretic.
    if row.pos == PartOfSpeech::Noun {
        if let Some(ctx_case) = context_case {
            if let Some(existing) = tags
                .iter_mut()
                .find(|t| matches!(t.as_str(), "NOM" | "ACC" | "DAT" | "GEN"))
            {
                *existing = ctx_case.to_string();
            } else {
                tags.push(ctx_case.to_string());
            }
        }
    }

    let raw_morphs = row.stored_morphemes()?;

    let mut morphemes = if raw_morphs.is_empty() {
        vec![Morpheme {
            morpheme_type: MorphemeType::Stem,
            surface: surface.to_string(),
            citation: Some(row.lemma.clone()),
            gloss: short_gloss(&row.gloss, &row.lemma),
            span: Some(TextSpan::full_str(surface)),
            is_non_concatenative: false,
            features: tags.clone(),
        }]
    } else {
        raw_morphs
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
            .collect()
    };
    assign_sequential_spans(surface, &mut morphemes);

    let base_score = 0.70 + row.score_prior + ((row.log_freq + 10.0) / 25.0).clamp(0.0, 0.25);

    Ok(CandidateParse {
        score: base_score,
        lemma: row.lemma.clone(),
        pos: row.pos,
        gloss: row.gloss.clone(),
        morphemes,
        unimorph_tags: tags,
        ..row.parse_base(Language::De, Evidence::Attested)
    })
}

/// Detect separable verb `ge-` past participles and `-zu-` infinitives (`SPEC.md §4.1`).
fn try_separable_verb(
    pack: &LoadedPack,
    surface: &str,
) -> Result<Option<CandidateParse>, MorphError> {
    let low = surface.to_lowercase();
    for &(pref, pref_gloss) in SEPARABLE_PREFIXES {
        if !low.starts_with(pref) {
            continue;
        }
        let pref_len = pref.len();
        let after_pref = &low[pref_len..];

        // Case A: <pref> + zu + <infinitive> (e.g. zurückzukommen -> zurück + zu + komm + en)
        if let Some(inf) = after_pref.strip_prefix("zu") {
            if inf.ends_with("en") && inf.chars().count() >= 4 {
                let stem_str = &inf[..inf.len() - 2];
                let mwe = pack.lookup_mwe(pref, inf)?;
                let combined_str = format!("{pref}{inf}");
                let combined_stem = pack.stem_lookup(&combined_str);
                if mwe.is_some() || (combined_stem.is_some() && pack.stem_lookup(inf).is_some()) {
                    let (lemma, gloss) = if let Some(m) = mwe {
                        (m.combined_lemma, m.gloss)
                    } else if let Some(packed) = combined_stem {
                        let lid = (packed >> 8) as i64;
                        if let Some(lr) = pack.lookup_lemma_by_id(lid)? {
                            (lr.lemma, lr.gloss)
                        } else {
                            (combined_str.clone(), combined_str.clone())
                        }
                    } else {
                        (combined_str.clone(), combined_str.clone())
                    };

                    let base_gloss =
                        lookup_stem_gloss(pack, inf)?.unwrap_or_else(|| inf.to_string());
                    let surf_pref = slice_same_char_range(surface, 0, pref.chars().count());
                    let surf_zu = slice_same_char_range(surface, pref.chars().count(), 2);
                    let stem_chars = stem_str.chars().count();
                    let surf_stem =
                        slice_same_char_range(surface, pref.chars().count() + 2, stem_chars);
                    let surf_en =
                        slice_same_char_range(surface, pref.chars().count() + 2 + stem_chars, 2);

                    let mut morphemes = vec![
                        Morpheme {
                            morpheme_type: MorphemeType::Prefix,
                            surface: surf_pref,
                            citation: Some(pref.to_string()),
                            gloss: pref_gloss.to_string(),
                            span: None,
                            is_non_concatenative: false,
                            features: vec!["SEP".to_string()],
                        },
                        Morpheme {
                            morpheme_type: MorphemeType::Prefix,
                            surface: surf_zu,
                            citation: Some("zu".to_string()),
                            gloss: "to (INF)".to_string(),
                            span: None,
                            is_non_concatenative: false,
                            features: vec!["NFIN".to_string()],
                        },
                        Morpheme {
                            morpheme_type: MorphemeType::Stem,
                            surface: surf_stem,
                            citation: Some(inf.to_string()),
                            gloss: short_gloss(&base_gloss, inf),
                            span: None,
                            is_non_concatenative: false,
                            features: vec!["V".to_string()],
                        },
                        Morpheme {
                            morpheme_type: MorphemeType::Suffix,
                            surface: surf_en,
                            citation: Some("-en".to_string()),
                            gloss: "NFIN".to_string(),
                            span: None,
                            is_non_concatenative: false,
                            features: vec!["NFIN".to_string()],
                        },
                    ];
                    assign_sequential_spans(surface, &mut morphemes);

                    let origin = lemma_origin(pack, &lemma)?;
                    return Ok(Some(CandidateParse {
                        score: 0.96,
                        lemma,
                        pos: PartOfSpeech::Verb,
                        gloss,
                        morphemes,
                        unimorph_tags: vec!["V".to_string(), "NFIN".to_string()],
                        notes: Some(format!("Separable verb: {pref}|{inf}")),
                        ..CandidateParse::base(Language::De, Evidence::Derived, origin)
                    }));
                }
            }
        }

        // Case B: <pref> + ge + <stem> + (t|en) (e.g. aufgemacht -> auf + ge + mach + t)
        if let Some(rest) = after_pref.strip_prefix("ge") {
            let (stem_part, suf_part) = if let Some(s) = rest.strip_suffix("en") {
                (s, "en")
            } else if let Some(s) = rest.strip_suffix('t') {
                (s, "t")
            } else {
                continue;
            };
            if stem_part.chars().count() < 2 {
                continue;
            }
            // Check base participle `ge + rest` in morph_forms to recover exact infinitive
            // (handles strong verbs too!), or reconstruct `stem + en`.
            let base_ptcp = format!("ge{rest}");
            let base_inf = if let Some(row) = pack
                .lookup_morph_forms(&base_ptcp)?
                .into_iter()
                .find(|r| r.pos == PartOfSpeech::Verb)
            {
                row.lemma.to_lowercase()
            } else {
                format!("{stem_part}en")
            };

            let mwe = pack.lookup_mwe(pref, &base_inf)?;
            let combined = format!("{pref}{base_inf}");
            let combined_stem = pack.stem_lookup(&combined);
            if mwe.is_some() || combined_stem.is_some() {
                let (lemma, gloss) = if let Some(m) = mwe {
                    (m.combined_lemma, m.gloss)
                } else if let Some(packed) = combined_stem {
                    let lid = (packed >> 8) as i64;
                    if let Some(lr) = pack.lookup_lemma_by_id(lid)? {
                        (lr.lemma, lr.gloss)
                    } else {
                        (combined.clone(), combined.clone())
                    }
                } else {
                    (combined.clone(), combined.clone())
                };
                let base_gloss =
                    lookup_stem_gloss(pack, &base_inf)?.unwrap_or_else(|| base_inf.clone());

                let mut morphemes = vec![
                    Morpheme {
                        morpheme_type: MorphemeType::Prefix,
                        surface: pref.to_string(),
                        citation: Some(pref.to_string()),
                        gloss: pref_gloss.to_string(),
                        span: None,
                        is_non_concatenative: false,
                        features: vec!["SEP".to_string()],
                    },
                    Morpheme {
                        morpheme_type: MorphemeType::Prefix,
                        surface: "ge".to_string(),
                        citation: Some("ge-".to_string()),
                        gloss: "PTCP".to_string(),
                        span: None,
                        is_non_concatenative: false,
                        features: vec!["V.PTCP".to_string()],
                    },
                    Morpheme {
                        morpheme_type: MorphemeType::Stem,
                        surface: stem_part.to_string(),
                        citation: Some(base_inf.clone()),
                        gloss: short_gloss(&base_gloss, &base_inf),
                        span: None,
                        is_non_concatenative: false,
                        features: vec!["V".to_string()],
                    },
                    Morpheme {
                        morpheme_type: MorphemeType::Suffix,
                        surface: suf_part.to_string(),
                        citation: Some(format!("-{suf_part}")),
                        gloss: "PST.PTCP".to_string(),
                        span: None,
                        is_non_concatenative: false,
                        features: vec!["V.PTCP".to_string(), "PST".to_string()],
                    },
                ];
                assign_sequential_spans(surface, &mut morphemes);

                let origin = lemma_origin(pack, &lemma)?;
                return Ok(Some(CandidateParse {
                    score: 0.96,
                    lemma,
                    pos: PartOfSpeech::Verb,
                    gloss,
                    morphemes,
                    unimorph_tags: vec!["V".to_string(), "V.PTCP".to_string(), "PST".to_string()],
                    notes: Some(format!("Separable verb: {pref}|{base_inf}")),
                    ..CandidateParse::base(Language::De, Evidence::Derived, origin)
                }));
            }
        }
    }
    Ok(None)
}

/// Pack row and datasets of a listed German lemma; empty when it is not listed.
fn lemma_origin(pack: &LoadedPack, word: &str) -> Result<Origin, MorphError> {
    let Some(packed) = pack.stem_lookup(&word.to_lowercase()) else {
        return Ok(Origin::default());
    };
    Ok(pack
        .lookup_lemma_by_id((packed >> 8) as i64)?
        .map_or_else(Origin::default, |row| row.origin()))
}

type Decomposition = (Vec<Morpheme>, Option<String>);

/// Decompose a German surface word via recursive CharSplit compound splitting
/// and/or productive derivational affix peeling.
fn decompose_german_surface(
    pack: &LoadedPack,
    surface: &str,
    allow_compound: bool,
) -> Result<Option<Decomposition>, MorphError> {
    // Try derivational peel first if it yields a multi-affix chain (e.g. Unabhängigkeit).
    let deriv_opt = peel_derivation(pack, surface, 0)?;
    // Also try recursive compound split (e.g. Arbeitsvertragsrecht, Geburtstagskuchen, Straßenverkehrsordnung).
    let comp_opt = if allow_compound {
        split_compound_recursive(pack, surface, 0, &mut HashMap::new())?
    } else {
        None
    };

    // Choose the linguistically better decomposition:
    // - Prefer compound split if it finds >= 2 lexical stems (with optional Fugenlaute + head derivation).
    // - Otherwise use derivational peel if it finds >= 2 morphemes.
    if let Some((mut comp_morphs, _comp_score)) = comp_opt {
        let stem_count = comp_morphs
            .iter()
            .filter(|m| m.morpheme_type == MorphemeType::Stem)
            .count();
        if stem_count >= 2 {
            // Also try derivational peel on the right-most head stem (e.g. ordnung -> ordn + ung).
            if let Some(last) = comp_morphs.last() {
                if last.morpheme_type == MorphemeType::Stem && last.surface.chars().count() >= 5 {
                    let head_surf = last.surface.clone();
                    if let Some(head_deriv) = peel_derivation_suffixes_only(pack, &head_surf)? {
                        if head_deriv.len() > 1 {
                            comp_morphs.pop();
                            comp_morphs.extend(head_deriv);
                        }
                    }
                }
            }
            restore_initial_case(surface, &mut comp_morphs);
            assign_sequential_spans(surface, &mut comp_morphs);
            let parts_desc: Vec<String> = comp_morphs
                .iter()
                .map(|m| {
                    if m.morpheme_type == MorphemeType::LinkingElement {
                        format!("-{}-", m.surface)
                    } else {
                        m.surface.clone()
                    }
                })
                .collect();
            let note = Some(format!("Recursive compound ({})", parts_desc.join(" + ")));
            return Ok(Some((comp_morphs, note)));
        }
    }

    if let Some(mut deriv_morphs) = deriv_opt {
        if deriv_morphs.len() >= 2 {
            restore_initial_case(surface, &mut deriv_morphs);
            assign_sequential_spans(surface, &mut deriv_morphs);
            return Ok(Some((
                deriv_morphs,
                Some("Derivational decomposition".to_string()),
            )));
        }
    }

    Ok(None)
}

fn analyze_oov_compound_or_derivation(
    pack: &LoadedPack,
    surface: &str,
    context_case: Option<&'static str>,
) -> Result<Option<CandidateParse>, MorphError> {
    let Some((morphemes, note)) = decompose_german_surface(pack, surface, true)? else {
        return Ok(None);
    };

    // Determine POS, gender, gloss, and UniMorph tags from the right-most head morpheme.
    let mut pos = if surface.chars().next().is_some_and(|c| c.is_uppercase()) {
        PartOfSpeech::Noun
    } else {
        PartOfSpeech::Unknown
    };
    let mut gender: Option<String> = None;

    // Inspect head stem or derivational suffix for POS & gender.
    if let Some(last) = morphemes.last() {
        if last.morpheme_type == MorphemeType::Suffix {
            if let Some(ds) = DERIVATIONAL_SUFFIXES
                .iter()
                .find(|d| d.suffix == last.surface.to_lowercase())
            {
                pos = ds.pos;
                gender = ds.gender.map(str::to_string);
            }
        } else if last.morpheme_type == MorphemeType::Stem {
            let head_low = last.surface.to_lowercase();
            let head_cap = capitalize_first(&head_low);
            let head_forms = pack.lookup_morph_forms(&head_cap)?;
            if let Some(hf) = head_forms.first() {
                pos = hf.pos;
                for tag in hf.unimorph_tags.split(';') {
                    if matches!(tag, "MASC" | "FEM" | "NEUT") {
                        gender = Some(tag.to_string());
                        break;
                    }
                }
            } else if let Some(packed) = pack.stem_lookup(&head_low) {
                pos = PartOfSpeech::from_pos_code((packed & 0xFF) as u8);
            }
        }
    }

    let mut unimorph_tags = Vec::new();
    match pos {
        PartOfSpeech::Noun => {
            unimorph_tags.push("N".to_string());
            if let Some(g) = gender {
                unimorph_tags.push(g);
            }
            unimorph_tags.push("SG".to_string());
            unimorph_tags.push(context_case.unwrap_or("NOM").to_string());
        }
        PartOfSpeech::Verb => {
            unimorph_tags.push("V".to_string());
        }
        PartOfSpeech::Adj => {
            unimorph_tags.push("ADJ".to_string());
        }
        _ => {}
    }

    // No dataset defines this word, so the gloss says only what its parts mean.
    let mut part_glosses = Vec::new();
    let mut origin = Origin::default();
    for stem in morphemes
        .iter()
        .filter(|m| m.morpheme_type == MorphemeType::Stem)
    {
        part_glosses.push(stem.gloss.as_str());
        let word = stem.citation.as_deref().unwrap_or(&stem.surface);
        origin.source_mask |= lemma_origin(pack, word)?.source_mask;
    }
    let gloss = format!("literally: {}", part_glosses.join(" + "));

    Ok(Some(CandidateParse {
        score: 0.88,
        lemma: surface.to_string(),
        pos,
        gloss,
        morphemes,
        unimorph_tags,
        notes: note,
        ..CandidateParse::base(Language::De, Evidence::Conjectured, origin)
    }))
}

#[derive(Clone)]
enum RawCompoundPart {
    Stem { surface: String, packed: u64 },
    Fuge(String),
}

/// Recursive German compound splitter using CharSplit n-gram boundary scores
/// (`charsplit.fst`) + `stems.fst` lexical validation (`SPEC.md §4.1`).
///
/// Memoized per query; defers SQLite gloss lookups until the winning split is chosen.
fn split_compound_recursive(
    pack: &LoadedPack,
    word: &str,
    depth: usize,
    memo: &mut HashMap<String, Option<(Vec<RawCompoundPart>, f32)>>,
) -> Result<Option<(Vec<Morpheme>, f32)>, MorphError> {
    let Some((parts, score)) = split_compound_raw(pack, word, depth, memo) else {
        return Ok(None);
    };
    let mut morphemes = Vec::with_capacity(parts.len());
    for part in parts {
        match part {
            RawCompoundPart::Stem { surface, packed } => {
                let (cit, gloss) = stem_citation_and_gloss(pack, &surface, packed)?;
                morphemes.push(Morpheme {
                    morpheme_type: MorphemeType::Stem,
                    surface,
                    citation: Some(cit),
                    gloss,
                    span: None,
                    is_non_concatenative: false,
                    features: vec!["N".to_string()],
                });
            }
            RawCompoundPart::Fuge(fuge) => {
                morphemes.push(Morpheme {
                    morpheme_type: MorphemeType::LinkingElement,
                    citation: Some(format!("-{fuge}-")),
                    surface: fuge,
                    gloss: "Fugenlaut".to_string(),
                    span: None,
                    is_non_concatenative: false,
                    features: vec!["LNK".to_string()],
                });
            }
        }
    }
    Ok(Some((morphemes, score)))
}

fn split_compound_raw(
    pack: &LoadedPack,
    word: &str,
    depth: usize,
    memo: &mut HashMap<String, Option<(Vec<RawCompoundPart>, f32)>>,
) -> Option<(Vec<RawCompoundPart>, f32)> {
    let low = word.to_lowercase();
    if let Some(cached) = memo.get(&low) {
        return cached.clone();
    }
    let chars: Vec<char> = low.chars().collect();
    let n = chars.len();
    if n < 6 || depth >= 4 {
        memo.insert(low, None);
        return None;
    }

    let mut best: Option<(Vec<RawCompoundPart>, f32)> = None;

    for split_idx in 3..=(n - 3) {
        let left_str: String = chars[..split_idx].iter().collect();
        let right_full: String = chars[split_idx..].iter().collect();

        let left_packed = pack.stem_lookup(&left_str);
        let mut left_candidates: Vec<(Vec<RawCompoundPart>, f32)> = Vec::new();

        if left_str.chars().count() >= 6 && depth < 3 {
            if let Some((sub_left, sub_score)) =
                split_compound_raw(pack, &left_str, depth + 1, memo)
            {
                left_candidates.push((sub_left, sub_score + 0.45));
            }
        }

        if let Some(packed) = left_packed {
            let pos = PartOfSpeech::from_pos_code((packed & 0xFF) as u8);
            let pos_bonus = match pos {
                PartOfSpeech::Noun => 0.55,
                PartOfSpeech::Verb | PartOfSpeech::Adj => 0.45,
                _ => 0.25,
            };
            left_candidates.push((
                vec![RawCompoundPart::Stem {
                    surface: left_str.clone(),
                    packed,
                }],
                pos_bonus,
            ));
        }

        if left_candidates.is_empty() {
            continue;
        }

        for &fuge in FUGENLAUTE {
            let Some(right_str) = right_full.strip_prefix(fuge) else {
                continue;
            };
            if right_str.chars().count() < 3 {
                continue;
            }

            // `-schaft`, `-heit` are suffixes there, not the nouns `Schaft`, `Heit`.
            let is_suffix = DERIVATIONAL_SUFFIXES.iter().any(|d| d.suffix == right_str);
            let right_packed = pack.stem_lookup(right_str).filter(|_| !is_suffix);
            let mut right_candidates: Vec<(Vec<RawCompoundPart>, f32)> = Vec::new();

            if right_str.chars().count() >= 6 && depth < 3 {
                if let Some((sub_right, sub_score)) =
                    split_compound_raw(pack, right_str, depth + 1, memo)
                {
                    right_candidates.push((sub_right, sub_score + 0.45));
                }
            }

            if let Some(rpacked) = right_packed {
                let rpos = PartOfSpeech::from_pos_code((rpacked & 0xFF) as u8);
                let rpos_bonus = match rpos {
                    PartOfSpeech::Noun => 0.45,
                    PartOfSpeech::Verb | PartOfSpeech::Adj => 0.38,
                    _ => 0.20,
                };
                right_candidates.push((
                    vec![RawCompoundPart::Stem {
                        surface: right_str.to_string(),
                        packed: rpacked,
                    }],
                    rpos_bonus,
                ));
            }

            if right_candidates.is_empty() {
                continue;
            }

            let cs_score = charsplit_boundary_score(pack, &low, split_idx + fuge.chars().count());
            let fuge_adj = match fuge {
                "" => 0.02,
                "s" | "n" => 0.12,
                "es" | "en" | "er" => 0.06,
                _ => -0.02,
            };

            for (left_parts, left_bonus) in &left_candidates {
                for (right_parts, right_bonus) in &right_candidates {
                    let total_score = cs_score + left_bonus + right_bonus + fuge_adj;
                    let replace = match &best {
                        None => true,
                        Some((_, best_score)) => total_score > *best_score,
                    };
                    if replace {
                        let mut combined = left_parts.clone();
                        if !fuge.is_empty() {
                            combined.push(RawCompoundPart::Fuge(fuge.to_string()));
                        }
                        combined.extend(right_parts.iter().cloned());
                        best = Some((combined, total_score));
                    }
                }
            }
        }
    }

    // First parts often drop a final -e (Sprache -> Sprach-, Schule -> Schul-).
    // Tried last: read freely, these short forms cut unrelated words apart.
    if best.is_none() && depth == 0 {
        best = split_after_dropped_e(pack, &chars);
    }

    let result = match best {
        Some((parts, score)) if score >= 0.40 => Some((parts, score)),
        _ => None,
    };
    memo.insert(low, result.clone());
    result
}

fn split_after_dropped_e(pack: &LoadedPack, chars: &[char]) -> Option<(Vec<RawCompoundPart>, f32)> {
    let noun = |word: &str| {
        pack.stem_lookup(word)
            .filter(|p| PartOfSpeech::from_pos_code((p & 0xFF) as u8) == PartOfSpeech::Noun)
    };
    let low: String = chars.iter().collect();
    (4..=chars.len().saturating_sub(4))
        .filter_map(|split| {
            let left: String = chars[..split].iter().collect();
            let right: String = chars[split..].iter().collect();
            if DERIVATIONAL_SUFFIXES.iter().any(|d| d.suffix == right) {
                return None;
            }
            let first = noun(&format!("{left}e"))?;
            let head = noun(&right)?;
            let score = charsplit_boundary_score(pack, &low, split) + 0.95;
            let parts = vec![
                RawCompoundPart::Stem {
                    surface: left,
                    packed: first,
                },
                RawCompoundPart::Stem {
                    surface: right,
                    packed: head,
                },
            ];
            Some((parts, score))
        })
        .max_by(|a, b| a.1.total_cmp(&b.1))
}

/// Compute CharSplit boundary score at character index `split_char_idx` of lowercased `word`.
fn charsplit_boundary_score(pack: &LoadedPack, low_word: &str, split_char_idx: usize) -> f32 {
    let chars: Vec<char> = low_word.chars().collect();
    let n = chars.len();
    if split_char_idx < 3 || split_char_idx + 3 > n {
        return 0.0;
    }

    let mut p_sum = 0.0f32;
    let mut p_cnt = 0u32;
    let mut s_sum = 0.0f32;
    let mut s_cnt = 0u32;
    let mut i_sum = 0.0f32;
    let mut i_cnt = 0u32;

    for ngram_len in 3..=6 {
        if split_char_idx + ngram_len <= n {
            let ng: String = chars[split_char_idx..split_char_idx + ngram_len]
                .iter()
                .collect();
            let key = format!("P:{ng}");
            if let Some(v) = pack.charsplit_score(&key) {
                p_sum += v as f32 / 1_000_000.0;
                p_cnt += 1;
            }
        }
        if split_char_idx >= ngram_len {
            let ng: String = chars[split_char_idx - ngram_len..split_char_idx]
                .iter()
                .collect();
            let key = format!("S:{ng}");
            if let Some(v) = pack.charsplit_score(&key) {
                s_sum += v as f32 / 1_000_000.0;
                s_cnt += 1;
            }
        }
        // Infix n-grams strictly straddling the boundary
        let start_min = split_char_idx.saturating_sub(ngram_len - 1);
        let start_max = (split_char_idx - 1).min(n.saturating_sub(ngram_len));
        for st in start_min..=start_max {
            if st < split_char_idx && st + ngram_len > split_char_idx {
                let ng: String = chars[st..st + ngram_len].iter().collect();
                let key = format!("I:{ng}");
                if let Some(v) = pack.charsplit_score(&key) {
                    i_sum += v as f32 / 1_000_000.0;
                    i_cnt += 1;
                }
            }
        }
    }

    let p_avg = if p_cnt > 0 { p_sum / p_cnt as f32 } else { 0.0 };
    let s_avg = if s_cnt > 0 { s_sum / s_cnt as f32 } else { 0.0 };
    let i_avg = if i_cnt > 0 { i_sum / i_cnt as f32 } else { 0.0 };
    p_avg + s_avg - i_avg
}

/// Iteratively peel productive German derivational prefixes and suffixes validated in `stems.fst`.
fn peel_derivation(
    pack: &LoadedPack,
    surface: &str,
    depth: usize,
) -> Result<Option<Vec<Morpheme>>, MorphError> {
    if depth >= 5 {
        return Ok(None);
    }
    let low = surface.to_lowercase();
    if low.chars().count() < 5 {
        return Ok(None);
    }

    // 1. Try stripping a productive suffix first (right-to-left derivation layer).
    for ds in DERIVATIONAL_SUFFIXES {
        if let Some(base) = low.strip_suffix(ds.suffix) {
            if base.chars().count() < 3 {
                continue;
            }
            // Check if `base` is directly in stems.fst, or `base + "en"` (verb stem like ordn->ordnen),
            // or `base + "e"`, or recursively peelable.
            let base_valid = is_valid_german_base(pack, base);
            if let Some(mut inner) = peel_derivation(pack, base, depth + 1)? {
                inner.push(Morpheme {
                    morpheme_type: MorphemeType::Suffix,
                    surface: ds.suffix.to_string(),
                    citation: Some(format!("-{}", ds.suffix)),
                    gloss: ds.gloss.to_string(),
                    span: None,
                    is_non_concatenative: false,
                    features: vec![ds.feature.to_string()],
                });
                return Ok(Some(inner));
            }
            if let Some(packed) = base_valid {
                let (cit, gloss) = stem_citation_and_gloss(pack, base, packed)?;
                return Ok(Some(vec![
                    Morpheme {
                        morpheme_type: MorphemeType::Stem,
                        surface: base.to_string(),
                        citation: Some(cit),
                        gloss,
                        span: None,
                        is_non_concatenative: false,
                        features: Vec::new(),
                    },
                    Morpheme {
                        morpheme_type: MorphemeType::Suffix,
                        surface: ds.suffix.to_string(),
                        citation: Some(format!("-{}", ds.suffix)),
                        gloss: ds.gloss.to_string(),
                        span: None,
                        is_non_concatenative: false,
                        features: vec![ds.feature.to_string()],
                    },
                ]));
            }
        }
    }

    // 2. Try stripping a productive prefix.
    for &(pref, pref_gloss) in DERIVATIONAL_PREFIXES {
        if let Some(rest) = low.strip_prefix(pref) {
            if rest.chars().count() < 3 {
                continue;
            }
            if let Some(mut inner) = peel_derivation(pack, rest, depth + 1)? {
                let mut out = vec![Morpheme {
                    morpheme_type: MorphemeType::Prefix,
                    surface: pref.to_string(),
                    citation: Some(format!("{pref}-")),
                    gloss: pref_gloss.to_string(),
                    span: None,
                    is_non_concatenative: false,
                    features: Vec::new(),
                }];
                out.append(&mut inner);
                return Ok(Some(out));
            }
            if let Some(packed) = is_valid_german_base(pack, rest) {
                let (cit, gloss) = stem_citation_and_gloss(pack, rest, packed)?;
                return Ok(Some(vec![
                    Morpheme {
                        morpheme_type: MorphemeType::Prefix,
                        surface: pref.to_string(),
                        citation: Some(format!("{pref}-")),
                        gloss: pref_gloss.to_string(),
                        span: None,
                        is_non_concatenative: false,
                        features: Vec::new(),
                    },
                    Morpheme {
                        morpheme_type: MorphemeType::Stem,
                        surface: rest.to_string(),
                        citation: Some(cit),
                        gloss,
                        span: None,
                        is_non_concatenative: false,
                        features: Vec::new(),
                    },
                ]));
            }
        }
    }

    Ok(None)
}

/// Suffix-only derivational peel for compound heads (e.g. `ordnung` -> `ordn` + `ung`).
fn peel_derivation_suffixes_only(
    pack: &LoadedPack,
    head: &str,
) -> Result<Option<Vec<Morpheme>>, MorphError> {
    let low = head.to_lowercase();
    for ds in DERIVATIONAL_SUFFIXES {
        if let Some(base) = low.strip_suffix(ds.suffix) {
            if base.chars().count() < 3 {
                continue;
            }
            if let Some(packed) = is_valid_german_base(pack, base) {
                let (cit, gloss) = stem_citation_and_gloss(pack, base, packed)?;
                return Ok(Some(vec![
                    Morpheme {
                        morpheme_type: MorphemeType::Stem,
                        surface: base.to_string(),
                        citation: Some(cit),
                        gloss,
                        span: None,
                        is_non_concatenative: false,
                        features: Vec::new(),
                    },
                    Morpheme {
                        morpheme_type: MorphemeType::Suffix,
                        surface: ds.suffix.to_string(),
                        citation: Some(format!("-{}", ds.suffix)),
                        gloss: ds.gloss.to_string(),
                        span: None,
                        is_non_concatenative: false,
                        features: vec![ds.feature.to_string()],
                    },
                ]));
            }
        }
    }
    Ok(None)
}

fn is_valid_german_base(pack: &LoadedPack, base: &str) -> Option<u64> {
    if let Some(v) = pack.stem_lookup(base) {
        return Some(v);
    }
    let with_en = format!("{base}en");
    if let Some(v) = pack.stem_lookup(&with_en) {
        return Some(v);
    }
    let with_n = format!("{base}n");
    if let Some(v) = pack.stem_lookup(&with_n) {
        return Some(v);
    }
    let with_e = format!("{base}e");
    if let Some(v) = pack.stem_lookup(&with_e) {
        return Some(v);
    }
    None
}

fn stem_citation_and_gloss(
    pack: &LoadedPack,
    stem_str: &str,
    packed: u64,
) -> Result<(String, String), MorphError> {
    let lid = (packed >> 8) as i64;
    if let Some(row) = pack.lookup_lemma_by_id(lid)? {
        Ok((row.lemma.clone(), short_gloss(&row.gloss, &row.lemma)))
    } else {
        Ok((stem_str.to_string(), stem_str.to_string()))
    }
}

fn lookup_stem_gloss(pack: &LoadedPack, stem_str: &str) -> Result<Option<String>, MorphError> {
    if let Some(packed) = pack.stem_lookup(&stem_str.to_lowercase()) {
        let lid = (packed >> 8) as i64;
        if let Some(row) = pack.lookup_lemma_by_id(lid)? {
            return Ok(Some(row.gloss));
        }
    }
    Ok(None)
}

/// Infer German noun case from immediately preceding determiners in context.
fn infer_german_case_from_context(surface: &str, context: Option<&str>) -> Option<&'static str> {
    let ctx = context?;
    let tokens: Vec<String> = ctx
        .split_whitespace()
        .map(|t| t.trim_matches(|c: char| !c.is_alphabetic()).to_lowercase())
        .filter(|t| !t.is_empty())
        .collect();
    let target_low = surface.to_lowercase();
    let pos = tokens.iter().position(|t| t == &target_low)?;
    if pos == 0 {
        return Some("NOM");
    }

    // Look back up to 2 tokens (to skip an intervening adjective like "einen großen Geburtstagskuchen").
    let window_start = pos.saturating_sub(2);
    let prev_slice = &tokens[window_start..pos];

    let acc_dets: HashSet<&str> = [
        "einen", "den", "diesen", "jeden", "keinen", "meinen", "deinen", "seinen", "ihren",
        "unseren", "euren",
    ]
    .into_iter()
    .collect();
    let dat_dets: HashSet<&str> = [
        "dem", "einem", "diesem", "jedem", "keinem", "meinem", "deinem", "seinem", "ihrem",
        "unserem", "eurem", "allen",
    ]
    .into_iter()
    .collect();
    let gen_dets: HashSet<&str> = [
        "des", "eines", "dieses", "jedes", "keines", "meines", "deines", "seines", "ihres",
        "unseres", "eures",
    ]
    .into_iter()
    .collect();
    let nom_or_acc_dets: HashSet<&str> = [
        "seine", "meine", "deine", "ihre", "unsere", "eure", "eine", "keine", "diese", "die",
        "das", "ein", "kein",
    ]
    .into_iter()
    .collect();

    for tok in prev_slice.iter().rev() {
        if acc_dets.contains(tok.as_str()) {
            return Some("ACC");
        }
        if dat_dets.contains(tok.as_str()) {
            return Some("DAT");
        }
        if gen_dets.contains(tok.as_str()) {
            return Some("GEN");
        }
        if nom_or_acc_dets.contains(tok.as_str()) {
            // Sentence-initial determiner phrase -> NOM; post-verbal object phrase -> ACC.
            return if window_start == 0 || (pos == 1) {
                Some("NOM")
            } else {
                Some("ACC")
            };
        }
    }
    None
}

fn short_gloss(gloss: &str, fallback: &str) -> String {
    let part = gloss.split([';', ',']).next().unwrap_or("").trim();
    if part.is_empty() {
        fallback.to_string()
    } else if part.chars().count() > 36 {
        part.chars().take(36).collect()
    } else {
        part.to_string()
    }
}

fn capitalize_first(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        None => String::new(),
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
    }
}

fn restore_initial_case(original: &str, morphemes: &mut [Morpheme]) {
    if original.chars().next().is_some_and(|c| c.is_uppercase()) {
        if let Some(first) = morphemes.first_mut() {
            first.surface = capitalize_first(&first.surface);
        }
    }
}

fn slice_same_char_range(s: &str, char_start: usize, char_len: usize) -> String {
    s.chars().skip(char_start).take(char_len).collect()
}

fn assign_sequential_spans(surface: &str, morphemes: &mut [Morpheme]) {
    let mut byte_cursor = 0usize;
    for m in morphemes.iter_mut() {
        let len = m.surface.len();
        if byte_cursor + len <= surface.len() {
            m.span = Some(TextSpan::from_byte_range(
                surface,
                byte_cursor,
                byte_cursor + len,
            ));
            byte_cursor += len;
        } else {
            m.span = Some(TextSpan::from_byte_range(
                surface,
                byte_cursor.min(surface.len()),
                surface.len(),
            ));
        }
    }
}
