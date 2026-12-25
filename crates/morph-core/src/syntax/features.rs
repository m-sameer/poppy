//! Per-token feature mapping for the syntax parser (canonical:
//! `data_pipeline/syntax/features.py`).
//!
//! Per-token feature vector (length `input_dim` = 34 for the de arch):
//!     [0:10]  char embedding sum (3-5 grams, FNV-1a 64 mod 25000, unique-gram sum)
//!     [10:28] UPOS set: every class the engine finds for the word (18, order below)
//!     [28:34] coarse morphology bits (6, presence-encoded)
//! Arabic models append the reading chosen for the sentence (31 bits, `CHOSEN_DIM`).
//!
//! Any change here requires a matching change in
//! `data_pipeline/syntax/features.py` (guarded by the reference-vector tests).

use crate::normalize::normalize_arabic;
use crate::schema::{CandidateParse, Language, MorphemeType, PartOfSpeech};

/// UPOS class order (UD v2: 18 tags; spacepunct is v1-only and never used).
pub const UPOS_ORDER: [&str; 18] = [
    "NOUN", "VERB", "ADJ", "ADV", "ADP", "AUX", "CCONJ", "DET", "INTJ", "NUM", "PART", "PRON",
    "PROPN", "PUNCT", "S", "SCONJ", "SYM", "X",
];

/// Coarse feature bits (presence on the token, 6 bits).
/// Training: set when UD FEATS contains "<name>=<any>".
/// Inference: set when the top parse's UniMorph tags intersect the bit's tag set.
pub const COARSE_DIM: usize = 6;
const COARSE_FEATURES: [(&str, &[&str]); COARSE_DIM] = [
    ("Num", &["SG", "PL"]),
    ("Case", &["NOM", "ACC", "GEN", "DAT"]),
    ("Gender", &["FEM", "MASC", "NEUT"]),
    ("Tense", &["PAST", "PRES", "FUT"]),
    ("Person", &["1", "2", "3"]),
    ("Politeness", &["FORMAL", "INFORMAL"]),
];

/// Key of two neighbouring words in a model's scope filter (`syntax.bin`, flag 1). Alif and
/// hamza are left out: the Quran's spelling and today's differ mostly there.
pub fn scope_bits(first: &str, second: &str, n_bits: usize) -> [usize; SCOPE_HASHES] {
    let bare = |word: &str| -> String {
        normalize_arabic(word)
            .chars()
            .filter(|c| !matches!(c, 'ا' | 'ء' | 'ؤ' | 'ئ'))
            .collect()
    };
    let pair = format!("{} {}", bare(first), bare(second));
    std::array::from_fn(|i| (fnv1a_64(format!("{i}|{pair}").as_bytes()) % n_bits as u64) as usize)
}
pub const SCOPE_HASHES: usize = 5;

// Char n-gram bucketing: grams of n=3..5 over ("\x01" + lower(surface) + "\x02"),
// hashed with FNV-1a 64 over UTF-8 bytes, mod CHAR_BUCKETS. A token's embedding
// is the SUM of its UNIQUE bucket embeddings (order-independent).
pub const NGRAM_MIN: usize = 3;
pub const NGRAM_MAX: usize = 5;
pub const CHAR_BUCKETS: usize = 25_000;

const FNV_OFFSET: u64 = 0xCBF2_9CE4_8422_2325;
const FNV_PRIME: u64 = 0x0000_0100_0000_01B3;

/// FNV-1a 64-bit (deterministic across languages/versions).
pub fn fnv1a_64(data: &[u8]) -> u64 {
    let mut h = FNV_OFFSET;
    for &b in data {
        h ^= u64::from(b);
        h = h.wrapping_mul(FNV_PRIME);
    }
    h
}

/// Sorted unique FNV-1a bucket ids for the 3-5 grams of `surface`.
pub fn char_buckets(surface: &str) -> Vec<usize> {
    let mut s = String::with_capacity(surface.len() + 4);
    s.push('\u{1}');
    for c in surface.chars() {
        s.extend(c.to_lowercase());
    }
    s.push('\u{2}');
    // Grams count letters, not bytes: `ü` and every Arabic letter take two bytes.
    let ends: Vec<usize> = s.char_indices().map(|(i, _)| i).chain([s.len()]).collect();
    let mut buckets: Vec<usize> = Vec::new();
    for n in NGRAM_MIN..=NGRAM_MAX {
        for gram in ends.windows(n + 1) {
            let hash = fnv1a_64(&s.as_bytes()[gram[0]..gram[n]]);
            buckets.push((hash % CHAR_BUCKETS as u64) as usize);
        }
    }
    buckets.sort_unstable();
    buckets.dedup();
    buckets
}

/// Index of a UD UPOS tag, or None if unknown (-> all-zero one-hot).
pub fn upos_index(upos: &str) -> Option<usize> {
    let mut up = String::with_capacity(8);
    for c in upos.trim().chars() {
        up.push(c.to_ascii_uppercase());
    }
    UPOS_ORDER.iter().position(|t| *t == up)
}

/// Canonical UPOS string for a morphological POS (inference mirror of the
/// UD UPOS column used at training time). `Conj` maps to the dominant
/// conjunction class `CCONJ` (the poppy schema collapses CCONJ/SCONJ).
pub fn upos_for_pos(pos: PartOfSpeech) -> Option<&'static str> {
    match pos {
        PartOfSpeech::Noun => Some("NOUN"),
        PartOfSpeech::Verb => Some("VERB"),
        PartOfSpeech::Adj => Some("ADJ"),
        PartOfSpeech::Adv => Some("ADV"),
        PartOfSpeech::Pron => Some("PRON"),
        PartOfSpeech::Adp => Some("ADP"),
        PartOfSpeech::Conj => Some("CCONJ"),
        PartOfSpeech::Part => Some("PART"),
        PartOfSpeech::Det => Some("DET"),
        PartOfSpeech::Num => Some("NUM"),
        PartOfSpeech::Propn => Some("PROPN"),
        PartOfSpeech::Intj => Some("INTJ"),
        PartOfSpeech::Aux => Some("AUX"),
        PartOfSpeech::Unknown => None,
    }
}

/// 6 coarse bits from a UD FEATS string (e.g. 'Case=Acc|Def=art|Gender=Masc')
/// — the training-time derivation, mirrored 1:1 for feature-parity tests.
pub fn coarse_bits_from_feats(feats: &str) -> [u8; 6] {
    let mut bits = [0u8; 6];
    for (idx, (name, _values)) in COARSE_FEATURES.iter().enumerate() {
        let present = feats
            .split('|')
            .any(|kv| kv.split_once('=').is_some_and(|(k, _)| k == *name));
        if present {
            bits[idx] = 1;
        }
    }
    bits
}

/// 6 coarse bits from UniMorph tags (inference-time mirror of
/// `coarse_bits_from_feats` at training time).
pub fn coarse_bits_from_tags(tags: &[String]) -> [u8; 6] {
    let mut bits = [0u8; 6];
    for (idx, (_name, values)) in COARSE_FEATURES.iter().enumerate() {
        if tags.iter().any(|t| values.contains(&t.as_str())) {
            bits[idx] = 1;
        }
    }
    bits
}

/// What the engine knows about a word before syntax: every plausible word class and the
/// kinds of inflection seen across its readings. Training uses this same function (through
/// `morph-cli syntax-features`), so the parser never sees inputs the app cannot produce.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LexicalFeatures {
    /// Bit `i` = `UPOS_ORDER[i]`.
    pub upos_mask: u32,
    /// Bit `i` = `COARSE_FEATURES[i]`.
    pub coarse_mask: u8,
    /// The reading chosen for this place in the sentence, vowels and case included
    /// (Arabic only): its class, then `CHOSEN_TAGS`, then `CHOSEN_CLITICS`.
    pub chosen_mask: u32,
}

/// Case, mood, definiteness and agreement of the chosen reading.
const CHOSEN_TAGS: [&str; 10] = [
    "NOM", "ACC", "GEN", "SBJV", "JUSS", "DEF", "PST", "PRS", "FEM", "PL",
];
/// Letters written onto the word: conjunctions, prepositions, and any suffix pronoun.
const CHOSEN_CLITICS: usize = 3;
pub const CHOSEN_DIM: usize = UPOS_ORDER.len() + CHOSEN_TAGS.len() + CHOSEN_CLITICS;

impl LexicalFeatures {
    pub fn from_parses(parses: &[CandidateParse], lang: Language) -> Self {
        let mut out = Self::default();
        for parse in parses.iter().filter(|p| p.language == lang) {
            if let Some(idx) = upos_for_pos(parse.pos).and_then(upos_index) {
                out.upos_mask |= 1 << idx;
            }
            for (idx, bit) in coarse_bits_from_tags(&parse.unimorph_tags)
                .iter()
                .enumerate()
            {
                out.coarse_mask |= bit << idx;
            }
        }
        out
    }

    /// Add the reading picked for the sentence.
    pub fn with_chosen(mut self, parse: Option<&CandidateParse>) -> Self {
        let Some(parse) = parse else {
            return self;
        };
        let mut set = |bit: usize| self.chosen_mask |= 1 << bit;
        if let Some(class) = upos_for_pos(parse.pos).and_then(upos_index) {
            set(class);
        }
        for (i, tag) in CHOSEN_TAGS.iter().enumerate() {
            if parse.unimorph_tags.iter().any(|t| t == tag) {
                set(UPOS_ORDER.len() + i);
            }
        }
        let clitics = UPOS_ORDER.len() + CHOSEN_TAGS.len();
        for morpheme in &parse.morphemes {
            match (morpheme.morpheme_type, morpheme.surface.as_str()) {
                (MorphemeType::Proclitic, "و" | "ف") => set(clitics),
                (MorphemeType::Proclitic, "ب" | "ل" | "ك") => set(clitics + 1),
                (MorphemeType::Enclitic, _) => set(clitics + 2),
                _ => {}
            }
        }
        self
    }

    /// Rebuild from the textual form stored in `syntax_meta.json` (`"DET|PRON"`, `"Case=1|Chosen=5"`).
    pub fn from_text(upos: &str, feats: &str) -> Self {
        let mut out = Self::default();
        for idx in upos.split('|').filter_map(upos_index) {
            out.upos_mask |= 1 << idx;
        }
        for (idx, bit) in coarse_bits_from_feats(feats).iter().enumerate() {
            out.coarse_mask |= bit << idx;
        }
        let chosen = feats.split('|').find_map(|f| f.strip_prefix("Chosen="));
        out.chosen_mask = chosen.and_then(|m| m.parse().ok()).unwrap_or(0);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fnv1a_64_known_vectors() {
        assert_eq!(fnv1a_64(b""), 0xcbf2_9ce4_8422_2325);
        assert_eq!(fnv1a_64(b"a"), 0xaf63_dc4c_8601_ec8c);
        assert_eq!(fnv1a_64(b"foobar"), 0x8594_4171_f739_67e8);
    }

    #[test]
    fn char_buckets_are_sorted_unique_and_padded() {
        let b = char_buckets("Hallo");
        let mut sorted = b.clone();
        sorted.sort_unstable();
        assert_eq!(b, sorted);
        assert!(b.windows(2).all(|w| w[0] != w[1]));
        assert!(b.iter().all(|&x| x < CHAR_BUCKETS));
        // Lowercasing is deterministic: uppercase input hits the same buckets.
        assert_eq!(char_buckets("HALLO"), char_buckets("Hallo"));
        // Values from features.py. Letters of two bytes count as one.
        assert_eq!(
            char_buckets("für"),
            [4212, 13254, 14321, 15977, 18353, 24354]
        );
        assert_eq!(char_buckets("رب"), [7639, 11768, 13015]);
    }

    #[test]
    fn upos_index_and_pos_mapping() {
        assert_eq!(upos_index("NOUN"), Some(0));
        assert_eq!(upos_index("sconj"), Some(15));
        assert_eq!(upos_index("  ADJ  "), Some(2));
        assert_eq!(upos_index("CONJ"), None);
        assert_eq!(upos_for_pos(PartOfSpeech::Noun), Some("NOUN"));
        assert_eq!(upos_for_pos(PartOfSpeech::Conj), Some("CCONJ"));
        assert_eq!(upos_for_pos(PartOfSpeech::Unknown), None);
    }

    #[test]
    fn text_form_keeps_every_class() {
        let features = LexicalFeatures::from_text("DET|PRON", "Num=1|Case=1");
        assert_eq!(features.upos_mask, (1 << 7) | (1 << 11));
        assert_eq!(features.coarse_mask, 0b11);
        assert_eq!(LexicalFeatures::from_text("", "Chosen=9").chosen_mask, 9);
        assert_eq!(LexicalFeatures::from_text("", ""), Default::default());
    }

    #[test]
    fn coarse_bits_from_tags_set_bits() {
        let tags = vec!["N".into(), "SG".into(), "NOM".into(), "MASC".into()];
        assert_eq!(coarse_bits_from_tags(&tags), [1, 1, 1, 0, 0, 0]);
        assert_eq!(coarse_bits_from_tags(&[]), [0, 0, 0, 0, 0, 0]);
    }
}
