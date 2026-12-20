//! English (`en`) morphological analyzer (`SPEC.md §4.1`).
//!
//! Combines:
//! 1. Direct inflection & irregular lookup (`surface.fst` -> `morph_forms`)
//! 2. Multi-affix derivational & inflectional peel validated against `stems.fst`
//!    with orthographic restoration (silent-e, y<->i, consonant doubling, -ab+ly).

use crate::pack::{LemmaRow, LoadedPack, MorphFormRow, RawMorphemeJson};
use crate::schema::{
    CandidateParse, Language, MorphError, Morpheme, MorphemeType, PartOfSpeech, TextSpan,
};

const EN_PREFIXES: &[(&str, &str)] = &[
    ("counter", "opposite"),
    ("under", "under"),
    ("super", "above"),
    ("inter", "between"),
    ("trans", "across"),
    ("micro", "small"),
    ("macro", "large"),
    ("multi", "many"),
    ("hyper", "over"),
    ("ultra", "beyond"),
    ("over", "over"),
    ("anti", "against"),
    ("non", "not"),
    ("dis", "reversal"),
    ("mis", "wrongly"),
    ("pre", "before"),
    ("pro", "forward"),
    ("sub", "under"),
    ("out", "out"),
    ("re", "again"),
    ("un", "not"),
    ("in", "not/in"),
    ("im", "not/in"),
    ("il", "not"),
    ("ir", "not"),
    ("de", "reverse"),
    ("co", "together"),
];

#[derive(Clone, Copy)]
struct EnSuffix {
    suffix: &'static str,
    gloss: &'static str,
    pos: PartOfSpeech,
    feature: &'static str,
    /// Only allowed immediately before these outer suffixes (empty = allowed anywhere).
    requires_next: &'static [&'static str],
}

const EN_SUFFIXES: &[EnSuffix] = &[
    EnSuffix {
        suffix: "ation",
        gloss: "NMLZ",
        pos: PartOfSpeech::Noun,
        feature: "NMLZ",
        requires_next: &[],
    },
    EnSuffix {
        suffix: "ition",
        gloss: "NMLZ",
        pos: PartOfSpeech::Noun,
        feature: "NMLZ",
        requires_next: &[],
    },
    EnSuffix {
        suffix: "arian",
        gloss: "adherent",
        pos: PartOfSpeech::Noun,
        feature: "NMLZ",
        requires_next: &[],
    },
    EnSuffix {
        suffix: "ment",
        gloss: "NMLZ",
        pos: PartOfSpeech::Noun,
        feature: "NMLZ",
        requires_next: &[],
    },
    EnSuffix {
        suffix: "ness",
        gloss: "NMLZ",
        pos: PartOfSpeech::Noun,
        feature: "NMLZ",
        requires_next: &[],
    },
    EnSuffix {
        suffix: "ship",
        gloss: "NMLZ",
        pos: PartOfSpeech::Noun,
        feature: "NMLZ",
        requires_next: &[],
    },
    EnSuffix {
        suffix: "tion",
        gloss: "NMLZ",
        pos: PartOfSpeech::Noun,
        feature: "NMLZ",
        requires_next: &[],
    },
    EnSuffix {
        suffix: "sion",
        gloss: "NMLZ",
        pos: PartOfSpeech::Noun,
        feature: "NMLZ",
        requires_next: &[],
    },
    EnSuffix {
        suffix: "able",
        gloss: "-able",
        pos: PartOfSpeech::Adj,
        feature: "ADJ",
        requires_next: &[],
    },
    EnSuffix {
        suffix: "ible",
        gloss: "-ible",
        pos: PartOfSpeech::Adj,
        feature: "ADJ",
        requires_next: &[],
    },
    EnSuffix {
        suffix: "less",
        gloss: "without",
        pos: PartOfSpeech::Adj,
        feature: "ADJ",
        requires_next: &[],
    },
    EnSuffix {
        suffix: "ism",
        gloss: "doctrine",
        pos: PartOfSpeech::Noun,
        feature: "NMLZ",
        requires_next: &[],
    },
    EnSuffix {
        suffix: "ist",
        gloss: "person",
        pos: PartOfSpeech::Noun,
        feature: "NMLZ",
        requires_next: &[],
    },
    EnSuffix {
        suffix: "ity",
        gloss: "NMLZ",
        pos: PartOfSpeech::Noun,
        feature: "NMLZ",
        requires_next: &[],
    },
    EnSuffix {
        suffix: "ive",
        gloss: "ADJ",
        pos: PartOfSpeech::Adj,
        feature: "ADJ",
        requires_next: &[],
    },
    EnSuffix {
        suffix: "ous",
        gloss: "ADJ",
        pos: PartOfSpeech::Adj,
        feature: "ADJ",
        requires_next: &[],
    },
    EnSuffix {
        suffix: "ful",
        gloss: "full of",
        pos: PartOfSpeech::Adj,
        feature: "ADJ",
        requires_next: &[],
    },
    EnSuffix {
        suffix: "ize",
        gloss: "VBLZ",
        pos: PartOfSpeech::Verb,
        feature: "VBLZ",
        requires_next: &[],
    },
    EnSuffix {
        suffix: "ise",
        gloss: "VBLZ",
        pos: PartOfSpeech::Verb,
        feature: "VBLZ",
        requires_next: &[],
    },
    EnSuffix {
        suffix: "ify",
        gloss: "VBLZ",
        pos: PartOfSpeech::Verb,
        feature: "VBLZ",
        requires_next: &[],
    },
    EnSuffix {
        suffix: "ing",
        gloss: "NMLZ",
        pos: PartOfSpeech::Noun,
        feature: "NMLZ",
        requires_next: &[],
    },
    EnSuffix {
        suffix: "est",
        gloss: "SPRL",
        pos: PartOfSpeech::Adj,
        feature: "SPRL",
        requires_next: &[],
    },
    EnSuffix {
        suffix: "ly",
        gloss: "ADV",
        pos: PartOfSpeech::Adv,
        feature: "ADV",
        requires_next: &[],
    },
    EnSuffix {
        suffix: "al",
        gloss: "ADJ",
        pos: PartOfSpeech::Adj,
        feature: "ADJ",
        requires_next: &[],
    },
    EnSuffix {
        suffix: "ic",
        gloss: "ADJ",
        pos: PartOfSpeech::Adj,
        feature: "ADJ",
        requires_next: &[],
    },
    EnSuffix {
        suffix: "er",
        gloss: "CMPR",
        pos: PartOfSpeech::Adj,
        feature: "CMPR",
        requires_next: &[],
    },
    EnSuffix {
        suffix: "ed",
        gloss: "PST",
        pos: PartOfSpeech::Verb,
        feature: "PST",
        requires_next: &[],
    },
    // Contracted -able before -ly (e.g. un + believ + ab + ly)
    EnSuffix {
        suffix: "ab",
        gloss: "-able",
        pos: PartOfSpeech::Adj,
        feature: "ADJ",
        requires_next: &["ly"],
    },
    // Truncated -ize before -ation/-ing/-ed (e.g. re + organ + iz + ation)
    EnSuffix {
        suffix: "iz",
        gloss: "VBLZ",
        pos: PartOfSpeech::Verb,
        feature: "VBLZ",
        requires_next: &["ation", "ing", "ed", "er"],
    },
    EnSuffix {
        suffix: "es",
        gloss: "PL",
        pos: PartOfSpeech::Noun,
        feature: "PL",
        requires_next: &[],
    },
    EnSuffix {
        suffix: "s",
        gloss: "PL",
        pos: PartOfSpeech::Noun,
        feature: "PL",
        requires_next: &[],
    },
];

pub fn analyze(
    pack: &LoadedPack,
    surface: &str,
    _context: Option<&str>,
) -> Result<Vec<CandidateParse>, MorphError> {
    let low = surface.to_ascii_lowercase();
    if low.is_empty() {
        return Ok(Vec::new());
    }

    let mut parses: Vec<CandidateParse> = Vec::new();

    // 1. Direct inflection & irregular lookup (`surface.fst` -> `morph_forms`)
    let direct_rows = pack.lookup_morph_forms(&low)?;
    for row in &direct_rows {
        parses.push(parse_from_morph_row(surface, row)?);
    }

    // 2. Multi-affix derivational & inflectional peel validated against `stems.fst`
    if low.len() >= 5 {
        let peeled = peel_affixes(pack, surface, &low, &direct_rows)?;
        parses.extend(peeled);
    }

    Ok(parses)
}

fn parse_from_morph_row(surface: &str, row: &MorphFormRow) -> Result<CandidateParse, MorphError> {
    let tags: Vec<String> = row
        .unimorph_tags
        .split(';')
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect();

    let morphemes = if row.morphemes_json.is_empty() || row.morphemes_json == "[]" {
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
        let raw_list: Vec<RawMorphemeJson> =
            serde_json::from_str(&row.morphemes_json).map_err(|e| MorphError::Internal {
                message: format!("invalid English morphemes_json: {e}"),
            })?;
        materialize_morphemes(surface, &raw_list, &row.lemma)
    };

    let freq_term = ((row.log_freq + 10.0) / 10.0).clamp(0.05, 1.0);
    let score = (0.55 + 0.25 * freq_term + 0.15 * row.score_prior).clamp(0.1, 0.96);

    Ok(CandidateParse {
        rank: 0,
        language: Language::En,
        score,
        lemma: row.lemma.clone(),
        lemma_unvocalized: None,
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

struct PeeledChain {
    prefs: Vec<(&'static str, &'static str)>,
    stem_surf: String,
    sufs: Vec<EnSuffix>,
    base_lemma: LemmaRow,
}

fn peel_affixes(
    pack: &LoadedPack,
    surface: &str,
    low: &str,
    direct_rows: &[MorphFormRow],
) -> Result<Vec<CandidateParse>, MorphError> {
    // Collect candidate (prefixes, stem_slice, suffixes, base_lemma) decompositions
    let mut best_chain: Option<PeeledChain> = None;
    let mut best_affix_count = 0usize;

    // Peel suffixes recursively (up to 4 layers)
    let mut suffix_states: Vec<(String, Vec<EnSuffix>)> = vec![(low.to_string(), Vec::new())];
    let mut all_suffix_states: Vec<(String, Vec<EnSuffix>)> = Vec::new();

    for _depth in 0..4 {
        let mut next_states: Vec<(String, Vec<EnSuffix>)> = Vec::new();
        for (rem, sufs) in &suffix_states {
            let prev_suf = sufs.first().map(|s| s.suffix);
            for suf in EN_SUFFIXES {
                if !suf.requires_next.is_empty()
                    && !prev_suf.is_some_and(|ps| suf.requires_next.contains(&ps))
                {
                    continue;
                }
                if rem.len() > suf.suffix.len() + 2 && rem.ends_with(suf.suffix) {
                    let next_rem = rem[..rem.len() - suf.suffix.len()].to_string();
                    let mut next_sufs = Vec::with_capacity(sufs.len() + 1);
                    next_sufs.push(*suf);
                    next_sufs.extend_from_slice(sufs);
                    all_suffix_states.push((next_rem.clone(), next_sufs.clone()));
                    next_states.push((next_rem, next_sufs));
                }
            }
        }
        if next_states.is_empty() {
            break;
        }
        suffix_states = next_states;
    }

    // Also include 0-suffix state for prefix-only derivations
    all_suffix_states.push((low.to_string(), Vec::new()));

    for (rem_after_suf, sufs) in &all_suffix_states {
        // Peel 0..=3 prefixes from rem_after_suf
        let mut pref_queue: Vec<(String, Vec<(&'static str, &'static str)>)> =
            vec![(rem_after_suf.clone(), Vec::new())];
        let mut all_pref_states: Vec<(String, Vec<(&'static str, &'static str)>)> =
            vec![(rem_after_suf.clone(), Vec::new())];

        for _pdepth in 0..3 {
            let mut next_q = Vec::new();
            for (rem, prefs) in &pref_queue {
                for &(p, pgloss) in EN_PREFIXES {
                    if rem.len() > p.len() + 3 && rem.starts_with(p) {
                        let next_rem = rem[p.len()..].to_string();
                        let mut next_prefs = prefs.clone();
                        next_prefs.push((p, pgloss));
                        all_pref_states.push((next_rem.clone(), next_prefs.clone()));
                        next_q.push((next_rem, next_prefs));
                    }
                }
            }
            if next_q.is_empty() {
                break;
            }
            pref_queue = next_q;
        }

        for (stem_surf, prefs) in all_pref_states {
            let affix_count = prefs.len() + sufs.len();
            if affix_count == 0 || stem_surf.len() < 3 {
                continue;
            }
            if let Some(lemma_row) = lookup_restored_stem(pack, &stem_surf)? {
                // Prefer deeper valid affix chains (e.g. anti+dis+establish+ment+arian+ism)
                // and break ties by higher stem frequency.
                let is_better = match &best_chain {
                    None => true,
                    Some(prev) => {
                        affix_count > best_affix_count
                            || (affix_count == best_affix_count
                                && lemma_row.log_freq > prev.base_lemma.log_freq)
                    }
                };
                if is_better {
                    best_affix_count = affix_count;
                    best_chain = Some(PeeledChain {
                        prefs,
                        stem_surf,
                        sufs: sufs.clone(),
                        base_lemma: lemma_row,
                    });
                }
            }
        }
    }

    let Some(PeeledChain {
        prefs,
        stem_surf,
        sufs,
        base_lemma,
    }) = best_chain
    else {
        return Ok(Vec::new());
    };

    // Build morphemes with exact byte/UTF-16 spans into `surface`
    let mut morphemes: Vec<Morpheme> = Vec::with_capacity(prefs.len() + 1 + sufs.len());
    let mut cursor = 0usize;

    for (p, pgloss) in &prefs {
        let end = (cursor + p.len()).min(surface.len());
        let slice = &surface[cursor..end];
        morphemes.push(Morpheme {
            morpheme_type: MorphemeType::Prefix,
            surface: slice.to_string(),
            citation: Some((*p).to_string()),
            gloss: (*pgloss).to_string(),
            span: Some(TextSpan::from_byte_range(surface, cursor, end)),
            is_non_concatenative: false,
            features: vec!["PREF".to_string()],
        });
        cursor = end;
    }

    let stem_end = (cursor + stem_surf.len()).min(surface.len());
    let stem_slice = &surface[cursor..stem_end];
    morphemes.push(Morpheme {
        morpheme_type: MorphemeType::Stem,
        surface: stem_slice.to_string(),
        citation: Some(base_lemma.lemma.clone()),
        gloss: short_gloss(&base_lemma.gloss, &base_lemma.lemma),
        span: Some(TextSpan::from_byte_range(surface, cursor, stem_end)),
        is_non_concatenative: false,
        features: Vec::new(),
    });
    cursor = stem_end;

    for suf in &sufs {
        let end = (cursor + suf.suffix.len()).min(surface.len());
        let slice = &surface[cursor..end];
        morphemes.push(Morpheme {
            morpheme_type: MorphemeType::Suffix,
            surface: slice.to_string(),
            citation: Some(format!("-{}", suf.suffix)),
            gloss: suf.gloss.to_string(),
            span: Some(TextSpan::from_byte_range(surface, cursor, end)),
            is_non_concatenative: false,
            features: vec![suf.feature.to_string()],
        });
        cursor = end;
    }

    // Determine outer POS & UniMorph tags from direct lexicon entry or outermost suffix
    let (derived_pos, derived_tags) = infer_derived_pos_tags(direct_rows, &sufs, base_lemma.pos);

    let mut out = Vec::new();

    // Emit parse under the lexicalized lemma (from direct_rows if present), or under
    // the derived word itself when the outermost suffix is derivational (e.g. -ly, -ism, -ness).
    if let Some(primary) = direct_rows.first() {
        let primary_tags: Vec<String> = primary
            .unimorph_tags
            .split(';')
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .collect();
        let tags_to_use = if primary_tags.is_empty() {
            derived_tags.clone()
        } else {
            primary_tags
        };
        out.push(CandidateParse {
            rank: 0,
            language: Language::En,
            score: 0.94,
            lemma: primary.lemma.clone(),
            lemma_unvocalized: None,
            pos: primary.pos,
            gloss: primary.gloss.clone(),
            root: None,
            pattern: None,
            morphemes: morphemes.clone(),
            unimorph_tags: tags_to_use,
            notes: Some(format!("Derived from {}", base_lemma.lemma)),
            etymology: None,
            literary_examples: Vec::new(),
        });
    } else if sufs
        .last()
        .is_some_and(|s| !matches!(s.suffix, "s" | "es" | "ed" | "er" | "est"))
    {
        out.push(CandidateParse {
            rank: 0,
            language: Language::En,
            score: 0.91,
            lemma: low.to_string(),
            lemma_unvocalized: None,
            pos: derived_pos,
            gloss: format!(
                "{} (derived from {})",
                short_gloss(&base_lemma.gloss, &base_lemma.lemma),
                base_lemma.lemma
            ),
            root: None,
            pattern: None,
            morphemes: morphemes.clone(),
            unimorph_tags: derived_tags.clone(),
            notes: Some(format!("Productive derivation from {}", base_lemma.lemma)),
            etymology: None,
            literary_examples: Vec::new(),
        });
    }

    // Also emit parse under the base stem lemma (e.g. believe, establish, intuit)
    out.push(CandidateParse {
        rank: 0,
        language: Language::En,
        score: 0.88,
        lemma: base_lemma.lemma.clone(),
        lemma_unvocalized: None,
        pos: derived_pos,
        gloss: base_lemma.gloss.clone(),
        root: None,
        pattern: None,
        morphemes: morphemes.clone(),
        unimorph_tags: derived_tags.clone(),
        notes: Some("Multi-affix derivational analysis".to_string()),
        etymology: None,
        literary_examples: Vec::new(),
    });

    // If there is an intermediate lexicalized stem (e.g. `understand` inside `misunderstandings`,
    // or `reorganize` inside `reorganization`), emit it as a candidate lemma too!
    if prefs.len() >= 2 {
        // e.g. prefs=[mis, under], stem=stand -> intermediate "understand"
        let inner_pref_stem = format!("{}{}", prefs[prefs.len() - 1].0, stem_surf);
        if let Some(inter_lemma) = lookup_restored_stem(pack, &inner_pref_stem)? {
            out.push(CandidateParse {
                rank: 0,
                language: Language::En,
                score: 0.86,
                lemma: inter_lemma.lemma.clone(),
                lemma_unvocalized: None,
                pos: derived_pos,
                gloss: inter_lemma.gloss.clone(),
                root: None,
                pattern: None,
                morphemes: morphemes.clone(),
                unimorph_tags: derived_tags.clone(),
                notes: Some(format!("Intermediate stem {}", inter_lemma.lemma)),
                etymology: None,
                literary_examples: Vec::new(),
            });
        }
    }
    if sufs.len() >= 2 && !prefs.is_empty() {
        // e.g. prefs=[re], stem=organ, sufs=[iz, ation] -> intermediate "reorganize"
        let mut inter = String::new();
        for (p, _) in &prefs {
            inter.push_str(p);
        }
        inter.push_str(&stem_surf);
        inter.push_str(sufs[0].suffix);
        if let Some(inter_lemma) = lookup_restored_stem(pack, &inter)? {
            out.push(CandidateParse {
                rank: 0,
                language: Language::En,
                score: 0.87,
                lemma: inter_lemma.lemma.clone(),
                lemma_unvocalized: None,
                pos: derived_pos,
                gloss: inter_lemma.gloss.clone(),
                root: None,
                pattern: None,
                morphemes,
                unimorph_tags: derived_tags,
                notes: Some(format!("Intermediate stem {}", inter_lemma.lemma)),
                etymology: None,
                literary_examples: Vec::new(),
            });
        }
    }

    Ok(out)
}

fn lookup_restored_stem(pack: &LoadedPack, stem: &str) -> Result<Option<LemmaRow>, MorphError> {
    // 1. Exact stem
    if let Some(packed) = pack.stem_lookup(stem) {
        let lid = (packed >> 8) as i64;
        if let Some(row) = pack.lookup_lemma_by_id(lid)? {
            return Ok(Some(row));
        }
    }
    // 2. Silent-e restoration (believ -> believe, organiz -> organize)
    let with_e = format!("{stem}e");
    if let Some(packed) = pack.stem_lookup(&with_e) {
        let lid = (packed >> 8) as i64;
        if let Some(row) = pack.lookup_lemma_by_id(lid)? {
            return Ok(Some(row));
        }
    }
    // 3. i -> y restoration (happi -> happy)
    if let Some(prefix) = stem.strip_suffix('i') {
        let with_y = format!("{prefix}y");
        if let Some(packed) = pack.stem_lookup(&with_y) {
            let lid = (packed >> 8) as i64;
            if let Some(row) = pack.lookup_lemma_by_id(lid)? {
                return Ok(Some(row));
            }
        }
    }
    // 4. Consonant dedoubling (runn -> run)
    let bytes = stem.as_bytes();
    if bytes.len() >= 4 && bytes[bytes.len() - 1] == bytes[bytes.len() - 2] {
        let dedup = &stem[..stem.len() - 1];
        if let Some(packed) = pack.stem_lookup(dedup) {
            let lid = (packed >> 8) as i64;
            if let Some(row) = pack.lookup_lemma_by_id(lid)? {
                return Ok(Some(row));
            }
        }
    }
    Ok(None)
}

fn infer_derived_pos_tags(
    direct_rows: &[MorphFormRow],
    sufs: &[EnSuffix],
    base_pos: PartOfSpeech,
) -> (PartOfSpeech, Vec<String>) {
    if let Some(first) = direct_rows.first() {
        let tags: Vec<String> = first
            .unimorph_tags
            .split(';')
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .collect();
        if !tags.is_empty() {
            return (first.pos, tags);
        }
    }
    if let Some(outer) = sufs.last() {
        match outer.suffix {
            "s" | "es" => return (PartOfSpeech::Noun, vec!["N".into(), "PL".into()]),
            "ly" => return (PartOfSpeech::Adv, vec!["ADV".into()]),
            "ation" | "ition" | "tion" | "sion" | "ment" | "ness" | "ship" | "ism" | "ist"
            | "ity" | "arian" => {
                return (PartOfSpeech::Noun, vec!["N".into(), "SG".into()]);
            }
            "est" => return (PartOfSpeech::Adj, vec!["ADJ".into(), "SPRL".into()]),
            "er" => return (PartOfSpeech::Adj, vec!["ADJ".into(), "CMPR".into()]),
            _ => {
                let pos_tag = match outer.pos {
                    PartOfSpeech::Noun => "N",
                    PartOfSpeech::Verb => "V",
                    PartOfSpeech::Adj => "ADJ",
                    PartOfSpeech::Adv => "ADV",
                    _ => "N",
                };
                return (outer.pos, vec![pos_tag.into()]);
            }
        }
    }
    let pos_tag = match base_pos {
        PartOfSpeech::Noun => "N",
        PartOfSpeech::Verb => "V",
        PartOfSpeech::Adj => "ADJ",
        PartOfSpeech::Adv => "ADV",
        _ => "N",
    };
    (base_pos, vec![pos_tag.into()])
}

fn materialize_morphemes(surface: &str, raw: &[RawMorphemeJson], lemma: &str) -> Vec<Morpheme> {
    let mut out = Vec::with_capacity(raw.len());
    let mut cursor = 0usize;
    let low_surface = surface.to_ascii_lowercase();

    for item in raw {
        let mtype = MorphemeType::parse_str(&item.mtype);
        let item_low = item.surface.to_ascii_lowercase();
        let (span, actual_surf) = if let Some(rel) = low_surface[cursor..].find(&item_low) {
            let start = cursor + rel;
            let end = (start + item.surface.len()).min(surface.len());
            cursor = end;
            (
                Some(TextSpan::from_byte_range(surface, start, end)),
                surface[start..end].to_string(),
            )
        } else {
            (None, item.surface.clone())
        };

        let citation = item.citation.clone().or_else(|| {
            if mtype == MorphemeType::Stem {
                Some(lemma.to_string())
            } else {
                None
            }
        });

        out.push(Morpheme {
            morpheme_type: mtype,
            surface: actual_surf,
            citation,
            gloss: item.gloss.clone(),
            span,
            is_non_concatenative: false,
            features: Vec::new(),
        });
    }
    out
}

fn short_gloss(gloss: &str, fallback: &str) -> String {
    let s = gloss.split([',', ';']).next().unwrap_or("").trim();
    if s.is_empty() {
        fallback.to_string()
    } else {
        s.chars().take(32).collect()
    }
}
