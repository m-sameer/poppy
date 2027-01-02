//! Chooses the vowels of every word in a sentence, and the dictionary reading they stand for.
//!
//! The network ([`super::network`]) gives each letter a probability per mark. Its own choice is
//! what the reader sees. The dictionary form that fits those probabilities best names the
//! reading, and is shown instead when the two are as good as tied.

use std::collections::HashMap;
use std::path::Path;

use super::candidates::{join_marks, regularize, split_marks, Candidate, Marked};
use super::network::{Network, LABELS};
use crate::normalize::is_arabic_diacritic;
use crate::schema::MorphError;

const FATHATAN: char = '\u{064B}';
const FATHA: char = '\u{064E}';
const DAMMA: char = '\u{064F}';
const KASRA: char = '\u{0650}';
const SUKUN: char = '\u{0652}';

const UNKNOWN: usize = 1;
/// Vowel and shadda of each label; label 0 is for anything that is not an Arabic letter.
const MARKS: [(Option<char>, bool); LABELS] = [
    (None, false),
    (None, false),
    (Some(FATHA), false),
    (Some(DAMMA), false),
    (Some(KASRA), false),
    (Some(SUKUN), false),
    (None, true),
    (Some(FATHA), true),
    (Some(DAMMA), true),
    (Some(KASRA), true),
    (Some(FATHATAN), false),
    (Some('\u{064C}'), false),
    (Some('\u{064D}'), false),
    (Some(FATHATAN), true),
    (Some('\u{064C}'), true),
    (Some('\u{064D}'), true),
];

/// The network has read texts up to 1024 characters. Longer ones are cut, after a sentence
/// when one ends in time.
const LONGEST: usize = 900;
const ENOUGH: usize = 400;

/// How much the dictionary's ranking counts between forms the network finds equally likely.
const DICTIONARY_RANK: f32 = 1e-3;

/// One word of the sentence.
pub struct Word<'a> {
    pub surface: &'a str,
    /// Text between the previous word and this one.
    pub gap: &'a str,
    pub candidates: &'a [Candidate],
}

/// The form picked for a word.
#[derive(Debug, Clone, PartialEq)]
pub struct Choice {
    pub marked: String,
    /// Index of the best fitting reading; `None` when the dictionary lacks the word.
    pub candidate: Option<usize>,
    pub confidence: f32,
    pub uncertain: bool,
}

pub struct VocalizeModel {
    network: Network,
    ids: HashMap<char, usize>,
    uncertain_below: f32,
    dictionary_margin: f32,
}

type Scores = [f32; LABELS];

/// Letters the network writes marks on.
fn takes_marks(letter: char) -> bool {
    matches!(letter, 'ء'..='غ' | 'ف'..='ي')
}

/// The network's spelling of a character; `None` for those it never saw.
fn network_letter(ch: char) -> Option<char> {
    match ch {
        'ٱ' => Some('ا'),
        'ی' => Some('ي'),
        'ک' => Some('ك'),
        'ہ' => Some('ه'),
        'ـ' | '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2060}'..='\u{2069}' => None,
        '\u{FEFF}' => None,
        _ if is_arabic_diacritic(ch) => None,
        _ if ch.is_whitespace() => Some(' '),
        _ => Some(ch),
    }
}

impl VocalizeModel {
    pub fn load(path: &Path) -> Result<Self, MorphError> {
        std::fs::read(path)
            .map_err(|e| format!("failed reading vocalize.bin: {e}"))
            .and_then(|data| Self::from_bytes(&data))
            .map_err(|reason| MorphError::InvalidPack {
                lang: "ar".to_string(),
                reason,
            })
    }

    pub fn from_bytes(data: &[u8]) -> Result<Self, String> {
        let (header, network) = Network::from_bytes(data)?;
        Ok(Self {
            network,
            ids: header.letters.into_iter().zip(UNKNOWN + 1..).collect(),
            uncertain_below: header.uncertain_below,
            dictionary_margin: header.dictionary_margin,
        })
    }

    /// The vowels of every Arabic word; `None` for numbers and words in other scripts.
    /// `tail` is the text after the last word.
    pub fn choose(&self, sentence: &[Word], tail: &str) -> Vec<Option<Choice>> {
        let letters: Vec<Vec<Marked>> = sentence.iter().map(typed_letters).collect();
        let scores = self.scores(sentence, &letters, tail);
        sentence
            .iter()
            .zip(&letters)
            .zip(scores)
            .map(|((word, letters), scores)| self.choose_form(word, letters, scores))
            .collect()
    }

    /// Runs the network over the text and returns the rows of each word's letters.
    fn scores(&self, words: &[Word], letters: &[Vec<Marked>], tail: &str) -> Vec<Vec<Scores>> {
        let mut out = Vec::with_capacity(words.len());
        let mut ids: Vec<usize> = Vec::new();
        let mut places: Vec<std::ops::Range<usize>> = Vec::new();
        let space = self.id(' ');
        let push_gap = |ids: &mut Vec<usize>, gap: &str| {
            for ch in gap.chars().filter_map(network_letter) {
                // Runs of spaces count as one.
                if ch != ' ' || ids.last().is_some_and(|last| *last != space) {
                    ids.push(self.id(ch));
                }
            }
        };
        let mut run = |ids: &mut Vec<usize>, places: &mut Vec<std::ops::Range<usize>>| {
            let rows = self.network.run(ids);
            out.extend(places.drain(..).map(|place| rows[place].to_vec()));
            ids.clear();
        };
        for (word, letters) in words.iter().zip(letters) {
            let ends = word.gap.contains(['.', '!', '?', '؟', '؛', '\n']);
            let length = ids.len() + letters.len();
            if !places.is_empty() && (length > LONGEST || (ends && length > ENOUGH)) {
                let mark = word.gap.trim_end();
                push_gap(&mut ids, mark);
                run(&mut ids, &mut places);
            } else {
                push_gap(&mut ids, word.gap);
            }
            let start = ids.len();
            ids.extend(letters.iter().map(|l| {
                let letter = network_letter(l.letter).unwrap_or(l.letter);
                self.id(letter)
            }));
            places.push(start..ids.len());
        }
        push_gap(&mut ids, tail.trim_end());
        run(&mut ids, &mut places);
        out
    }

    fn id(&self, ch: char) -> usize {
        self.ids.get(&ch).copied().unwrap_or(UNKNOWN)
    }

    fn choose_form(
        &self,
        word: &Word,
        letters: &[Marked],
        mut scores: Vec<Scores>,
    ) -> Option<Choice> {
        if !letters.iter().any(|l| takes_marks(l.letter)) {
            return None;
        }
        keep_typed_marks(letters, &mut scores);
        let mut own: Vec<Marked> = letters.to_vec();
        for (letter, row) in own.iter_mut().zip(&scores) {
            if takes_marks(letter.letter) {
                (letter.vowel, letter.shadda) = MARKS[best_label(row)];
            }
        }
        regularize(&mut own);
        let own_fit = fit(&own, &scores);

        let mut best: Option<(usize, f32, Vec<Marked>)> = None;
        for (i, candidate) in word.candidates.iter().enumerate() {
            let form = split_marks(&candidate.marked);
            let same = form.len() == letters.len()
                && form.iter().zip(letters).all(|(f, l)| f.letter == l.letter);
            if !same {
                continue;
            }
            let score = fit(&form, &scores).0 + DICTIONARY_RANK * candidate.parse.score;
            // Candidates come best first. Of readings that share their vowels (`طَالِب`
            // "student", "requesting") the commoner one therefore stays.
            if best.as_ref().is_none_or(|(_, top, _)| score > *top) {
                best = Some((i, score, form));
            }
        }
        let candidate = best.as_ref().map(|(i, ..)| *i);
        let (shown, (_, confidence)) = match best {
            Some((_, score, form)) if own_fit.0 - score < self.dictionary_margin => {
                let fit = fit(&form, &scores);
                (form, fit)
            }
            _ => (own, own_fit),
        };
        Some(Choice {
            marked: join_marks(&shown),
            candidate,
            confidence,
            uncertain: confidence < self.uncertain_below,
        })
    }
}

/// The word's letters with the marks typed on them. A Quranic spelling is read in today's,
/// which is the one the dictionary and the network know.
fn typed_letters(word: &Word) -> Vec<Marked> {
    let typed = split_marks(word.surface);
    let Some(first) = word.candidates.first() else {
        return typed;
    };
    let listed = split_marks(&first.marked);
    let same =
        |a: &[Marked], b: &[Marked]| a.iter().map(|l| l.letter).eq(b.iter().map(|l| l.letter));
    if same(&typed, &listed) {
        return typed;
    }
    // Its candidates already agree with the marks typed.
    let bare = |l: Marked| Marked {
        shadda: false,
        vowel: None,
        dagger: false,
        ..l
    };
    listed.into_iter().map(bare).collect()
}

/// Rules out every label that contradicts a mark the reader typed.
fn keep_typed_marks(letters: &[Marked], scores: &mut [Scores]) {
    for (letter, row) in letters.iter().zip(scores) {
        if letter.vowel.is_none() && !letter.shadda {
            continue;
        }
        for (score, (vowel, shadda)) in row.iter_mut().zip(MARKS) {
            let fits = letter.vowel.is_none_or(|v| vowel == Some(v)) && (shadda || !letter.shadda);
            if !fits {
                *score = f32::NEG_INFINITY;
            }
        }
        let total = sum(row.iter().copied());
        if total.is_finite() {
            row.iter_mut().for_each(|s| *s -= total);
        }
    }
}

fn best_label(row: &Scores) -> usize {
    (1..LABELS)
        .max_by(|a, b| row[*a].total_cmp(&row[*b]))
        .unwrap_or(1)
}

/// `ln(Σ e^x)`.
fn sum(logs: impl Iterator<Item = f32> + Clone) -> f32 {
    let top = logs.clone().fold(f32::NEG_INFINITY, f32::max);
    if !top.is_finite() {
        return top;
    }
    top + logs.map(|v| (v - top).exp()).sum::<f32>().ln()
}

/// Log-probability of a marked form, and the probability of its least certain letter. Editors
/// differ on marks that change nothing, so a letter counts every way of writing its sound.
fn fit(form: &[Marked], scores: &[Scores]) -> (f32, f32) {
    let mut total = 0f32;
    let mut weakest = 0f32;
    for (i, (letter, row)) in form.iter().zip(scores).enumerate() {
        if !takes_marks(letter.letter) {
            continue;
        }
        let next = form.get(i + 1);
        let long = |vowel: char| {
            next.is_some_and(|n| {
                let carrier = match vowel {
                    FATHA => matches!(n.letter, 'ا' | 'ى'),
                    KASRA => n.letter == 'ي',
                    _ => n.letter == 'و',
                };
                carrier && !n.shadda && matches!(n.vowel, None | Some(SUKUN))
            })
        };
        let same_sound = |(vowel, shadda): (Option<char>, bool)| {
            if (vowel, shadda) == (letter.vowel, letter.shadda) {
                return true;
            }
            if shadda != letter.shadda {
                return false;
            }
            match (letter.vowel, vowel) {
                // A bare alif is silent or long, whatever an editor writes on it.
                (None, _) if matches!(letter.letter, 'ا' | 'ٱ') => true,
                (None, Some(SUKUN)) | (Some(SUKUN), None) => true,
                (Some(KASRA), None) if letter.letter == 'إ' => true,
                (Some(v @ (FATHA | DAMMA | KASRA)), None) => long(v),
                _ => false,
            }
        };
        let labels = (1..LABELS).filter(|l| same_sound(MARKS[*l]));
        let mut p = sum(labels.map(|l| row[l]));
        // `كتاباً` for `كتابًا`: the tanwin may stand on the alif instead.
        let on_alif = next.is_some_and(|n| matches!(n.letter, 'ا' | 'ى') && i + 2 == form.len());
        if letter.vowel == Some(FATHATAN) && on_alif {
            let plain = |l: &usize| {
                MARKS[*l].1 == letter.shadda && matches!(MARKS[*l].0, None | Some(FATHA))
            };
            let here = sum((1..LABELS).filter(plain).map(|l| row[l]));
            let there = MARKS.iter().position(|m| *m == (Some(FATHATAN), false));
            let there = there.map_or(f32::NEG_INFINITY, |l| scores[i + 1][l]);
            p = sum([p, here + there].into_iter());
        }
        total += p;
        weakest = weakest.min(p);
    }
    (total, weakest.exp())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn certain(label: usize) -> Scores {
        std::array::from_fn(|i| if i == label { 0.0 } else { -20.0 })
    }

    #[test]
    fn spellings_of_one_sound_fit_equally() {
        // ف with kasra, then a bare ya: the network may leave the kasra out.
        let form = split_marks("فِي");
        assert!(fit(&form, &[certain(4), certain(1)]).0 > -0.1);
        assert!(fit(&form, &[certain(1), certain(1)]).0 > -0.1);
        assert!(fit(&form, &[certain(2), certain(1)]).0 < -10.0);
        // `كتاباً` and `كتابًا`.
        let form = split_marks("بًا");
        assert!(fit(&form, &[certain(10), certain(1)]).0 > -0.1);
        assert!(fit(&form, &[certain(1), certain(10)]).0 > -0.1);
        // على is not علًى.
        assert!(fit(&form, &[certain(2), certain(1)]).0 < -10.0);
    }

    #[test]
    fn typed_marks_rule_out_others() {
        let mut scores = [certain(2)];
        scores[0][4] = -5.0;
        keep_typed_marks(&split_marks("بِ"), &mut scores);
        assert_eq!(MARKS[best_label(&scores[0])], (Some(KASRA), false));
        let mut scores = [certain(3)];
        keep_typed_marks(&split_marks("بّ"), &mut scores);
        assert!(MARKS[best_label(&scores[0])].1);
    }
}
