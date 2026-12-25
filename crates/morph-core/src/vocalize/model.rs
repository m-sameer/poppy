//! `vocalize.bin` v1 and the network that picks one marked form per word.
//!
//! Layout, little-endian (written by `data_pipeline/vocalize/export.py`): magic `POPVOC1\0`,
//! `u32` dim, hidden, word buckets, form buckets, `f32` prior weight, `f32` confidence below
//! which a choice is uncertain, `f32` rise and `f32` start of the prior in unfamiliar text; then the tensors of `TENSORS`, each `u32` count, `f32` scale
//! and int8 values; then `u32` length and UTF-8 lines `word<TAB>form<TAB>form…`: forms seen in
//! vowelled texts but missing from the dictionary; then `SEEN_BITS / 8` bytes, a Bloom filter
//! of the words in the training texts.

use std::collections::HashMap;
use std::path::Path;

use super::candidates::Candidate;
use super::features::{
    attested_features, class_features, form_features, gap_feature, seen_bits, word_features,
    FORM_BUCKETS, FORM_FEATURES, SEEN_BITS, WORD_BUCKETS,
};
use crate::lstm::{add_vec_mat, BiLstm};
use crate::normalize::strip_arabic_diacritics;
use crate::schema::MorphError;

const MAGIC: &[u8; 8] = b"POPVOC1\0";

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
    /// Index into the word's candidates; `None` for a form known only from vowelled texts.
    pub candidate: Option<usize>,
    pub confidence: f32,
    pub uncertain: bool,
}

struct Quantized {
    values: Vec<i8>,
    scale: f32,
}

impl Quantized {
    fn add_row(&self, row: usize, width: usize, weight: f32, out: &mut [f32]) {
        let weight = weight * self.scale;
        for (o, v) in out.iter_mut().zip(&self.values[row * width..]) {
            *o += weight * f32::from(*v);
        }
    }

    fn dequantize(&self) -> Vec<f32> {
        self.values
            .iter()
            .map(|v| f32::from(*v) * self.scale)
            .collect()
    }
}

pub struct VocalizeModel {
    dim: usize,
    words: Quantized,
    encoder: BiLstm,
    /// `2 * hidden` rows of `dim`.
    query: Vec<f32>,
    query_bias: Vec<f32>,
    forms: Quantized,
    form_bias: Quantized,
    prior: f32,
    prior_rise: f32,
    prior_rise_from: f32,
    uncertain_below: f32,
    attested: HashMap<String, Vec<String>>,
    seen: Vec<u8>,
}

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], String> {
        if n > self.0.len() {
            return Err("vocalize.bin is truncated".to_string());
        }
        let (head, rest) = self.0.split_at(n);
        self.0 = rest;
        Ok(head)
    }

    fn word(&mut self) -> Result<[u8; 4], String> {
        let bytes = self.take(4)?;
        Ok([bytes[0], bytes[1], bytes[2], bytes[3]])
    }

    fn size(&mut self) -> Result<usize, String> {
        Ok(u32::from_le_bytes(self.word()?) as usize)
    }

    fn float(&mut self) -> Result<f32, String> {
        Ok(f32::from_le_bytes(self.word()?))
    }

    fn tensor(&mut self, expected: usize) -> Result<Quantized, String> {
        let count = self.size()?;
        if count != expected {
            return Err(format!(
                "vocalize.bin tensor has {count} values, not {expected}"
            ));
        }
        let scale = self.float()?;
        let values = self.take(count)?.iter().map(|b| *b as i8).collect();
        Ok(Quantized { values, scale })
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
        let mut r = Reader(data);
        if r.take(MAGIC.len())? != MAGIC {
            return Err("vocalize.bin has the wrong magic or version".to_string());
        }
        let (dim, hidden) = (r.size()?, r.size()?);
        if (r.size()?, r.size()?) != (WORD_BUCKETS, FORM_BUCKETS) {
            return Err("vocalize.bin was trained with other feature tables".to_string());
        }
        if !(1..=1024).contains(&dim) || !(1..=1024).contains(&hidden) {
            return Err(format!("vocalize.bin has impossible sizes {dim}, {hidden}"));
        }
        let (prior, uncertain_below) = (r.float()?, r.float()?);
        let (prior_rise, prior_rise_from) = (r.float()?, r.float()?);
        let words = r.tensor(WORD_BUCKETS * dim)?;
        let mut lstm = Vec::with_capacity(2);
        for _ in 0..2 {
            lstm.push([
                r.tensor(4 * hidden * dim)?.dequantize(),
                r.tensor(4 * hidden)?.dequantize(),
                r.tensor(4 * hidden * hidden)?.dequantize(),
                r.tensor(4 * hidden)?.dequantize(),
            ]);
        }
        let directions = lstm.iter().map(|d| d.each_ref().map(Vec::as_slice));
        let encoder = BiLstm::new(dim, hidden, directions.collect());
        let query = r.tensor(2 * hidden * dim)?.dequantize();
        let query_bias = r.tensor(dim)?.dequantize();
        let forms = r.tensor(FORM_BUCKETS * dim)?;
        let form_bias = r.tensor(FORM_BUCKETS)?;
        let length = r.size()?;
        let text = std::str::from_utf8(r.take(length)?)
            .map_err(|e| format!("vocalize.bin forms are not UTF-8: {e}"))?;
        let seen = r.take(SEEN_BITS / 8)?.to_vec();
        if !r.0.is_empty() {
            return Err("vocalize.bin has trailing bytes".to_string());
        }
        let attested = text
            .lines()
            .filter_map(|line| {
                let mut cells = line.split('\t').map(str::to_string);
                Some((cells.next()?, cells.collect()))
            })
            .collect();
        Ok(Self {
            dim,
            words,
            encoder,
            query,
            query_bias,
            forms,
            form_bias,
            prior,
            prior_rise,
            prior_rise_from,
            uncertain_below,
            attested,
            seen,
        })
    }

    /// The likeliest form of every word, or `None` where no form is known.
    pub fn choose(&self, sentence: &[Word]) -> Vec<Option<Choice>> {
        let inputs: Vec<Vec<f32>> = sentence
            .iter()
            .map(|word| {
                let mut row = vec![0f32; self.dim];
                let letters = strip_arabic_diacritics(word.surface);
                for id in word_features(&letters) {
                    self.words.add_row(id as usize, self.dim, 1.0, &mut row);
                }
                let classes = class_features(word.candidates);
                for id in &classes {
                    let share = 1.0 / classes.len() as f32;
                    self.words.add_row(*id as usize, self.dim, share, &mut row);
                }
                if let Some(id) = gap_feature(word.gap) {
                    self.words.add_row(id as usize, self.dim, 1.0, &mut row);
                }
                row
            })
            .collect();
        let prior = self.prior_for(sentence);
        self.encoder
            .encode(&inputs)
            .iter()
            .zip(sentence)
            .map(|(context, word)| self.choose_form(context, word, prior))
            .collect()
    }

    /// Weight of the dictionary's own ranking. The training texts are classical, so in a sentence
    /// full of words they never use, their idea of which word is meant counts for less. Cases of
    /// one word share a dictionary score, so this leaves the endings to the model.
    fn prior_for(&self, sentence: &[Word]) -> f32 {
        let unseen = sentence
            .iter()
            .filter(|word| {
                let bits = seen_bits(&strip_arabic_diacritics(word.surface));
                bits.iter()
                    .any(|b| self.seen[*b as usize / 8] >> (b % 8) & 1 == 0)
            })
            .count();
        // The added words keep one rare word from deciding for a short sentence.
        let share = unseen as f32 / (sentence.len() + 2) as f32;
        self.prior + self.prior_rise * (share - self.prior_rise_from).max(0.0)
    }

    fn choose_form(&self, context: &[f32], word: &Word, prior: f32) -> Option<Choice> {
        let mut query = self.query_bias.clone();
        add_vec_mat(&mut query, context, &self.query);

        let letters = strip_arabic_diacritics(word.surface);
        // Marks the reader typed outrank the forms of other texts.
        let attested: &[String] = match self.attested.get(&letters) {
            Some(forms) if letters == word.surface => forms,
            _ => &[],
        };
        let listed = word.candidates.iter().enumerate().map(|(i, c)| {
            let score = self.score(&query, &form_features(c)) + prior * c.parse.score;
            (c.marked.as_str(), Some(i), score)
        });
        let seen = attested.iter().map(|form| {
            (
                form.as_str(),
                None,
                self.score(&query, &attested_features(form)),
            )
        });
        let scored: Vec<(&str, Option<usize>, f32)> = listed.chain(seen).collect();
        let top = scored.iter().map(|s| s.2).max_by(f32::total_cmp)?;

        // Several analyses can share one form; their probabilities add up.
        let mut total = 0f32;
        let mut mass: Vec<(&str, f32)> = Vec::new();
        for &(marked, _, score) in &scored {
            let p = (score - top).exp();
            total += p;
            match mass.iter_mut().find(|m| m.0 == marked) {
                Some(m) => m.1 += p,
                None => mass.push((marked, p)),
            }
        }
        // `max_by` keeps the last of equals; reversed, that is the best-ranked form.
        let (marked, p) = mass.into_iter().rev().max_by(|a, b| a.1.total_cmp(&b.1))?;

        // Vowelled texts teach which form fits, not which of two words written alike is meant
        // (`طَالِب` "student" or "requesting"). So the commonest word wins, candidates being
        // sorted that way, and the model only settles its case or mood.
        let word_of = |i: usize| {
            (
                &word.candidates[i].parse.lemma,
                word.candidates[i].parse.pos,
            )
        };
        let sharing = || {
            scored
                .iter()
                .filter(|s| s.0 == marked)
                .filter_map(|s| Some((s.1?, s.2)))
        };
        let commonest = sharing().next().map(|(i, _)| word_of(i));
        let candidate = sharing()
            .filter(|(i, _)| Some(word_of(*i)) == commonest)
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, _)| i);
        let confidence = p / total;
        Some(Choice {
            marked: marked.to_string(),
            candidate,
            confidence,
            uncertain: confidence < self.uncertain_below,
        })
    }

    fn score(&self, query: &[f32], features: &[u32; FORM_FEATURES]) -> f32 {
        let mut score = 0f32;
        for id in features.iter().map(|f| *f as usize) {
            let row = &self.forms.values[id * self.dim..(id + 1) * self.dim];
            let product: f32 = query.iter().zip(row).map(|(q, v)| q * f32::from(*v)).sum();
            score += product * self.forms.scale;
            score += f32::from(self.form_bias.values[id]) * self.form_bias.scale;
        }
        score
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_damaged_files() {
        assert!(VocalizeModel::from_bytes(b"POPVOC0\0").is_err());
        assert!(VocalizeModel::from_bytes(b"POPVOC1\0\x40\0\0\0").is_err());
    }
}
