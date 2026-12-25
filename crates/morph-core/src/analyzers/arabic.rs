//! Arabic (`ar`) 3-part morphological analyzer (`SPEC.md §4.2`).
//!
//! Implements the CAMeL Morph / Buckwalter 3-part architecture:
//! 1. Enumerate valid prefix/proclitic strings `P` via in-memory prefix map
//! 2. Enumerate valid suffix/enclitic strings `S` via in-memory suffix map
//! 3. Look up remaining stem `M` in `stems.fst` -> `arabic_stems` (with `ة <-> ت` alternation)
//! 4. Verify `(P.cat, M.cat) ∈ AB`, `(M.cat, S.cat) ∈ BC`, `(P.cat, S.cat) ∈ AC` in O(1) bitsets
//! 5. Emit non-concatenative `Root` + `Pattern` chips and retain ambiguous parses ranked by score

use unicode_normalization::UnicodeNormalization;

use crate::normalize::{normalize_arabic, strip_arabic_diacritics};
use crate::pack::{ArabicAffixRow, ArabicStemRow, LoadedPack};
use crate::schema::{
    CandidateParse, Evidence, Language, MorphError, Morpheme, MorphemeType, PartOfSpeech, TextSpan,
};
use crate::vowels::is_sun_letter;

pub fn analyze(
    pack: &LoadedPack,
    surface: &str,
    _context: Option<&str>,
) -> Result<Vec<CandidateParse>, MorphError> {
    let tables = match &pack.arabic_tables {
        Some(t) => t,
        None => return Ok(Vec::new()),
    };

    let unvoc_exact = strip_arabic_diacritics(surface);
    let norm = normalize_arabic(&unvoc_exact);
    if norm.is_empty() {
        return Ok(Vec::new());
    }

    let char_offsets: Vec<usize> = norm
        .char_indices()
        .map(|(idx, _)| idx)
        .chain(std::iter::once(norm.len()))
        .collect();
    let n_chars = char_offsets.len() - 1;

    let ends_in_ta_marbuta = norm.ends_with('ة');

    let max_p = tables.max_prefix_chars.min(n_chars.saturating_sub(1));
    let mut parses: Vec<CandidateParse> = Vec::new();

    for p_chars in 0..=max_p {
        let p_end_byte = char_offsets[p_chars];
        let prefix_str = &norm[..p_end_byte];
        let Some(prefix_rows) = tables.prefixes.get(prefix_str) else {
            continue;
        };

        let remaining_chars = n_chars - p_chars;
        let max_s = tables
            .max_suffix_chars
            .min(remaining_chars.saturating_sub(1));

        for s_chars in 0..=max_s {
            let s_start_char = n_chars - s_chars;
            let s_start_byte = char_offsets[s_start_char];
            let suffix_str = &norm[s_start_byte..];
            // CAMeL keys fold `ة` to `ه`; the vocalized columns keep the real letter.
            let suffix_key = suffix_str.replace('ة', "ه");
            let Some(suffix_rows) = tables.suffixes.get(suffix_key.as_str()) else {
                continue;
            };

            let stem_str = &norm[p_end_byte..s_start_byte];
            if stem_str.is_empty() {
                continue;
            }

            let wanted = |cat_id: usize| {
                prefix_rows
                    .iter()
                    .any(|p| tables.compat_ab.is_compatible(p.cat_id, cat_id))
                    && suffix_rows
                        .iter()
                        .any(|s| tables.compat_bc.is_compatible(cat_id, s.cat_id))
            };

            // Query stems.fst -> arabic_stems, including `ت -> ة` alternation before suffixes.
            let mut stem_rows = pack.lookup_arabic_stems(&stem_str.replace('ة', "ه"), wanted)?;
            if s_chars > 0 && stem_str.ends_with('ت') {
                let mut alt = stem_str[..stem_str.len() - 'ت'.len_utf8()].to_string();
                alt.push('ة');
                stem_rows.extend(pack.lookup_arabic_stems(&alt, wanted)?);
            }
            if stem_rows.is_empty() {
                continue;
            }

            let stem_span = TextSpan::from_byte_range(&norm, p_end_byte, s_start_byte);

            for stem in &stem_rows {
                for pref in prefix_rows {
                    if !tables.compat_ab.is_compatible(pref.cat_id, stem.cat_id) {
                        continue;
                    }
                    for suff in suffix_rows {
                        if !tables.compat_bc.is_compatible(stem.cat_id, suff.cat_id) {
                            continue;
                        }
                        // A typed `ة` cannot be the pronoun `ه`. A typed `ه` stays open to
                        // both, because the dots are often left out.
                        let ending = if s_chars == 0 {
                            &stem.vocalized
                        } else {
                            &suff.vocalized
                        };
                        if ends_in_ta_marbuta && !ending.contains('ة') {
                            continue;
                        }
                        if !tables.compat_ac.is_compatible(pref.cat_id, suff.cat_id) {
                            continue;
                        }

                        let parse = build_arabic_parse(
                            &norm,
                            &unvoc_exact,
                            p_end_byte,
                            s_start_byte,
                            stem_span,
                            pref,
                            stem,
                            suff,
                        );
                        parses.push(parse);
                    }
                }
            }
        }
    }

    if parses.is_empty() && n_chars >= 6 {
        parses.extend(analyze_classical_stacked(pack, &norm)?);
    }
    if parses.is_empty() && n_chars >= 4 && norm.ends_with('ش') {
        parses.extend(analyze_colloquial_neg_sh(pack, &norm)?);
    }

    Ok(parses)
}

/// Fallback for colloquial Arabic (Egyptian/Levantine/Maghrebi) negation enclitic `-ش`
/// (e.g. `تستصعبهاش` -> `تستصعبها` + `-ش`, `مبنحبهاش` -> `نحبها` + `-ش`).
fn analyze_colloquial_neg_sh(
    pack: &LoadedPack,
    norm: &str,
) -> Result<Vec<CandidateParse>, MorphError> {
    let sh_len = 'ش'.len_utf8();
    let without_sh = &norm[..norm.len() - sh_len];
    let mut inner = analyze(pack, without_sh, None)?;
    if inner.is_empty() {
        return Ok(Vec::new());
    }
    let sh_span = TextSpan::from_byte_range(norm, norm.len() - sh_len, norm.len());
    for parse in &mut inner {
        parse.morphemes.push(Morpheme {
            morpheme_type: MorphemeType::Enclitic,
            surface: "ش".to_string(),
            citation: Some("ـش".to_string()),
            gloss: "not (neg., colloquial)".to_string(),
            span: Some(sh_span),
            is_non_concatenative: false,
            features: vec!["NEG".to_string()],
        });
        if !parse.unimorph_tags.iter().any(|t| t == "NEG") {
            parse.unimorph_tags.push("NEG".to_string());
        }
        parse.score *= 0.85;
        parse.evidence = Evidence::Conjectured;
        // The dialectal ending is not part of the vocalization we computed.
        parse.vocalized = None;
        parse.notes = Some(match parse.notes.take() {
            Some(existing) => format!("{existing}; colloquial negation -ش"),
            None => "Colloquial Arabic negation enclitic -ش".to_string(),
        });
    }
    Ok(inner)
}

/// Fallback for Classical/Qur'anic Arabic verbs with stacked interrogative proclitics
/// (`أَفَـ` / `أَوَ`) and doubly-transitive object enclitic chains (`ـنَاكُمُوهَا`, `ـتُمُوهُ`, etc.).
///
/// Runs only when standard 3-part CAMeL MSA lookup returns no parses.
fn analyze_classical_stacked(
    pack: &LoadedPack,
    norm: &str,
) -> Result<Vec<CandidateParse>, MorphError> {
    let mut results = Vec::new();
    let mut body = norm;
    let mut leading_clitics: Vec<(&str, &str, &str)> = Vec::new();
    let lead_bytes: usize;

    // Optional leading interrogative `أَ` (`ا` normalized) before conjunction `ف` or `و`.
    if body.starts_with("اف") || body.starts_with("او") {
        let conj_str = if body.starts_with("اف") { "ف" } else { "و" };
        let conj_cit = if conj_str == "ف" { "فَ" } else { "وَ" };
        let conj_gloss = if conj_str == "ف" { "then/so" } else { "and" };
        leading_clitics.push(("ا", "أَ", "is/did (interrog.)"));
        leading_clitics.push((conj_str, conj_cit, conj_gloss));
        lead_bytes = "اف".len();
        body = &body[lead_bytes..];
    } else {
        return Ok(results);
    }

    // Optional trailing 2nd-object enclitic.
    let second_objs: &[(&str, &str, &str)] = &[
        ("هما", "هُمَا", "them (2nd obj, dual)"),
        ("هن", "هُنَّ", "them (2nd obj, f.pl)"),
        ("هم", "هُم", "them (2nd obj, m.pl)"),
        ("ها", "هَا", "it/her (2nd obj, 3fs)"),
        ("ه", "هُ", "it/him (2nd obj, 3ms)"),
    ];
    let mut trailing_clitics: Vec<(&str, &str, &str)> = Vec::new();
    let mut stem_end_in_body = body.len();

    for &(surf, cit, gloss) in second_objs {
        if let Some(stripped) = body.strip_suffix(surf) {
            trailing_clitics.push((surf, cit, gloss));
            stem_end_in_body = stripped.len();
            body = stripped;
            break;
        }
    }
    if trailing_clitics.is_empty() {
        return Ok(results);
    }

    // Optional Classical epenthetic `و` after plural object `كم` / subject `تم`.
    let first_objs: &[(&str, &str, &str)] = &[
        ("كمو", "كُمُو", "you (1st obj, m.pl)"),
        ("كم", "كُم", "you (1st obj, m.pl)"),
        ("تكم", "تُكُم", "I...you"),
        ("تمو", "تُمُو", "you (subj, m.pl)"),
        ("نا", "نَا", "us (1st obj, 1pl)"),
    ];
    for &(surf, cit, gloss) in first_objs {
        if let Some(stripped) = body.strip_suffix(surf) {
            trailing_clitics.insert(0, (surf, cit, gloss));
            stem_end_in_body = stripped.len();
            body = stripped;
            break;
        }
    }

    // Optional subject suffix `نَا` before 1st object (e.g. `استسقي + نا + كمو + ها`).
    if let Some(stripped) = body.strip_suffix("نا") {
        if stripped.chars().count() >= 3 {
            trailing_clitics.insert(0, ("نا", "نَا", "we (subj, 1pl)"));
            stem_end_in_body = stripped.len();
            body = stripped;
        }
    }

    let stems = pack.lookup_arabic_stems(body, |_| true)?;
    if stems.is_empty() {
        return Ok(results);
    }

    let stem_byte_end = lead_bytes + stem_end_in_body;
    let stem_span = TextSpan::from_byte_range(norm, lead_bytes, stem_byte_end);

    for stem in stems.iter().take(2) {
        let mut morphemes = Vec::new();
        let mut cursor = 0usize;
        for &(surf, cit, gloss) in &leading_clitics {
            let end = cursor + surf.len();
            morphemes.push(Morpheme {
                morpheme_type: MorphemeType::Proclitic,
                surface: surf.to_string(),
                citation: Some(cit.to_string()),
                gloss: gloss.to_string(),
                span: Some(TextSpan::from_byte_range(norm, cursor, end)),
                is_non_concatenative: false,
                features: vec!["CLIT".to_string()],
            });
            cursor = end;
        }

        if let Some(root) = &stem.root {
            morphemes.push(Morpheme {
                morpheme_type: MorphemeType::Root,
                surface: root.clone(),
                citation: Some(root.clone()),
                gloss: stem.gloss.clone(),
                span: Some(stem_span),
                is_non_concatenative: true,
                features: Vec::new(),
            });
        }
        if let Some(pat) = stem.stem_pattern.as_ref().or(stem.lemma_pattern.as_ref()) {
            morphemes.push(Morpheme {
                morpheme_type: MorphemeType::Pattern,
                surface: pat.clone(),
                citation: Some(pat.clone()),
                gloss: "pattern".to_string(),
                span: Some(stem_span),
                is_non_concatenative: true,
                features: Vec::new(),
            });
        } else {
            morphemes.push(Morpheme {
                morpheme_type: MorphemeType::Stem,
                surface: body.to_string(),
                citation: Some(stem.vocalized.clone()),
                gloss: stem.gloss.clone(),
                span: Some(stem_span),
                is_non_concatenative: false,
                features: Vec::new(),
            });
        }

        let mut tail = stem_byte_end;
        for &(surf, cit, gloss) in &trailing_clitics {
            let end = tail + surf.len();
            morphemes.push(Morpheme {
                morpheme_type: MorphemeType::Enclitic,
                surface: surf.to_string(),
                citation: Some(cit.to_string()),
                gloss: gloss.to_string(),
                span: Some(TextSpan::from_byte_range(norm, tail, end)),
                is_non_concatenative: false,
                features: vec!["CLIT".to_string()],
            });
            tail = end;
        }

        let (clean_lemma, clean_lemma_unvoc) = clean_camel_lemma(&stem.lemma, stem.pos);
        results.push(CandidateParse {
            score: 0.72,
            lemma: clean_lemma,
            lemma_unvocalized: Some(clean_lemma_unvoc),
            pos: stem.pos,
            gloss: stem.gloss.clone(),
            root: stem.root.clone(),
            pattern: stem
                .stem_pattern
                .clone()
                .or_else(|| stem.lemma_pattern.clone()),
            morphemes,
            unimorph_tags: vec![
                "V".to_string(),
                "PST".to_string(),
                "1".to_string(),
                "PL".to_string(),
            ],
            notes: Some(
                "Classical Arabic stacked proclitics + double-object enclitics".to_string(),
            ),
            ..CandidateParse::base(Language::Ar, Evidence::Conjectured, stem.origin())
        });
    }

    Ok(results)
}

#[allow(clippy::too_many_arguments)]
fn build_arabic_parse(
    norm: &str,
    unvoc_exact: &str,
    p_end_byte: usize,
    s_start_byte: usize,
    stem_span: TextSpan,
    pref: &ArabicAffixRow,
    stem: &ArabicStemRow,
    suff: &ArabicAffixRow,
) -> CandidateParse {
    let mut morphemes: Vec<Morpheme> =
        Vec::with_capacity(pref.morphemes.len() + suff.morphemes.len() + 2);

    // 1. Prefix / Proclitic morphemes (skipping CAMeL "(null)" placeholders).
    let is_lil_assimilation = pref.surface_norm == "لل"
        && pref.morphemes.len() == 2
        && pref.morphemes[0].surface == "ل"
        && pref.morphemes[1].surface == "ال";
    let mut p_cursor = 0usize;
    for (idx, pm) in pref.morphemes.iter().enumerate() {
        if pm.surface == "(null)" || pm.surface.is_empty() {
            continue;
        }
        let m_surf = if is_lil_assimilation && idx == 1 {
            // Orthographic reduction of li- + al- -> lil- in Arabic (`SPEC.md §4.2`).
            "ل".to_string()
        } else {
            normalize_affix_display(&pm.surface)
        };
        let span_end = (p_cursor + m_surf.len()).min(p_end_byte);
        let span = TextSpan::from_byte_range(norm, p_cursor, span_end);
        p_cursor = span_end;
        morphemes.push(Morpheme {
            morpheme_type: MorphemeType::parse_str(&pm.mtype),
            surface: m_surf,
            citation: pm.citation.clone(),
            gloss: if is_lil_assimilation && idx == 1 {
                "DEF (al- assimilated)".to_string()
            } else {
                pm.gloss.clone()
            },
            span: Some(span),
            is_non_concatenative: false,
            features: Vec::new(),
        });
    }

    // Clean CAMeL verb lemma suffix (e.g. `كَتَب-ُ` -> `كَتَبَ`, unvocalized `كتب`).
    let (clean_lemma, clean_lemma_unvoc) = clean_camel_lemma(&stem.lemma, stem.pos);

    // 2. Stem slot: non-concatenative Root + Pattern when available, otherwise Stem chip.
    let raw_pattern = stem
        .stem_pattern
        .as_deref()
        .or(stem.lemma_pattern.as_deref());
    let pattern_val = raw_pattern
        .map(|p| canonicalize_arabic_pattern(p, &stem.vocalized, &pref.morphemes, stem.pos));

    if let (Some(root_str), Some(pat_str)) = (stem.root.as_ref(), pattern_val.as_ref()) {
        morphemes.push(Morpheme {
            morpheme_type: MorphemeType::Root,
            surface: root_str.clone(),
            citation: Some(root_str.clone()),
            gloss: short_gloss(&stem.gloss, root_str),
            span: Some(stem_span),
            is_non_concatenative: true,
            features: Vec::new(),
        });
        morphemes.push(Morpheme {
            morpheme_type: MorphemeType::Pattern,
            surface: pat_str.clone(),
            citation: Some(pat_str.clone()),
            gloss: if stem.is_broken_plural {
                "broken plural".to_string()
            } else {
                "pattern".to_string()
            },
            span: Some(stem_span),
            is_non_concatenative: true,
            features: Vec::new(),
        });
    } else {
        let stem_surf = strip_arabic_diacritics(&stem.vocalized);
        morphemes.push(Morpheme {
            morpheme_type: MorphemeType::Stem,
            surface: if stem_surf.is_empty() {
                stem.surface_norm.clone()
            } else {
                stem_surf
            },
            citation: Some(clean_lemma.clone()),
            gloss: short_gloss(&stem.gloss, &clean_lemma),
            span: Some(stem_span),
            is_non_concatenative: false,
            features: Vec::new(),
        });
    }

    // 3. Suffix / Enclitic morphemes (skipping CAMeL "(null)" placeholders).
    let mut s_cursor = s_start_byte;
    let suff_has_pron_enclitic = suff
        .unimorph_tags
        .iter()
        .any(|t| t.starts_with("PSS") || t.starts_with("ACC"));
    for sm in &suff.morphemes {
        if sm.surface == "(null)" || sm.surface.is_empty() {
            continue;
        }
        let m_surf = normalize_affix_display(&sm.surface);
        let span_end = (s_cursor + m_surf.len()).min(norm.len());
        let span = TextSpan::from_byte_range(norm, s_cursor, span_end);
        s_cursor = span_end;
        let mut mtype = MorphemeType::parse_str(&sm.mtype);
        let g_low = sm.gloss.to_ascii_lowercase();
        if mtype == MorphemeType::Suffix
            && (g_low.contains("do:")
                || g_low.contains("pron")
                || (suff_has_pron_enclitic && is_arabic_pronominal_enclitic(&m_surf)))
        {
            mtype = MorphemeType::Enclitic;
        }
        morphemes.push(Morpheme {
            morpheme_type: mtype,
            surface: m_surf,
            citation: sm.citation.clone(),
            gloss: sm.gloss.clone(),
            span: Some(span),
            is_non_concatenative: false,
            features: Vec::new(),
        });
    }

    // 4. Merge UniMorph tags from stem, prefix, and suffix.
    let mut tags: Vec<String> = Vec::new();
    let mut push_tag = |t: &str| {
        if !t.is_empty() && !tags.iter().any(|x| x == t) {
            tags.push(t.to_string());
        }
    };
    for t in stem.unimorph_tags.split(';') {
        push_tag(t);
    }
    for t in &pref.unimorph_tags {
        push_tag(t);
    }
    for t in &suff.unimorph_tags {
        push_tag(t);
    }

    // Extract gender/number/case from CAMeL nominal suffix Buckwalter tags (e.g. nsuff_fem_pl, nsuff_masc_pl_nom).
    for sm in &suff.morphemes {
        let g = sm.gloss.to_ascii_lowercase();
        if g.contains("nsuff_fem_pl") {
            push_tag("N");
            push_tag("FEM");
            push_tag("PL");
        } else if g.contains("nsuff_masc_pl") {
            push_tag("MASC");
            push_tag("PL");
            if g.contains("_nom") {
                push_tag("NOM");
            } else if g.contains("_gen") {
                push_tag("GEN");
            } else if g.contains("_acc") {
                push_tag("ACC");
            }
        } else if g.contains("nsuff_fem_sg") {
            push_tag("FEM");
            push_tag("SG");
        } else if g.contains("nsuff_masc_du") {
            push_tag("MASC");
            push_tag("DU");
        } else if g.contains("nsuff_fem_du") {
            push_tag("FEM");
            push_tag("DU");
        }
    }

    // Default nominal number/gender for unmarked singular Arabic nouns (`SPEC.md §4.2`).
    drop(push_tag);
    if stem.pos == PartOfSpeech::Noun {
        if !tags
            .iter()
            .any(|t| matches!(t.as_str(), "SG" | "PL" | "DU"))
        {
            tags.push("SG".to_string());
        }
        if !tags.iter().any(|t| matches!(t.as_str(), "MASC" | "FEM")) {
            if clean_lemma_unvoc.ends_with('ة') {
                tags.push("FEM".to_string());
            } else {
                tags.push("MASC".to_string());
            }
        }
    }

    // Propagate definite/genitive/number/case signals from proclitics & suffixes when not already set.
    let has_prep_proclitic = pref
        .morphemes
        .iter()
        .any(|m| m.mtype == "Proclitic" && matches!(m.surface.as_str(), "ب" | "ل" | "ك"));
    if has_prep_proclitic && stem.pos == PartOfSpeech::Noun && !tags.iter().any(|t| t == "GEN") {
        // Prepositional proclitics govern genitive case in MSA.
        tags.retain(|t| !matches!(t.as_str(), "NOM" | "ACC"));
        tags.push("GEN".to_string());
    }
    let has_def_proclitic = pref.morphemes.iter().any(|m| {
        m.mtype == "Proclitic"
            && (m.surface == "ال"
                || (m.surface == "ل" && m.gloss.to_ascii_lowercase().contains("the")))
    });
    if has_def_proclitic && !tags.iter().any(|t| t == "DEF") {
        tags.push("DEF".to_string());
    }

    // If verb has future proclitic `س`, prefer FUT over PRS.
    if tags.iter().any(|t| t == "FUT") {
        tags.retain(|t| t != "PRS");
    }

    // 5. Score: how likely this reading is, before any context.
    // Ta marbuta is written as an open ta once a suffix letter follows it.
    let stem_vocalized = match stem.vocalized.strip_suffix('ة') {
        Some(open) if suff.surface_norm.starts_with(char::is_alphabetic) => format!("{open}ت"),
        _ => stem.vocalized.clone(),
    };
    let written_prefix = if is_lil_assimilation {
        "لل".to_string()
    } else {
        strip_arabic_diacritics(&pref.vocalized).replace('#', "")
    };
    let expected_spelling = format!(
        "{written_prefix}{}{}",
        strip_arabic_diacritics(&stem_vocalized),
        strip_arabic_diacritics(&suff.vocalized)
    );
    let cost = spelling_cost(&expected_spelling, unvoc_exact)
        + morphemes
            .iter()
            .map(|m| affix_cost(m, clean_lemma_unvoc.ends_with('ة')))
            .sum::<f32>()
        + feature_cost(&tags);
    // Log-probabilities run from about -3 to -15, so this keeps scores apart without
    // reaching either bound for ordinary words.
    let score = (1.0 + (stem.log_freq - cost) / 40.0).clamp(0.02, 0.99);
    let has_affix = pref
        .morphemes
        .iter()
        .chain(&suff.morphemes)
        .any(|m| m.surface != "(null)" && !m.surface.is_empty());

    let notes = if stem.is_broken_plural {
        Some("Broken plural".to_string())
    } else {
        None
    };

    let evidence = if has_affix {
        Evidence::Derived
    } else {
        Evidence::Attested
    };
    let vocalized = write_out_article(&format!(
        "{}{stem_vocalized}{}",
        pref.vocalized, suff.vocalized
    ));

    CandidateParse {
        vocalized: Some(vocalized),
        score,
        lemma: clean_lemma,
        lemma_unvocalized: Some(clean_lemma_unvoc),
        pos: stem.pos,
        gloss: stem.gloss.clone(),
        root: stem.root.clone(),
        pattern: pattern_val,
        morphemes,
        unimorph_tags: tags,
        notes,
        ..CandidateParse::base(Language::Ar, evidence, stem.origin())
    }
}

// Costs are in natural-log units, the same scale as `lemmas.log_freq`: a cost of 2.3 makes a
// reading ten times less likely. They were set on half of the UD Arabic-PUD sentences and
// checked on the other half (`SPEC.md §4.2`).

/// How badly the typed letters fit the spelling a reading implies.
fn spelling_cost(expected: &str, typed: &str) -> f32 {
    if expected.chars().count() != typed.chars().count() {
        return 3.0;
    }
    expected
        .chars()
        .zip(typed.chars())
        .map(|pair| match pair {
            (e, t) if e == t || (e == '\u{0671}' && t == 'ا') => 0.0,
            // Common in everyday typing: hamza left off, dots of ة and ي left off or added.
            ('أ' | 'إ' | 'آ', 'ا') => 1.0,
            ('ة', 'ه') | ('ى', 'ي') => 2.0,
            // The writer typed a letter that this reading does not have.
            _ => 6.0,
        })
        .sum()
}

/// `lemma_has_ta`: the dictionary form itself ends in ة, as `مُقَدِّمَة` "introduction" does. Then
/// the ending is part of the word, not a feminine form of another one, and costs less.
fn affix_cost(m: &Morpheme, lemma_has_ta: bool) -> f32 {
    match (m.morpheme_type, m.surface.as_str()) {
        (MorphemeType::Proclitic, "ال") => 0.7,
        (MorphemeType::Proclitic, "ل") if m.gloss.starts_with("DEF") => 0.7,
        (MorphemeType::Proclitic, "أ") => 8.0, // question particle: rare in prose
        (MorphemeType::Proclitic, "ف") => 4.0,
        (MorphemeType::Proclitic, "س") => 3.0,
        (MorphemeType::Proclitic, _) => 2.5,
        (MorphemeType::Enclitic, _) => 2.5,
        (MorphemeType::Prefix, _) => 1.0,
        (MorphemeType::Suffix, "ة") if lemma_has_ta => 0.7,
        (MorphemeType::Suffix, _) => 1.4,
        _ => 0.0,
    }
}

/// Verb forms and numbers that are rare in expository prose.
fn feature_cost(tags: &[String]) -> f32 {
    tags.iter()
        .map(|t| match t.as_str() {
            "IMP" => 4.0,
            "PASS" | "1" | "2" => 2.0,
            "DU" => 1.5,
            _ => 0.0,
        })
        .sum()
}

/// CAMeL writes `#` after the article. Remove it and double a following sun letter, as
/// vocalized text does (`ٱل#شَمْسُ` -> `ٱلشَّمْسُ`).
fn write_out_article(vocalized: &str) -> String {
    let mut out = String::with_capacity(vocalized.len());
    let mut chars = vocalized.chars();
    while let Some(ch) = chars.next() {
        if ch != '#' {
            out.push(ch);
            continue;
        }
        if let Some(next) = chars.next() {
            out.push(next);
            if is_sun_letter(next) && !chars.as_str().starts_with('\u{0651}') {
                out.push('\u{0651}');
            }
        }
    }
    out
}

/// Strip CAMeL verb stem-vowel annotations (e.g. `كَتَب-ُ` -> `كَتَبَ`, unvocalized `كتب`).
fn clean_camel_lemma(raw_lemma: &str, pos: PartOfSpeech) -> (String, String) {
    // CAMeL numbers homographs (`أَحَد_1`) and marks a verb's stem vowel (`كَتَب-ُ`).
    let base = raw_lemma
        .split(['-', '_'])
        .next()
        .unwrap_or(raw_lemma)
        .trim();
    let mut vocalized = base.to_string();
    // Form I/derived Arabic verb citation forms end with final fatha when stripped of CAMeL `-u/-a/-i`.
    // دَعَا and رَمَى end in a long vowel and take none.
    let takes_fatha = !vocalized.ends_with(['\u{064E}', 'ا', 'ى']);
    if pos == PartOfSpeech::Verb && raw_lemma.contains('-') && takes_fatha {
        vocalized.push('\u{064E}');
    }
    let unvoc = normalize_arabic(&vocalized);
    (vocalized, unvoc)
}

/// A noun or adjective pattern as readings show it.
pub(crate) fn written_pattern(raw: &str) -> String {
    canonicalize_arabic_pattern(raw, "", &[], PartOfSpeech::Noun)
}

/// A verb entry as readings show it: `كَتَب-ُ` -> `كَتَبَ`.
pub(crate) fn written_verb(raw: &str) -> String {
    let mut past = clean_camel_lemma(raw, PartOfSpeech::Verb).0;
    if !past.ends_with(['\u{064E}', 'ا', 'ى']) {
        past.push('\u{064E}');
    }
    past
}

/// Canonicalize CAMeL Arabic wazn templates into standard fully-vocalized Arabic patterns:
/// - Inserts implicit fatha (`َ`) before long alif (`ا`) when preceded by an unvoweled consonant
///   (e.g. `فِعال` -> `فِعَال`, `مَفاعِل` -> `مَفَاعِل`, `اِسْتِفْعال` -> `اِسْتِفْعَال`).
/// - Normalizes shadda + vowel order and restores implicit fatha after shadda (`تَفَعّل` -> `تَفَعَّل`).
/// - For Form I imperfective stems (`فَعَل` with verbal prefix `أ`/`ي`/`ت`/`ن`), derives the
///   imperfective template from the prefix + stem vocalization (e.g. `أ` + `كْتُب` -> `أَفْعُل`).
fn canonicalize_arabic_pattern(
    raw_pattern: &str,
    stem_vocalized: &str,
    pref_morphemes: &[crate::pack::RawMorphemeJson],
    pos: PartOfSpeech,
) -> String {
    // Handle Form I imperfective pattern (e.g. prefix `أَ` + stem `كْتُب` -> `أَفْعُل`).
    if pos == PartOfSpeech::Verb && raw_pattern == "فَعَل" {
        if let Some(iv_pref) = pref_morphemes.iter().find(|m| m.mtype == "Prefix") {
            let stem_chars: Vec<char> = stem_vocalized.chars().collect();
            // Extract medial vowel on C2 from vocalized Form I imperfect stem (e.g. كْتُب -> damma ُ).
            let mut vowels = Vec::new();
            for &ch in &stem_chars {
                if matches!(ch, '\u{064E}' | '\u{064F}' | '\u{0650}') {
                    vowels.push(ch);
                }
            }
            if let Some(&medial_v) = vowels.last() {
                let p_surf = iv_pref.surface.as_str();
                if matches!(p_surf, "أ" | "ي" | "ت" | "ن") {
                    return format!("{p_surf}\u{064E}ف\u{0652}ع{medial_v}ل");
                }
            }
        }
    }

    // The pack keeps endings apart: مَفْعَل+َة is written مَفْعَلَة.
    let joined = raw_pattern.replace(['+', '-'], "").replace("اَ", "ا");
    let chars: Vec<char> = joined.chars().collect();
    let mut out = String::with_capacity(raw_pattern.len() + 6);
    for (i, &ch) in chars.iter().enumerate() {
        // Insert implicit fatha before long alif (`ا`) if preceded by an unvoweled consonant.
        if ch == 'ا' && i > 0 {
            let prev = out.chars().last().unwrap_or('\0');
            if !matches!(
                prev,
                '\u{064E}' | '\u{064F}' | '\u{0650}' | '\u{0652}' | 'ا' | 'إ' | 'أ'
            ) {
                out.push('\u{064E}');
            }
        }

        out.push(ch);

        // Insert implicit fatha after shadda (`ّ`) when followed directly by a consonant (e.g. تَفَعّل -> تَفَعَّل).
        if ch == '\u{0651}' {
            let next = chars.get(i + 1).copied();
            if let Some(nc) = next {
                if !matches!(
                    nc,
                    '\u{064E}' | '\u{064F}' | '\u{0650}' | '\u{0652}' | 'ا' | 'ي' | 'و'
                ) {
                    out.push('\u{064E}');
                }
            }
        }
    }
    // Canonicalize combining mark order to standard Unicode NFC (vowel before shadda).
    out.nfc().collect()
}

fn is_arabic_pronominal_enclitic(surf: &str) -> bool {
    matches!(
        surf,
        "ها" | "هم" | "هن" | "هما" | "ه" | "ك" | "كم" | "كن" | "كما" | "نا" | "ني" | "ي"
    )
}

fn normalize_affix_display(surf: &str) -> String {
    surf.replace('\u{0671}', "\u{0627}")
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
