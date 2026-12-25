//! Composite morphological parse ranker (`SPEC.md §3.1`, `§6.3`).

use std::collections::HashMap;

use crate::schema::{CandidateParse, Evidence, Language, MorphemeType, PartOfSpeech};

/// A parse with the values ranking gives it. An Arabic word can have hundreds of parses, of
/// which only the few that are shown get copied.
struct Ranked<'a> {
    parse: &'a CandidateParse,
    score: f32,
    evidence: Evidence,
    source_mask: u32,
}

/// Deduplicate, score-adjust, sort, and assign 1-based ranks to candidate parses.
pub fn rank_and_dedup(
    parses: &[CandidateParse],
    lang_priors: &HashMap<Language, f32>,
    max_parses: usize,
) -> Vec<CandidateParse> {
    if parses.is_empty() || max_parses == 0 {
        return Vec::new();
    }

    // Once a dataset lists this surface under a lemma, a second parse that only adds a
    // finer segmentation of the same pair is not weaker evidence.
    let mut listed: HashMap<(Language, &str, PartOfSpeech, Option<i64>), u32> = HashMap::new();
    // Arabic is excluded: there a listed stem says nothing about a second parse that
    // splits the same letters into stem and clitics.
    let listable =
        |p: &&CandidateParse| p.evidence == Evidence::Attested && p.language != Language::Ar;
    for parse in parses.iter().filter(listable) {
        *listed
            .entry((
                parse.language,
                parse.lemma.as_str(),
                parse.pos,
                homograph_id(parse),
            ))
            .or_default() |= parse.origin.source_mask;
    }

    // Deduplicate by (language, lemma, pos, pattern, morpheme (type, surface) sequence)
    // so case/mood syncretism on the same stem doesn't crowd out distinct lemmas/analyses.
    let mut kept: Vec<Ranked> = Vec::new();
    let mut kept_at: HashMap<String, usize> = HashMap::new();
    let mut key = String::new();

    for parse in parses {
        let prior = lang_priors.get(&parse.language).copied().unwrap_or(1.0);
        let mut entry = Ranked {
            parse,
            score: (parse.score * (0.5 + 0.5 * prior)).clamp(0.01, 1.0),
            evidence: parse.evidence,
            source_mask: parse.origin.source_mask,
        };
        let homograph = homograph_id(parse);
        if let Some(mask) = listed.get(&(parse.language, &parse.lemma, parse.pos, homograph)) {
            entry.evidence = Evidence::Attested;
            entry.source_mask |= mask;
        }

        // `num_sig` carries gender + number so that genuinely distinct paradigm
        // cells (e.g. FEM.SG vs MASC.SG of the same surface) do not collapse into
        // one parse. Pure case syncretism (NOM/ACC/GEN/OBL with the same
        // gender+number) still collapses, which is what keeps the same stem from
        // being flooded by every case cell.
        let has = |tag: &str| parse.unimorph_tags.iter().any(|t| t == tag);
        let first_of = |tags: [&'static str; 3]| tags.into_iter().find(|t| has(t)).unwrap_or("");
        let num_sig = [
            first_of(["FEM", "MASC", "NEU"]),
            first_of(["PL", "DU", "SG"]),
        ];
        // Written into one buffer: hundreds of Arabic parses can pass through here per word.
        key.clear();
        let fields = [
            parse.language.as_code(),
            &parse.lemma,
            parse.pos.as_str(),
            parse.pattern.as_deref().unwrap_or(""),
            num_sig[0],
            num_sig[1],
        ];
        for field in fields {
            key.push_str(field);
            key.push('|');
        }
        if let Some(id) = homograph {
            key.push_str(&id.to_string());
        }
        for m in &parse.morphemes {
            key.push('|');
            key.push(char::from(b'0' + m.morpheme_type as u8));
            key.push_str(&m.surface);
        }

        match kept_at.get(&key) {
            None => {
                kept_at.insert(key.clone(), kept.len());
                kept.push(entry);
            }
            Some(&at) => {
                let existing = &mut kept[at];
                // Merge any extra tags (e.g., NOM/GEN/ACC syncretism) only if score is higher,
                // otherwise keep the higher-scoring parse.
                if entry.score > existing.score
                    || (entry.score == existing.score
                        && tag_preference(&parse.unimorph_tags, parse.pos)
                            > tag_preference(&existing.parse.unimorph_tags, existing.parse.pos))
                {
                    *existing = entry;
                }
            }
        }
    }

    // The sort is a total order, so "top parse" never depends on the order parses came in.
    kept.sort_by(|a, b| {
        let by_score = b
            .score
            .partial_cmp(&a.score)
            .unwrap_or(std::cmp::Ordering::Equal);
        let (a, b) = (a.parse, b.parse);
        by_score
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
                    .map(|m| (m.morpheme_type, m.surface.as_str()))
                    .cmp(
                        b.morphemes
                            .iter()
                            .map(|m| (m.morpheme_type, m.surface.as_str())),
                    )
            })
    });

    kept.truncate(max_parses);
    kept.iter()
        .enumerate()
        .map(|(idx, entry)| {
            let mut parse = entry.parse.clone();
            parse.score = entry.score;
            parse.evidence = entry.evidence;
            parse.origin.source_mask = entry.source_mask;
            parse.rank = (idx + 1).min(u8::MAX as usize) as u8;
            parse
        })
        .collect()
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
