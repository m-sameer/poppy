//! Hebrew (`he`) 3-part morphological analyzer.
//!
//! Implements Hebrew root-and-pattern morphology similar to Arabic:
//! 1. Enumerate valid prefix/proclitic strings (definite article ה, prepositions ב, ל, כ, conjunction ו)
//! 2. Enumerate valid suffix/enclitic strings (pronominal suffixes)
//! 3. Look up remaining stem in `stems.fst` -> `arabic_stems`
//! 4. Verify compatibility in O(1) bitsets
//! 5. Extract root (3-4 consonants) and pattern (mishkal/binyan)

use crate::normalize::{normalize_hebrew, strip_hebrew_niqqud};
use crate::pack::{ArabicAffixRow, ArabicStemRow, LoadedPack};
use crate::schema::{CandidateParse, Language, MorphError, Morpheme, MorphemeType, TextSpan};

pub fn analyze(
    pack: &LoadedPack,
    surface: &str,
    _context: Option<&str>,
) -> Result<Vec<CandidateParse>, MorphError> {
    let tables = match &pack.arabic_tables {
        Some(t) => t,
        None => return Ok(Vec::new()),
    };

    let norm = normalize_hebrew(surface);
    if norm.is_empty() {
        return Ok(Vec::new());
    }

    let char_offsets: Vec<usize> = norm
        .char_indices()
        .map(|(idx, _)| idx)
        .chain(std::iter::once(norm.len()))
        .collect();
    let n_chars = char_offsets.len() - 1;

    let max_p = tables.max_prefix_chars.min(n_chars.saturating_sub(1));
    let mut parses: Vec<CandidateParse> = Vec::new();

    // Try all prefix lengths (including 0 = no prefix)
    for p_chars in 0..=max_p {
        let p_end_byte = char_offsets[p_chars];
        let prefix_str = &norm[..p_end_byte];

        // Get prefix rows, or use empty vec for no-prefix case (p_chars == 0)
        let prefix_rows = if p_chars == 0 {
            // For no-prefix case, use a dummy empty prefix
            vec![ArabicAffixRow {
                surface_norm: String::new(),
                vocalized: String::new(),
                cat_id: 0,
                morphemes: vec![],
                unimorph_tags: vec![],
                score_prior: 0.0,
            }]
        } else {
            let Some(rows) = tables.prefixes.get(prefix_str) else {
                continue;
            };
            rows.clone()
        };

        let remaining_chars = n_chars - p_chars;
        let max_s = tables
            .max_suffix_chars
            .min(remaining_chars.saturating_sub(1));

        // Try all suffix lengths (including 0 = no suffix)
        for s_chars in 0..=max_s {
            let s_start_char = n_chars - s_chars;
            let s_start_byte = char_offsets[s_start_char];
            let suffix_str = &norm[s_start_byte..];

            // Get suffix rows, or use empty vec for no-suffix case (s_chars == 0)
            let suffix_rows = if s_chars == 0 {
                // For no-suffix case, use a dummy empty suffix
                vec![ArabicAffixRow {
                    surface_norm: String::new(),
                    vocalized: String::new(),
                    cat_id: 0,
                    morphemes: vec![],
                    unimorph_tags: vec![],
                    score_prior: 0.0,
                }]
            } else {
                let Some(rows) = tables.suffixes.get(suffix_str) else {
                    continue;
                };
                rows.clone()
            };

            let stem_str = &norm[p_end_byte..s_start_byte];
            if stem_str.is_empty() {
                continue;
            }

            // Query stems.fst -> arabic_stems
            let stem_rows = pack.lookup_arabic_stems(stem_str)?;
            if stem_rows.is_empty() {
                continue;
            }

            let stem_span = TextSpan::from_byte_range(&norm, p_end_byte, s_start_byte);

            for stem in &stem_rows {
                for pref in &prefix_rows {
                    if p_chars > 0 && !tables.compat_ab.is_compatible(pref.cat_id, stem.cat_id) {
                        continue;
                    }
                    for suff in &suffix_rows {
                        if s_chars > 0 && !tables.compat_bc.is_compatible(stem.cat_id, suff.cat_id)
                        {
                            continue;
                        }
                        if p_chars > 0
                            && s_chars > 0
                            && !tables.compat_ac.is_compatible(pref.cat_id, suff.cat_id)
                        {
                            continue;
                        }

                        let parse = build_hebrew_parse(
                            &norm,
                            surface,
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

    Ok(parses)
}

#[allow(clippy::too_many_arguments)]
fn build_hebrew_parse(
    norm: &str,
    _original: &str,
    p_end_byte: usize,
    s_start_byte: usize,
    stem_span: TextSpan,
    pref: &ArabicAffixRow,
    stem: &ArabicStemRow,
    suff: &ArabicAffixRow,
) -> CandidateParse {
    let mut morphemes: Vec<Morpheme> =
        Vec::with_capacity(pref.morphemes.len() + suff.morphemes.len() + 2);

    // 1. Prefix / Proclitic morphemes
    let mut p_cursor = 0usize;
    for pm in &pref.morphemes {
        if pm.surface.is_empty() {
            continue;
        }
        let span_end = (p_cursor + pm.surface.len()).min(p_end_byte);
        let span = TextSpan::from_byte_range(norm, p_cursor, span_end);
        p_cursor = span_end;
        morphemes.push(Morpheme {
            morpheme_type: MorphemeType::parse_str(&pm.mtype),
            surface: pm.surface.clone(),
            citation: pm.citation.clone(),
            gloss: pm.gloss.clone(),
            span: Some(span),
            is_non_concatenative: false,
            features: Vec::new(),
        });
    }

    // 2. Stem slot: non-concatenative Root + Pattern when available
    if let (Some(root_str), Some(pat_str)) = (stem.root.as_ref(), stem.lemma_pattern.as_ref()) {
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
            gloss: "pattern".to_string(),
            span: Some(stem_span),
            is_non_concatenative: true,
            features: Vec::new(),
        });
    } else {
        let stem_surf = strip_hebrew_niqqud(&stem.vocalized);
        morphemes.push(Morpheme {
            morpheme_type: MorphemeType::Stem,
            surface: if stem_surf.is_empty() {
                stem.surface_norm.clone()
            } else {
                stem_surf
            },
            citation: Some(stem.lemma.clone()),
            gloss: short_gloss(&stem.gloss, &stem.lemma),
            span: Some(stem_span),
            is_non_concatenative: false,
            features: Vec::new(),
        });
    }

    // 3. Suffix / Enclitic morphemes
    let mut s_cursor = s_start_byte;
    for sm in &suff.morphemes {
        if sm.surface.is_empty() {
            continue;
        }
        let span_end = (s_cursor + sm.surface.len()).min(norm.len());
        let span = TextSpan::from_byte_range(norm, s_cursor, span_end);
        s_cursor = span_end;
        morphemes.push(Morpheme {
            morpheme_type: MorphemeType::parse_str(&sm.mtype),
            surface: sm.surface.clone(),
            citation: sm.citation.clone(),
            gloss: sm.gloss.clone(),
            span: Some(span),
            is_non_concatenative: false,
            features: Vec::new(),
        });
    }

    // 4. Merge UniMorph tags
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

    // 5. Scoring
    let freq_term = ((stem.log_freq + 10.0) / 16.0).clamp(0.0, 0.40);
    let affix_count = morphemes
        .iter()
        .filter(|m| {
            matches!(
                m.morpheme_type,
                MorphemeType::Proclitic
                    | MorphemeType::Prefix
                    | MorphemeType::Suffix
                    | MorphemeType::Enclitic
            )
        })
        .count();
    let simplicity = -0.06 * (affix_count as f32);
    let root_bonus = if stem.root.is_some() { 0.05 } else { 0.0 };
    let score = (0.45 + freq_term + stem.score_prior + root_bonus + simplicity).clamp(0.05, 1.0);

    CandidateParse {
        rank: 0,
        language: Language::He,
        score,
        lemma: stem.lemma.clone(),
        lemma_unvocalized: stem.lemma_unvocalized.clone(),
        pos: stem.pos,
        gloss: stem.gloss.clone(),
        root: stem.root.clone(),
        pattern: stem.lemma_pattern.clone(),
        morphemes,
        unimorph_tags: tags,
        notes: None,
        etymology: None,
        literary_examples: Vec::new(),
    }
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
