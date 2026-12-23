//! Composite morphological parse ranker (`SPEC.md §3.1`, `§6.3`).

use std::collections::HashMap;

use crate::schema::{CandidateParse, Evidence, Language, MorphemeType, PartOfSpeech};

/// Deduplicate, score-adjust, sort, and assign 1-based ranks to candidate parses.
pub fn rank_and_dedup(
    parses: Vec<CandidateParse>,
    lang_priors: &HashMap<Language, f32>,
    max_parses: usize,
) -> Vec<CandidateParse> {
    if parses.is_empty() || max_parses == 0 {
        return Vec::new();
    }

    // Once a dataset lists this surface under a lemma, a second parse that only adds a
    // finer segmentation of the same pair is not weaker evidence.
    let mut listed: HashMap<(Language, String, PartOfSpeech, Option<i64>), u32> = HashMap::new();
    for parse in parses.iter().filter(|p| p.evidence == Evidence::Attested) {
        *listed
            .entry((
                parse.language,
                parse.lemma.clone(),
                parse.pos,
                homograph_id(parse),
            ))
            .or_default() |= parse.origin.source_mask;
    }

    // Deduplicate by (language, lemma, pos, pattern, morpheme (type, surface) sequence)
    // so case/mood syncretism on the same stem doesn't crowd out distinct lemmas/analyses.
    let mut best_by_key: HashMap<String, CandidateParse> = HashMap::new();

    for mut parse in parses {
        let prior = lang_priors.get(&parse.language).copied().unwrap_or(1.0);
        parse.score = (parse.score * (0.5 + 0.5 * prior)).clamp(0.01, 1.0);
        // Arabic is excluded: there a listed stem says nothing about a second parse that
        // splits the same letters into stem and clitics.
        if parse.language != Language::Ar {
            if let Some(mask) = listed.get(&(
                parse.language,
                parse.lemma.clone(),
                parse.pos,
                homograph_id(&parse),
            )) {
                parse.evidence = Evidence::Attested;
                parse.origin.source_mask |= mask;
            }
        }

        let morph_sig: String = parse
            .morphemes
            .iter()
            .map(|m| format!("{:?}:{}", m.morpheme_type, m.surface))
            .collect::<Vec<_>>()
            .join("|");
        // `num_sig` carries gender + number so that genuinely distinct paradigm
        // cells (e.g. FEM.SG vs MASC.SG of the same surface) do not collapse into
        // one parse. Pure case syncretism (NOM/ACC/GEN/OBL with the same
        // gender+number) still collapses, which is what keeps the same stem from
        // being flooded by every case cell.
        let num_sig: String = {
            let gender = if parse.unimorph_tags.iter().any(|t| t == "FEM") {
                "FEM."
            } else if parse.unimorph_tags.iter().any(|t| t == "MASC") {
                "MASC."
            } else if parse.unimorph_tags.iter().any(|t| t == "NEU") {
                "NEU."
            } else {
                ""
            };
            if parse.unimorph_tags.iter().any(|t| t == "PL") {
                format!("{}PL", gender)
            } else if parse.unimorph_tags.iter().any(|t| t == "DU") {
                format!("{}DU", gender)
            } else if parse.unimorph_tags.iter().any(|t| t == "SG") {
                format!("{}SG", gender)
            } else {
                gender.to_string()
            }
        };
        let homograph = homograph_id(&parse);
        let key = format!(
            "{:?}|{}|{:?}|{}|{}|{}|{homograph:?}",
            parse.language,
            parse.lemma,
            parse.pos,
            parse.pattern.as_deref().unwrap_or(""),
            num_sig,
            morph_sig
        );

        match best_by_key.get_mut(&key) {
            None => {
                best_by_key.insert(key, parse);
            }
            Some(existing) => {
                // Merge any extra tags (e.g., NOM/GEN/ACC syncretism) only if score is higher,
                // otherwise keep the higher-scoring parse.
                if parse.score > existing.score
                    || (parse.score == existing.score
                        && tag_preference(&parse.unimorph_tags, parse.pos)
                            > tag_preference(&existing.unimorph_tags, existing.pos))
                {
                    *existing = parse;
                }
            }
        }
    }

    // `into_values()` yields HashMap order, which is randomized per process;
    // the sort below MUST be a total order or the parse list (and therefore
    // the "top parse" consumed by callers, including syntax feature
    // extraction) would be non-deterministic across runs.
    let mut ranked: Vec<CandidateParse> = best_by_key.into_values().collect();
    ranked.sort_by(|a, b| {
        b.score
            .partial_cmp(&a.score)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| {
                // Prefer richer multi-morpheme breakdowns on exact score ties
                let a_rich = a
                    .morphemes
                    .iter()
                    .filter(|m| m.morpheme_type != MorphemeType::ZeroMorpheme)
                    .count();
                let b_rich = b
                    .morphemes
                    .iter()
                    .filter(|m| m.morpheme_type != MorphemeType::ZeroMorpheme)
                    .count();
                b_rich.cmp(&a_rich)
            })
            .then_with(|| a.lemma.cmp(&b.lemma))
            .then_with(|| a.pos.cmp(&b.pos))
            .then_with(|| a.unimorph_tags.cmp(&b.unimorph_tags))
            .then_with(|| a.pattern.cmp(&b.pattern))
            .then_with(|| a.origin.lemma_id.cmp(&b.origin.lemma_id))
            .then_with(|| {
                a.morphemes
                    .iter()
                    .map(|m| (m.morpheme_type, m.surface.clone()))
                    .collect::<Vec<_>>()
                    .cmp(
                        &b.morphemes
                            .iter()
                            .map(|m| (m.morpheme_type, m.surface.clone()))
                            .collect::<Vec<_>>(),
                    )
            })
    });

    ranked.truncate(max_parses);
    for (idx, p) in ranked.iter_mut().enumerate() {
        p.rank = (idx + 1).min(u8::MAX as usize) as u8;
    }
    ranked
}

/// Persian and Urdu homographs can share every visible field and differ only by lemma row.
fn homograph_id(parse: &CandidateParse) -> Option<i64> {
    match parse.language {
        Language::Fa | Language::Ur => parse.origin.lemma_id,
        _ => None,
    }
}

fn tag_preference(tags: &[String], pos: PartOfSpeech) -> i32 {
    let mut score = 0;
    if pos == PartOfSpeech::Noun {
        if tags.iter().any(|t| t == "NOM") {
            score += 3;
        } else if tags.iter().any(|t| t == "GEN") {
            score += 2;
        } else if tags.iter().any(|t| t == "ACC") {
            score += 1;
        }
    }
    if tags.iter().any(|t| t == "IND") {
        score += 2;
    }
    if tags.iter().any(|t| t == "ACT") {
        score += 1;
    }
    score
}
