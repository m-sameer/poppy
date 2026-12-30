//! Generative-informed neuro-symbolic framework for Arabic DP syntactic ambiguity resolution.
//!
//! Implements the symbolic candidate-generation (`Merge` / `Agree` / Feature Sharing Mechanism)
//! and AraBERTv02 candidate-conditioned sequence encoding stages of:
//!   Damom, Shormani et al. (2026), *"A generative-informed neuro-symbolic framework for
//!   syntactic ambiguity resolution: Evidence from Arabic DPs"*, `arXiv:2610.02529`.
//!
//! Pure Rust, zero network I/O, zero external files required for symbolic candidate extraction.
//! When the user downloads the quantized `arabert_dp_int8.onnx` + `arabert_vocab.txt` model on
//! demand in the native shell, [`encode_arabert_dp`] produces bit-identical WordPiece tensors
//! (`input_ids`, `attention_mask`, `token_type_ids`) for `S [SEP] N1: cN1 [SEP] N2: cN2`.

use std::collections::HashMap;

use unicode_normalization::UnicodeNormalization;

use crate::labels::isolate;
use crate::normalize::is_arabic_diacritic;
use crate::schema::{
    ArabertEncoding, CandidateParse, DpAmbiguityCandidate, DpAmbiguityType, MorphemeType,
    PartOfSpeech, SentenceSplit, TokenAnalysis,
};
use crate::vocalize::candidates::Candidate;

const G_MASC: u8 = 1;
const G_FEM: u8 = 2;

const N_SG: u8 = 1;
const N_DU: u8 = 2;
const N_PL: u8 = 4;

const C_NOM: u8 = 1;
const C_ACC: u8 = 2;
const C_GEN: u8 = 4;
const C_ALL: u8 = C_NOM | C_ACC | C_GEN;

const STANDALONE_PREPOSITIONS: &[&str] = &[
    "في", "فى", "على", "من", "إلى", "الى", "عن", "مع", "بين", "حول", "ضد", "خلال", "بعد", "قبل",
    "تحت", "فوق", "لدى", "عبر", "نحو", "دون", "منذ", "حتى", "إزاء", "ازاء", "بشأن", "حيال",
];

const RELATIVE_PRONOUNS: &[&str] = &[
    "الذي",
    "الذى",
    "التي",
    "التى",
    "الذين",
    "اللذين",
    "اللذان",
    "اللتين",
    "اللتان",
    "اللواتي",
    "اللائي",
];

#[derive(Debug, Clone)]
struct TokenProfile {
    bare: String,
    can_be_noun: bool,
    can_be_propn: bool,
    can_be_adj: bool,
    can_be_verb: bool,
    is_standalone_prep: bool,
    has_prep_proclitic: bool,
    has_conj_proclitic: bool,
    is_standalone_conj: bool,
    is_rel_pron: bool,
    has_definite_article: bool,
    has_possessive_enclitic: bool,
    has_explicit_tanwin: bool,
    genders: u8,
    numbers: u8,
    cases: u8,
}

impl TokenProfile {
    fn is_inherently_definite(&self) -> bool {
        self.has_definite_article || self.has_possessive_enclitic || self.can_be_propn
    }

    fn can_head_construct(&self) -> bool {
        self.can_be_noun
            && !self.has_definite_article
            && !self.has_possessive_enclitic
            && !self.has_explicit_tanwin
            && !self.is_standalone_prep
            && !self.is_standalone_conj
            && !self.is_rel_pron
    }
}

/// Clean Arabic text identically to `train_arabert_dp.py::clean_arabert_v02`.
pub fn clean_arabert_v02(text: &str) -> String {
    let mut s = String::with_capacity(text.len());
    let mut prev_space = true;
    for ch in text.nfc() {
        if is_arabic_diacritic(ch) {
            continue;
        }
        let mapped = if ch == 'ٱ' { 'ا' } else { ch };
        if mapped.is_whitespace() {
            if !prev_space {
                s.push(' ');
                prev_space = true;
            }
        } else {
            s.push(mapped);
            prev_space = false;
        }
    }
    if s.ends_with(' ') {
        s.pop();
    }
    s
}

/// Format the candidate-conditioned sequence `S [SEP] N1: cN1 [SEP] N2: cN2` (`arXiv:2610.02529` Eq. 1').
pub fn format_arabert_prompt(sentence: &str, head_n1: &str, complement_n2: &str) -> String {
    let s = clean_arabert_v02(sentence);
    let n1 = clean_arabert_v02(head_n1);
    let n2 = clean_arabert_v02(complement_n2);
    format!("{s} [SEP] N1: {n1} [SEP] N2: {n2}")
}

fn inspect_parse_features(parse: &CandidateParse, p: &mut TokenProfile, include_clitics: bool) {
    match parse.pos {
        PartOfSpeech::Noun => p.can_be_noun = true,
        PartOfSpeech::Propn => {
            p.can_be_noun = true;
            p.can_be_propn = true;
        }
        PartOfSpeech::Adj => p.can_be_adj = true,
        PartOfSpeech::Verb => p.can_be_verb = true,
        PartOfSpeech::Adp => p.is_standalone_prep = true,
        _ => {}
    }

    for tag in &parse.unimorph_tags {
        match tag.as_str() {
            "MASC" => p.genders |= G_MASC,
            "FEM" => p.genders |= G_FEM,
            "SG" => p.numbers |= N_SG,
            "DU" => p.numbers |= N_DU,
            "PL" => p.numbers |= N_PL,
            "NOM" => p.cases |= C_NOM,
            "ACC" => p.cases |= C_ACC,
            "GEN" => p.cases |= C_GEN,
            t if include_clitics && t.starts_with("PSS") => p.has_possessive_enclitic = true,
            _ => {}
        }
    }

    if include_clitics {
        let mut saw_interrogative_a = false;
        for m in &parse.morphemes {
            if m.morpheme_type == MorphemeType::Proclitic {
                match m.surface.as_str() {
                    "أ" => saw_interrogative_a = true,
                    "و" | "ف" => p.has_conj_proclitic = true,
                    "ب" | "ك" => p.has_prep_proclitic = true,
                    "ل" => {
                        if m.gloss.contains("DEF") {
                            p.has_definite_article = true;
                        } else if !saw_interrogative_a {
                            p.has_prep_proclitic = true;
                        }
                    }
                    "ال" => p.has_definite_article = true,
                    _ => {}
                }
            } else if m.morpheme_type == MorphemeType::Enclitic
                && matches!(parse.pos, PartOfSpeech::Noun | PartOfSpeech::Adj)
            {
                p.has_possessive_enclitic = true;
            }
        }
    }
}

fn build_profile(token: &TokenAnalysis, uncollapsed: &[Candidate]) -> TokenProfile {
    let bare = clean_arabert_v02(&token.surface);
    let has_explicit_tanwin = token
        .surface
        .chars()
        .any(|c| matches!(c, '\u{064B}' | '\u{064C}' | '\u{064D}'));

    let mut p = TokenProfile {
        is_standalone_prep: STANDALONE_PREPOSITIONS.contains(&bare.as_str()),
        is_standalone_conj: matches!(bare.as_str(), "و" | "أو" | "او" | "أم" | "ام"),
        is_rel_pron: RELATIVE_PRONOUNS.contains(&bare.as_str()),
        bare,
        can_be_noun: false,
        can_be_propn: false,
        can_be_adj: false,
        can_be_verb: false,
        has_prep_proclitic: false,
        has_conj_proclitic: false,
        has_definite_article: false,
        has_possessive_enclitic: false,
        has_explicit_tanwin,
        genders: 0,
        numbers: 0,
        cases: 0,
    };

    // Top-3 parses supply POS + possessive enclitics; proclitics (`ب/ك/ل`) come from parse #0
    // (avoiding rare `أ + ل` splits on `الـ`).
    let top_n = token.parses.len().min(3);
    for (idx, parse) in token.parses.iter().take(top_n).enumerate() {
        inspect_parse_features(parse, &mut p, idx == 0);
        if idx > 0
            && (parse.unimorph_tags.iter().any(|t| t.starts_with("PSS"))
                || (matches!(parse.pos, PartOfSpeech::Noun | PartOfSpeech::Adj)
                    && parse
                        .morphemes
                        .iter()
                        .any(|m| m.morpheme_type == MorphemeType::Enclitic)))
        {
            p.has_possessive_enclitic = true;
        }
    }
    // Uncollapsed case lattice provides full NOM/ACC/GEN cells without polluting clitics.
    let top_score = token.parses.first().map_or(0.0, |t| t.score);
    for cand in uncollapsed {
        if cand.parse.score + 0.15 >= top_score {
            inspect_parse_features(&cand.parse, &mut p, false);
        }
    }

    // Orthographic fallbacks for OOV names/words so generative rules still work on news prose.
    let stem_after_conj = p
        .bare
        .strip_prefix('و')
        .or_else(|| p.bare.strip_prefix('ف'))
        .unwrap_or(&p.bare);
    if stem_after_conj.starts_with("ال") && stem_after_conj.chars().count() >= 4 {
        p.has_definite_article = true;
        if !p.can_be_noun && !p.can_be_adj && !p.is_rel_pron {
            p.can_be_noun = true;
            p.can_be_adj = true;
        }
    } else if (stem_after_conj.starts_with("بال")
        || stem_after_conj.starts_with("كال")
        || stem_after_conj.starts_with("لل"))
        && stem_after_conj.chars().count() >= 4
    {
        p.has_prep_proclitic = true;
        p.has_definite_article = true;
        p.can_be_noun = true;
    }

    if token.parses.is_empty() && !p.is_standalone_prep && !p.is_standalone_conj {
        p.can_be_noun = true;
        p.can_be_propn = true;
    }

    if p.bare.ends_with('ة') || p.bare.ends_with("ات") {
        p.genders |= G_FEM;
    }
    if p.bare.ends_with("ات") || p.bare.ends_with("ون") || p.bare.ends_with("ين") {
        p.numbers |= N_PL;
    }
    if p.genders == 0 {
        p.genders = G_MASC | G_FEM;
    }
    if p.numbers == 0 {
        p.numbers = N_SG;
    }
    if p.cases == 0 {
        p.cases = C_ALL;
    }

    // If the writer explicitly typed a final short vowel/tanwin on this token, restrict case to it!
    if let Some(last_mark) = token.surface.chars().rev().find(|&c| {
        matches!(
            c,
            '\u{064B}' | '\u{064C}' | '\u{064D}' | '\u{064E}' | '\u{064F}' | '\u{0650}'
        )
    }) {
        // Only apply if the mark sits on the final letter (or penultimate before support alif).
        let tail: Vec<char> = token.surface.chars().rev().take(3).collect();
        if tail.contains(&last_mark) {
            p.cases = match last_mark {
                '\u{064F}' | '\u{064C}' => C_NOM,
                '\u{064E}' | '\u{064B}' => C_ACC,
                '\u{0650}' | '\u{064D}' => C_GEN,
                _ => p.cases,
            };
        }
    }
    if p.has_prep_proclitic {
        p.cases &= C_GEN;
        if p.cases == 0 {
            p.cases = C_GEN;
        }
    }

    if p.is_rel_pron {
        p.has_definite_article = true;
        p.genders = if matches!(
            p.bare.as_str(),
            "التي" | "التى" | "اللتين" | "اللتان" | "اللواتي" | "اللائي"
        ) {
            G_FEM
        } else {
            G_MASC
        };
        p.numbers = if matches!(p.bare.as_str(), "الذين" | "اللواتي" | "اللائي") {
            N_PL
        } else if matches!(p.bare.as_str(), "اللذين" | "اللذان" | "اللتين" | "اللتان")
        {
            N_DU
        } else {
            N_SG
        };
    }

    p
}

/// Minimalist $\phi$-feature Agree check, including MSA deflected agreement (non-human plural -> FEM.SG).
fn phi_agrees(head: &TokenProfile, modifier: &TokenProfile) -> bool {
    let direct = (head.genders & modifier.genders) != 0 && (head.numbers & modifier.numbers) != 0;
    let deflected = (head.numbers & N_PL) != 0
        && (modifier.genders & G_FEM) != 0
        && (modifier.numbers & N_SG) != 0;
    direct || deflected
}

fn describe_phi(head: &TokenProfile, modifier: &TokenProfile, def: bool) -> String {
    let def_str = if def { "+DEF (FSM)" } else { "-DEF" };
    let gen_str = match head.genders & modifier.genders {
        G_FEM => "FEM",
        G_MASC => "MASC",
        _ => "FEM.SG deflected",
    };
    let num_str = if (head.numbers & modifier.numbers & N_PL) != 0 {
        "PL"
    } else if (head.numbers & modifier.numbers & N_DU) != 0 {
        "DU"
    } else {
        "SG"
    };
    format!("Agree({def_str}, {gen_str}, {num_str})")
}

/// Detect whether a Prepositional Phrase starts at `k` within `sent_idxs` (`[start..end)`),
/// returning the inclusive end position in `sent_idxs`.
fn detect_pp_span(profiles: &[TokenProfile], pos_in_sent: usize) -> Option<usize> {
    let p = &profiles[pos_in_sent];
    if p.is_standalone_prep && pos_in_sent + 1 < profiles.len() {
        let obj = &profiles[pos_in_sent + 1];
        if obj.can_be_noun || obj.can_be_adj || obj.is_rel_pron {
            // Include optional construct complement after prepositional object
            if pos_in_sent + 2 < profiles.len()
                && obj.can_head_construct()
                && profiles[pos_in_sent + 2].can_be_noun
                && !profiles[pos_in_sent + 2].is_standalone_prep
            {
                return Some(pos_in_sent + 2);
            }
            return Some(pos_in_sent + 1);
        }
    } else if p.has_prep_proclitic && (p.can_be_noun || p.can_be_propn) && !p.has_conj_proclitic {
        if pos_in_sent + 1 < profiles.len()
            && p.can_head_construct()
            && profiles[pos_in_sent + 1].can_be_noun
            && !profiles[pos_in_sent + 1].is_standalone_prep
        {
            return Some(pos_in_sent + 1);
        }
        return Some(pos_in_sent);
    }
    None
}

fn join_span(tokens: &[TokenAnalysis], global_idxs: &[usize]) -> String {
    global_idxs
        .iter()
        .map(|&idx| tokens[idx].surface.as_str())
        .collect::<Vec<_>>()
        .join(" ")
}

/// Construct the bounded candidate set `C(S)` across all sentences of an Arabic analysis.
pub fn extract_candidates(
    full_text: &str,
    tokens: &[TokenAnalysis],
    forms: &[&[Candidate]],
    sentences: &[SentenceSplit],
) -> Vec<DpAmbiguityCandidate> {
    if tokens.len() < 3 {
        return Vec::new();
    }

    let spans: Vec<(usize, usize)> = if sentences.is_empty() {
        vec![(0, tokens.len())]
    } else {
        let mut out = Vec::new();
        for sent in sentences {
            let idxs: Vec<usize> = tokens
                .iter()
                .enumerate()
                .filter(|(_, t)| {
                    t.span.utf16_start >= sent.span.utf16_start
                        && t.span.utf16_start < sent.span.utf16_end
                })
                .map(|(i, _)| i)
                .collect();
            if let (Some(&first), Some(&last)) = (idxs.first(), idxs.last()) {
                out.push((first, last + 1));
            }
        }
        if out.is_empty() {
            vec![(0, tokens.len())]
        } else {
            out
        }
    };

    let mut out = Vec::new();

    for (start, end) in spans {
        if end - start < 3 {
            continue;
        }
        let slice_idxs: Vec<usize> = (start..end).collect();
        let profiles: Vec<TokenProfile> = slice_idxs
            .iter()
            .map(|&gi| build_profile(&tokens[gi], forms.get(gi).copied().unwrap_or(&[])))
            .collect();
        let sent_surface = if sentences.len() <= 1 {
            full_text.trim().to_string()
        } else {
            join_span(tokens, &slice_idxs)
        };

        let mut claimed_modifiers: Vec<usize> = Vec::new();

        // 1. Construct State (iḍāfa): [NP N1 [NP N2]] + Modifier (Adj / RelPron / PP)
        for i in 0..profiles.len().saturating_sub(2) {
            let n1 = &profiles[i];
            let n2 = &profiles[i + 1];
            if !n1.can_head_construct() {
                continue;
            }
            if !n2.can_be_noun
                || n2.is_standalone_prep
                || n2.is_standalone_conj
                || n2.has_prep_proclitic
                || n2.has_conj_proclitic
                || (n2.cases & C_GEN) == 0
            {
                continue;
            }
            // Minimalist Feature Sharing Mechanism (FSM): N1 inherits [±DEF] from terminal N2
            let fsm_definite = n2.is_inherently_definite();
            let k = i + 2;
            let m = &profiles[k];

            // (1a) Adjectival or Relative Clause modifier
            if !claimed_modifiers.contains(&k)
                && ((m.can_be_adj
                    && !m.is_standalone_prep
                    && !m.has_prep_proclitic
                    && !m.has_conj_proclitic)
                    || m.is_rel_pron)
            {
                let mod_definite = m.has_definite_article || m.is_rel_pron;
                if mod_definite == fsm_definite
                    && phi_agrees(n1, m)
                    && phi_agrees(n2, m)
                    && (n1.cases & m.cases) != 0
                    && (n2.cases & m.cases) != 0
                {
                    let g_n1 = slice_idxs[i];
                    let g_n2 = slice_idxs[i + 1];
                    let g_m = slice_idxs[k];
                    let n1_surf = tokens[g_n1].surface.clone();
                    let n2_surf = tokens[g_n2].surface.clone();
                    let m_surf = tokens[g_m].surface.clone();
                    let prior = if (n1.genders & m.genders) != 0 && (n1.numbers & m.numbers) != 0 {
                        0.62
                    } else {
                        0.48
                    };
                    claimed_modifiers.push(k);
                    out.push(DpAmbiguityCandidate {
                        modifier_token_index: g_m as u32,
                        modifier_end_index: g_m as u32,
                        head_n1_index: g_n1 as u32,
                        complement_n2_index: g_n2 as u32,
                        ambiguity_type: DpAmbiguityType::ConstructState,
                        n1_interpretation: format!(
                            "High attachment (N1): {} modifies construct head {} (مضاف)",
                            isolate(&m_surf),
                            isolate(&n1_surf)
                        ),
                        n2_interpretation: format!(
                            "Low attachment (N2): {} modifies genitive complement {} (مضاف إليه)",
                            isolate(&m_surf),
                            isolate(&n2_surf)
                        ),
                        agreement_features: format!(
                            "Construct State (إضافة) · {}",
                            describe_phi(n1, m, fsm_definite)
                        ),
                        arabert_prompt: format_arabert_prompt(&sent_surface, &n1_surf, &n2_surf),
                        head_n1_surface: n1_surf,
                        complement_n2_surface: n2_surf,
                        modifier_surface: m_surf,
                        symbolic_n1_prior: prior,
                    });
                    continue;
                }
            }

            // (1b) Prepositional Phrase modifier after Construct State
            if !claimed_modifiers.contains(&k) {
                if let Some(pp_end) = detect_pp_span(&profiles, k) {
                    let g_n1 = slice_idxs[i];
                    let g_n2 = slice_idxs[i + 1];
                    let g_m_start = slice_idxs[k];
                    let g_m_end = slice_idxs[pp_end];
                    let n1_surf = tokens[g_n1].surface.clone();
                    let n2_surf = tokens[g_n2].surface.clone();
                    let pp_surf = join_span(tokens, &slice_idxs[k..=pp_end]);
                    claimed_modifiers.push(k);
                    out.push(DpAmbiguityCandidate {
                        modifier_token_index: g_m_start as u32,
                        modifier_end_index: g_m_end as u32,
                        head_n1_index: g_n1 as u32,
                        complement_n2_index: g_n2 as u32,
                        ambiguity_type: DpAmbiguityType::ConstructState,
                        n1_interpretation: format!(
                            "High attachment (N1): PP {} attaches to construct head {}",
                            isolate(&pp_surf),
                            isolate(&n1_surf)
                        ),
                        n2_interpretation: format!(
                            "Low attachment (N2): PP {} attaches to embedded complement {}",
                            isolate(&pp_surf),
                            isolate(&n2_surf)
                        ),
                        agreement_features: "Construct State (إضافة) + PP attachment".to_string(),
                        arabert_prompt: format_arabert_prompt(&sent_surface, &n1_surf, &n2_surf),
                        head_n1_surface: n1_surf,
                        complement_n2_surface: n2_surf,
                        modifier_surface: pp_surf,
                        symbolic_n1_prior: 0.56,
                    });
                }
            }
        }

        // 2. Coordinated DP: [DP1 wa/aw DP2] + Modifier (Adj / RelPron / PP)
        for i in 0..profiles.len().saturating_sub(2) {
            let dp1 = &profiles[i];
            if !dp1.can_be_noun || dp1.is_standalone_prep || dp1.is_standalone_conj {
                continue;
            }
            let dp2_pos = if profiles[i + 1].is_standalone_conj && i + 2 < profiles.len() {
                Some(i + 2)
            } else if profiles[i + 1].has_conj_proclitic && profiles[i + 1].can_be_noun {
                Some(i + 1)
            } else {
                None
            };
            let Some(j) = dp2_pos else { continue };
            if j + 1 >= profiles.len() {
                continue;
            }
            let dp2 = &profiles[j];
            if !dp2.can_be_noun || dp1.is_inherently_definite() != dp2.is_inherently_definite() {
                continue;
            }
            let k = j + 1;
            if claimed_modifiers.contains(&k) {
                continue;
            }
            let m = &profiles[k];
            let coord_def = dp1.is_inherently_definite();

            if (m.can_be_adj && !m.has_prep_proclitic && !m.has_conj_proclitic) || m.is_rel_pron {
                let mod_def = m.has_definite_article || m.is_rel_pron;
                // High scope over [DP1 & DP2] allows DU/PL or deflected FEM.SG; Low scope agrees with DP2
                let high_coord_profile = TokenProfile {
                    genders: dp1.genders | dp2.genders,
                    numbers: N_DU | N_PL,
                    ..dp1.clone()
                };
                if mod_def == coord_def && phi_agrees(dp2, m) && phi_agrees(&high_coord_profile, m)
                {
                    let g_n1 = slice_idxs[i];
                    let g_n2 = slice_idxs[j];
                    let g_m = slice_idxs[k];
                    let n1_surf = tokens[g_n1].surface.clone();
                    let n2_surf = tokens[g_n2].surface.clone();
                    let m_surf = tokens[g_m].surface.clone();
                    claimed_modifiers.push(k);
                    out.push(DpAmbiguityCandidate {
                        modifier_token_index: g_m as u32,
                        modifier_end_index: g_m as u32,
                        head_n1_index: g_n1 as u32,
                        complement_n2_index: g_n2 as u32,
                        ambiguity_type: DpAmbiguityType::CoordinatedDp,
                        n1_interpretation: format!(
                            "Wide scope (N1): {} scopes over coordinated [{} + {}]",
                            isolate(&m_surf),
                            isolate(&n1_surf),
                            isolate(&n2_surf)
                        ),
                        n2_interpretation: format!(
                            "Narrow scope (N2): {} restricts only final conjunct {}",
                            isolate(&m_surf),
                            isolate(&n2_surf)
                        ),
                        agreement_features: format!(
                            "Coordinated DP (عطف) · {}",
                            describe_phi(dp2, m, coord_def)
                        ),
                        arabert_prompt: format_arabert_prompt(&sent_surface, &n1_surf, &n2_surf),
                        head_n1_surface: n1_surf,
                        complement_n2_surface: n2_surf,
                        modifier_surface: m_surf,
                        symbolic_n1_prior: 0.55,
                    });
                }
            }
        }

        // 3. Competing High/VP vs Low/NP Attachment: [V ... NP] + PP (handles both V+Obj+PP and VSO V+Subj+Obj+PP)
        for i in 0..profiles.len().saturating_sub(2) {
            let v = &profiles[i];
            if !v.can_be_verb || v.is_standalone_prep || v.is_standalone_conj {
                continue;
            }
            let pp_max = (i + 4).min(profiles.len().saturating_sub(1));
            for pp_start in (i + 2)..=pp_max {
                if claimed_modifiers.contains(&pp_start) {
                    continue;
                }
                let Some(pp_end) = detect_pp_span(&profiles, pp_start) else {
                    continue;
                };
                // Nearest preceding nominal argument N2 between V and PP
                let np_pos = ((i + 1)..pp_start).rev().find(|&j| {
                    let cand = &profiles[j];
                    cand.can_be_noun && !cand.is_standalone_prep && !cand.has_prep_proclitic
                });
                let Some(j) = np_pos else { continue };
                let g_v = slice_idxs[i];
                let g_np = slice_idxs[j];
                let g_m_start = slice_idxs[pp_start];
                let g_m_end = slice_idxs[pp_end];
                let v_surf = tokens[g_v].surface.clone();
                let np_surf = tokens[g_np].surface.clone();
                let pp_surf = join_span(tokens, &slice_idxs[pp_start..=pp_end]);
                claimed_modifiers.push(pp_start);
                out.push(DpAmbiguityCandidate {
                    modifier_token_index: g_m_start as u32,
                    modifier_end_index: g_m_end as u32,
                    head_n1_index: g_v as u32,
                    complement_n2_index: g_np as u32,
                    ambiguity_type: DpAmbiguityType::VpNpAttachment,
                    n1_interpretation: format!(
                        "High / VP attachment (N1): PP {} modifies verb {} (متعلق بالفعل)",
                        isolate(&pp_surf),
                        isolate(&v_surf)
                    ),
                    n2_interpretation: format!(
                        "Low / NP attachment (N2): PP {} modifies noun {} (متعلق بالاسم)",
                        isolate(&pp_surf),
                        isolate(&np_surf)
                    ),
                    agreement_features: "VP vs NP PP-attachment competition".to_string(),
                    arabert_prompt: format_arabert_prompt(&sent_surface, &v_surf, &np_surf),
                    head_n1_surface: v_surf,
                    complement_n2_surface: np_surf,
                    modifier_surface: pp_surf,
                    symbolic_n1_prior: 0.70,
                });
                break;
            }
        }
    }

    out
}

// ============================================================================
// Pure-Rust AraBERTv02 WordPiece Tokenizer (exact parity with HuggingFace)
// ============================================================================

fn is_bert_punctuation(ch: char) -> bool {
    let cp = ch as u32;
    if (33..=47).contains(&cp)
        || (58..=64).contains(&cp)
        || (91..=96).contains(&cp)
        || (123..=126).contains(&cp)
    {
        return true;
    }
    // Unicode punctuation categories (P*)
    matches!(
        ch,
        '،' | '؛' | '؟' | '«' | '»' | '“' | '”' | '‘' | '’' | '—' | '–' | '…' | '۔'
    ) || (!ch.is_alphanumeric() && !ch.is_whitespace() && !is_arabic_diacritic(ch))
}

fn basic_tokenize_preserve_case(text: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    for ch in text.chars() {
        if ch == '\0' || ch == '\u{FFFD}' || ch.is_control() && !ch.is_whitespace() {
            continue;
        }
        if ch.is_whitespace() {
            if !current.is_empty() {
                tokens.push(std::mem::take(&mut current));
            }
        } else if is_bert_punctuation(ch) {
            if !current.is_empty() {
                tokens.push(std::mem::take(&mut current));
            }
            tokens.push(ch.to_string());
        } else {
            current.push(ch);
        }
    }
    if !current.is_empty() {
        tokens.push(current);
    }
    tokens
}

fn wordpiece_tokenize(word: &str, vocab: &HashMap<&str, i64>, unk_id: i64) -> Vec<i64> {
    if word.chars().count() > 100 {
        return vec![unk_id];
    }
    let mut sub_tokens = Vec::new();
    let mut start = 0;
    while start < word.len() {
        let mut end = word.len();
        let mut cur_id = None;
        while start < end {
            let substr = &word[start..end];
            let candidate = if start > 0 {
                format!("##{substr}")
            } else {
                substr.to_string()
            };
            if let Some(&id) = vocab.get(candidate.as_str()) {
                cur_id = Some(id);
                break;
            }
            // Step back one UTF-8 char
            end = word[..end]
                .char_indices()
                .next_back()
                .map(|(i, _)| i)
                .unwrap_or(start);
        }
        let Some(found) = cur_id else {
            return vec![unk_id];
        };
        sub_tokens.push(found);
        start = end;
    }
    sub_tokens
}

/// Encode `(sentence, head_n1, complement_n2)` into AraBERTv02 WordPiece tensors (`max_len` <= 128).
///
/// Mirrors `AutoTokenizer.from_pretrained("aubmindlab/bert-base-arabertv02")(format_sequence(...), truncation=True, max_length=128)`.
pub fn encode_arabert_dp(
    vocab_txt: &str,
    sentence: &str,
    head_n1: &str,
    complement_n2: &str,
    max_len: usize,
) -> ArabertEncoding {
    let cap = max_len.clamp(16, 512);
    let mut vocab: HashMap<&str, i64> = HashMap::with_capacity(65_536);
    for (idx, line) in vocab_txt.lines().enumerate() {
        let tok = line.trim_end_matches('\r');
        vocab.insert(tok, idx as i64);
    }
    let unk_id = vocab.get("[UNK]").copied().unwrap_or(1);
    let cls_id = vocab.get("[CLS]").copied().unwrap_or(2);
    let sep_id = vocab.get("[SEP]").copied().unwrap_or(3);

    let formatted_prompt = format_arabert_prompt(sentence, head_n1, complement_n2);
    let mut ids: Vec<i64> = Vec::with_capacity(cap);
    ids.push(cls_id);

    for (seg_idx, segment) in formatted_prompt.split("[SEP]").enumerate() {
        if seg_idx > 0 {
            ids.push(sep_id);
        }
        for basic_tok in basic_tokenize_preserve_case(segment.trim()) {
            let pieces = wordpiece_tokenize(&basic_tok, &vocab, unk_id);
            ids.extend(pieces);
        }
    }

    if ids.len() >= cap {
        ids.truncate(cap - 1);
    }
    ids.push(sep_id);

    let len = ids.len();
    ArabertEncoding {
        input_ids: ids,
        attention_mask: vec![1i64; len],
        token_type_ids: vec![0i64; len],
        formatted_prompt,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_candidate_conditioned_prompt_cleanly() {
        let prompt = format_arabert_prompt("اِعْتَمَدْتُ عَلَى كِتَابِ الطَّالِبِ الْكَبِيرِ", "كِتَابِ", "الطَّالِبِ");
        assert_eq!(
            prompt,
            "اعتمدت على كتاب الطالب الكبير [SEP] N1: كتاب [SEP] N2: الطالب"
        );
    }

    #[test]
    fn wordpiece_matches_huggingface_arabertv02_ids() {
        // Minimal subset of aubmindlab/bert-base-arabertv02 vocab.txt with exact token lines
        let mini_vocab = [
            "[PAD]",
            "[UNK]",
            "[CLS]",
            "[SEP]",
            ":",
            "N",
            "##1",
            "##2",
            "اعتمدت",
            "على",
            "كتاب",
            "الطالب",
            "الكبير",
        ]
        .join("\n");
        let enc = encode_arabert_dp(
            &mini_vocab,
            "اعتمدت على كتاب الطالب الكبير",
            "كتاب",
            "الطالب",
            128,
        );
        assert_eq!(
            enc.input_ids,
            vec![2, 8, 9, 10, 11, 12, 3, 5, 6, 4, 10, 3, 5, 7, 4, 11, 3]
        );
        assert_eq!(enc.attention_mask.len(), enc.input_ids.len());
        assert_eq!(enc.token_type_ids, vec![0; enc.input_ids.len()]);
    }
}
