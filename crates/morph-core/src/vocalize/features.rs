//! Hashed inputs of the vowelling model. Training reads them from this code through
//! `morph-cli vowel-candidates`, so the app and the training data cannot disagree.

use std::borrow::Cow;

use super::candidates::{proclitics, Candidate};
use crate::schema::{CandidateParse, PartOfSpeech};

pub const WORD_BUCKETS: usize = 1 << 15;
pub const FORM_BUCKETS: usize = 1 << 16;
pub const FORM_FEATURES: usize = 6;

fn bucket(parts: &[&str], buckets: usize) -> u32 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    let mut eat = |byte: u8| {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    };
    for part in parts {
        part.bytes().for_each(&mut eat);
        eat(b'|');
    }
    // FNV's low bits are weak on short keys; fold the high half in.
    ((hash ^ (hash >> 32)) % buckets as u64) as u32
}

/// The word itself and its letter 2- to 4-grams.
pub fn word_features(letters: &str) -> Vec<u32> {
    let mut out = vec![bucket(&["w", letters], WORD_BUCKETS)];
    let padded: Vec<char> = std::iter::once('^')
        .chain(letters.chars())
        .chain(std::iter::once('$'))
        .collect();
    for n in 2..=4 {
        for gram in padded.windows(n) {
            let gram: String = gram.iter().collect();
            out.push(bucket(&["n", &gram], WORD_BUCKETS));
        }
    }
    out
}

/// What the dictionary says the word could be: one entry per distinct class and form.
pub fn class_features(candidates: &[Candidate]) -> Vec<u32> {
    let mut out: Vec<u32> = candidates
        .iter()
        .map(|c| {
            let tags = c.parse.unimorph_tags.join(";");
            bucket(&["t", c.parse.pos.as_str(), &tags], WORD_BUCKETS)
        })
        .collect();
    out.sort_unstable();
    out.dedup();
    out
}

/// Punctuation or digit between the previous word and this one; `None` when only spaces.
pub fn gap_feature(gap: &str) -> Option<u32> {
    let mark = gap.trim().chars().next_back()?;
    let class = match mark {
        '.' | '!' | '?' | '؟' | '۔' => ".",
        '،' | ',' | '؛' | ';' => ",",
        ':' => ":",
        c if c.is_numeric() => "0",
        _ => "(",
    };
    Some(bucket(&["g", class], WORD_BUCKETS))
}

/// Marks after the last letter, which is where case and mood show.
fn ending(marked: &str) -> &str {
    let at = marked
        .char_indices()
        .rev()
        .find(|(_, c)| !matches!(c, '\u{064B}'..='\u{0652}' | '\u{0670}'))
        .map_or(0, |(i, c)| i + c.len_utf8());
    &marked[at..]
}

/// The model was trained when basic verbs that end in a long vowel (دَعَا, رَمَى) were still listed
/// with a fatha after it. Derived ones (أَعْطَى, وَلَّى, آتَى) never were.
fn trained_lemma(parse: &CandidateParse) -> Cow<'_, str> {
    let lemma = parse.lemma.as_str();
    let letters = || {
        lemma
            .chars()
            .filter(|c| !matches!(c, '\u{064B}'..='\u{0652}' | '\u{0670}'))
    };
    let is_basic = letters().count() == 3 && !lemma.contains('\u{0651}') && !lemma.starts_with('آ');
    if parse.pos == PartOfSpeech::Verb && lemma.ends_with(['ا', 'ى']) && is_basic {
        Cow::Owned(format!("{lemma}\u{064E}"))
    } else {
        Cow::Borrowed(lemma)
    }
}

pub fn form_features(candidate: &Candidate) -> [u32; FORM_FEATURES] {
    let parse = &candidate.parse;
    let pos = parse.pos.as_str();
    let end = ending(&candidate.marked);
    let lemma = trained_lemma(parse);
    let inflection = parse
        .unimorph_tags
        .iter()
        .find(|t| {
            matches!(
                t.as_str(),
                "NOM" | "ACC" | "GEN" | "SBJV" | "JUSS" | "IMP" | "PST" | "PRS" | "FUT"
            )
        })
        .map_or("", String::as_str);
    [
        bucket(&["m", &candidate.marked], FORM_BUCKETS),
        bucket(&["l", &lemma, pos], FORM_BUCKETS),
        bucket(&["t", pos, &parse.unimorph_tags.join(";")], FORM_BUCKETS),
        bucket(&["e", end], FORM_BUCKETS),
        bucket(&["c", &proclitics(parse), inflection, end], FORM_BUCKETS),
        bucket(&["k", pos, inflection], FORM_BUCKETS),
    ]
}

/// Features of a form known only from vowelled texts, with no dictionary analysis.
pub fn attested_features(marked: &str) -> [u32; FORM_FEATURES] {
    let end = ending(marked);
    [
        bucket(&["m", marked], FORM_BUCKETS),
        bucket(&["l", "", "attested"], FORM_BUCKETS),
        bucket(&["t", "attested", ""], FORM_BUCKETS),
        bucket(&["e", end], FORM_BUCKETS),
        bucket(&["c", "", "", end], FORM_BUCKETS),
        bucket(&["k", "attested", ""], FORM_BUCKETS),
    ]
}

/// Size and hash count of the filter of words that occur in the training texts.
pub const SEEN_BITS: usize = 1 << 20;
pub fn seen_bits(letters: &str) -> [u32; 4] {
    ["0", "1", "2", "3"].map(|n| bucket(&["seen", n, letters], SEEN_BITS))
}
