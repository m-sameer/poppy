//! Compare the vowel marks a reader typed with the vowels of a candidate reading
//! (`SPEC.md §4.4`).
//!
//! Lookup ignores short vowels, so `عِلْم` and `عَلَم` fetch the same candidates.
//! This module then uses the typed marks as evidence. A contradicted reading is
//! ranked lower but never removed: marks in a source may themselves be wrong.

use unicode_normalization::UnicodeNormalization;

use crate::normalize::{is_arabic_diacritic, to_nfc};
use crate::schema::{CandidateParse, Language, Morpheme, MorphemeType, PartOfSpeech};

/// Score factor applied per contradicted mark (at most three times).
pub(crate) const CONFLICT_FACTOR: f32 = 0.55;
/// A reading that confirms no mark keeps this share of its score; each confirmed mark (at
/// most three) wins back a third of the rest. Scores therefore never rise above the cap.
const UNCONFIRMED_FACTOR: f32 = 0.94;

const KASRA: char = '\u{0650}';

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Vowel {
    A,
    I,
    U,
    /// Sukun: explicitly no vowel.
    None,
}

/// How far typed marks confirm or contradict a candidate.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct VowelFit {
    pub agreements: u32,
    pub conflicts: u32,
}

impl VowelFit {
    fn record(&mut self, matches: bool) {
        if matches {
            self.agreements += 1;
        } else {
            self.conflicts += 1;
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct Letter {
    /// Letter as written, used to compare hamza seats.
    written: char,
    /// Letter folded across Arabic/Persian/Urdu orthographic variants.
    base: char,
    vowel: Option<Vowel>,
    shadda: bool,
}

/// True when `text` carries a short vowel, sukun, shadda, or tanwin.
pub fn has_vowel_marks(text: &str) -> bool {
    text.chars()
        .any(|c| matches!(c, '\u{064B}'..='\u{0652}' | '\u{0670}'))
}

/// True when the word ends in a typed kasra, which marks ezafe/izafat in Persian and Urdu.
pub fn ends_in_kasra(text: &str) -> bool {
    text.trim_end().ends_with(KASRA)
}

/// The standard library looks Arabic letters up in a slow table, and this runs for every
/// letter of every candidate.
fn is_letter(ch: char) -> bool {
    matches!(ch, 'ء'..='غ' | 'ف'..='ي') || ch.is_alphabetic()
}

fn letters(text: &str) -> Vec<Letter> {
    let mut out: Vec<Letter> = Vec::new();
    // NFC keeps hamza and madda attached to their seat.
    for ch in to_nfc(text).chars() {
        let vowel = match ch {
            '\u{064E}' | '\u{064B}' | '\u{0670}' | '\u{08F0}' => Some(Vowel::A),
            '\u{0650}' | '\u{064D}' | '\u{08F2}' => Some(Vowel::I),
            '\u{064F}' | '\u{064C}' | '\u{08F1}' => Some(Vowel::U),
            // The second is how Quran editions print a sukun.
            '\u{0652}' | '\u{06E1}' => Some(Vowel::None),
            _ => None,
        };
        if let Some(last) = out.last_mut() {
            if vowel.is_some() {
                last.vowel = vowel;
                continue;
            }
            if ch == '\u{0651}' {
                last.shadda = true;
                continue;
            }
        }
        if vowel.is_some() || !is_letter(ch) || is_arabic_diacritic(ch) {
            continue;
        }
        let base = match ch {
            'أ' | 'إ' | 'آ' | 'ٱ' => 'ا',
            'ى' | 'ی' => 'ي',
            'ک' => 'ك',
            'ہ' | 'ة' | 'ۃ' => 'ه',
            other => other,
        };
        out.push(Letter {
            written: ch,
            base,
            vowel: None,
            shadda: false,
        });
    }
    out
}

pub(crate) fn is_sun_letter(base: char) -> bool {
    matches!(
        base,
        'ت' | 'ث' | 'د' | 'ذ' | 'ر' | 'ز' | 'س' | 'ش' | 'ص' | 'ض' | 'ط' | 'ظ' | 'ل' | 'ن'
    )
}

/// Compare typed marks with a vocalized candidate, letter by letter, up to the first
/// letter that differs (an inflected surface shares only a prefix with its lemma).
/// Marks missing on either side are not evidence.
pub fn compare_vocalized(typed: &str, candidate: &str) -> VowelFit {
    compare_letters(&letters(typed), candidate)
}

fn compare_letters(typed: &[Letter], candidate: &str) -> VowelFit {
    let mut fit = VowelFit::default();
    for (idx, (t, c)) in typed.iter().zip(letters(candidate).iter()).enumerate() {
        if t.base != c.base {
            break;
        }
        // A bare alif is a common shortcut for any of these, so only a written sign counts.
        if matches!(t.written, 'أ' | 'إ' | 'آ') {
            fit.record(t.written == c.written);
        }
        // The article doubles a following sun letter (`الشَّمس`), which is often left unwritten.
        let after_article = idx > 0
            && typed[idx - 1].base == 'ل'
            && typed[idx - 1].vowel.is_none()
            && is_sun_letter(t.base);
        if t.shadda {
            if c.shadda || !after_article {
                fit.record(c.shadda);
            }
        } else if c.shadda && t.vowel.is_some() && !after_article {
            fit.record(false);
        }
        if let (Some(tv), Some(cv)) = (t.vowel, c.vowel) {
            fit.record(tv == cv);
        }
    }
    fit
}

/// Latin spellings a Perso-Arabic consonant can have in a Wiktionary romanization, after
/// diacritics are removed. Empty for letters that may be silent or stand for a long vowel.
fn latin_consonants(base: char) -> &'static [&'static str] {
    match base {
        'ب' => &["b"],
        'پ' => &["p"],
        'ت' | 'ط' | 'ٹ' => &["t"],
        'ث' | 'س' | 'ص' => &["s"],
        'ج' => &["j"],
        'چ' => &["ch", "c"],
        'ح' | 'ه' | 'ھ' => &["h"],
        'خ' => &["kh", "x"],
        'د' | 'ڈ' => &["d"],
        'ذ' | 'ز' | 'ض' | 'ظ' => &["z"],
        'ر' | 'ڑ' => &["r"],
        'ژ' => &["zh", "z"],
        'ش' => &["sh", "s"],
        'غ' => &["gh", "g", "q"],
        'ف' => &["f"],
        'ق' => &["q", "g"],
        'ك' => &["k"],
        'گ' => &["g"],
        'ل' => &["l"],
        'م' => &["m"],
        'ن' => &["n"],
        _ => &[],
    }
}

/// Romanization with long vowels as capitals and all other diacritics removed.
fn fold_romanization(translit: &str) -> Vec<char> {
    let mut out = Vec::new();
    for ch in translit.to_lowercase().nfc() {
        match ch {
            'ā' | 'â' => out.push('A'),
            'ī' | 'î' => out.push('I'),
            'ū' | 'û' => out.push('U'),
            'ē' | 'ê' => out.push('E'),
            'ō' | 'ô' => out.push('O'),
            _ => out.extend(ch.nfd().filter(|c| c.is_ascii_alphabetic())),
        }
    }
    out
}

/// Compare typed marks with a romanized lemma (`گِل` against `gel`). Alignment stops at the
/// first letter it cannot place, so an uncertain match never counts as a contradiction.
pub fn compare_romanized(typed: &str, translit: &str) -> VowelFit {
    let mut fit = VowelFit::default();
    let latin = fold_romanization(translit);
    let word = letters(typed);
    let mut at = 0usize;
    for (idx, letter) in word.iter().enumerate() {
        let options = latin_consonants(letter.base);
        if options.is_empty() {
            // ا و ي ع ء: only word-initially can we place the short vowel they carry.
            if !matches!(letter.base, 'ا' | 'ع') || idx != 0 {
                break;
            }
        } else {
            let Some(len) = options.iter().find_map(|opt| {
                latin[at..]
                    .iter()
                    .copied()
                    .take(opt.len())
                    .eq(opt.chars())
                    .then_some(opt.len())
            }) else {
                break;
            };
            let doubled = latin.get(at) == latin.get(at + len);
            if letter.shadda {
                fit.record(doubled);
            }
            at += if doubled { len + 1 } else { len };
        }
        let sounded = match latin.get(at) {
            Some('a') => Some(Vowel::A),
            Some('e' | 'i') => Some(Vowel::I),
            Some('o' | 'u') => Some(Vowel::U),
            // A long vowel belongs to the next letter; its short mark is optional.
            Some('A' | 'E' | 'I' | 'O' | 'U') => break,
            _ => None,
        };
        let is_last = idx + 1 == word.len();
        if let Some(tv) = letter.vowel {
            // A final mark is a case or ezafe vowel, which the lemma does not show.
            if !is_last || sounded.is_some() {
                fit.record(tv == sounded.unwrap_or(Vowel::None));
            }
        }
        if sounded.is_some() {
            at += 1;
        }
    }
    fit
}

/// A kasra typed at the end of a Persian or Urdu word marks ezafe (`کتابِ`): the word heads
/// a following noun or adjective. Record that on nominal readings and lower the others.
pub fn apply_final_ezafe(surface: &str, language: Language, parses: &mut [CandidateParse]) {
    if !matches!(language, Language::Fa | Language::Ur) || !ends_in_kasra(surface) {
        return;
    }
    for parse in parses {
        if !matches!(
            parse.pos,
            PartOfSpeech::Noun | PartOfSpeech::Adj | PartOfSpeech::Propn
        ) {
            parse.score *= CONFLICT_FACTOR;
            continue;
        }
        if parse.unimorph_tags.iter().any(|t| t == "EZ") {
            continue;
        }
        parse.unimorph_tags.push("EZ".to_string());
        parse.morphemes.push(Morpheme {
            morpheme_type: MorphemeType::Enclitic,
            surface: KASRA.to_string(),
            citation: Some(KASRA.to_string()),
            gloss: "of (ezafe)".to_string(),
            // The mark is not part of the normalized surface that spans index.
            span: None,
            is_non_concatenative: false,
            features: vec!["EZ".to_string()],
        });
    }
}

/// Re-score `parses` by how well they fit the marks typed in `surface`.
/// Does nothing when the reader typed no marks.
pub fn apply_vowel_evidence(surface: &str, language: Language, parses: &mut [CandidateParse]) {
    let marked =
        has_vowel_marks(surface) || (language == Language::Ar && surface.contains(['أ', 'إ', 'آ']));
    if !language.is_rtl() || !marked {
        return;
    }
    let typed = letters(surface);
    for parse in parses {
        let fit = match (&parse.vocalized, &parse.translit) {
            (Some(vocalized), _) => compare_letters(&typed, vocalized),
            (None, Some(translit)) => compare_romanized(surface, translit),
            (None, None) => VowelFit::default(),
        };
        let confirmed = fit.agreements.min(3) as f32 / 3.0;
        parse.score = parse.score.min(1.0)
            * CONFLICT_FACTOR.powi(fit.conflicts.min(3) as i32)
            * (UNCONFIRMED_FACTOR + (1.0 - UNCONFIRMED_FACTOR) * confirmed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fit(agreements: u32, conflicts: u32) -> VowelFit {
        VowelFit {
            agreements,
            conflicts,
        }
    }

    #[test]
    fn full_vocalization_separates_homographs() {
        assert_eq!(compare_vocalized("عِلْم", "عِلْم"), fit(2, 0));
        assert_eq!(compare_vocalized("عِلْم", "عَلَم"), fit(0, 2));
        assert!(compare_vocalized("كُتُب", "كَتَبَ").conflicts >= 2);
    }

    #[test]
    fn missing_marks_are_not_evidence() {
        assert_eq!(compare_vocalized("علم", "عِلْم"), fit(0, 0));
        assert_eq!(compare_vocalized("عِلم", "عِلْم"), fit(1, 0));
        assert_eq!(compare_vocalized("كِتاب", "كِتَاب"), fit(1, 0));
    }

    #[test]
    fn shadda_and_hamza_seat_count() {
        assert_eq!(compare_vocalized("عَلَّمَ", "عَلَّمَ").conflicts, 0);
        assert!(compare_vocalized("عَلَم", "عَلَّم").conflicts > 0);
        assert!(compare_vocalized("إن", "أن").conflicts > 0);
        assert!(compare_vocalized("إن", "آن").conflicts > 0);
        assert_eq!(compare_vocalized("إن", "إِنَّ"), fit(1, 0));
        assert_eq!(compare_vocalized("ان", "أن").conflicts, 0);
        assert_eq!(compare_vocalized("الشَّمْس", "الشَمْس").conflicts, 0);
        assert_eq!(compare_vocalized("الشَمْس", "الشَّمْس").conflicts, 0);
    }

    #[test]
    fn comparison_stops_where_an_inflected_form_leaves_its_lemma() {
        assert_eq!(compare_vocalized("مُلکوں", "مُلْک"), fit(1, 0));
    }

    #[test]
    fn romanization_separates_persian_homographs() {
        assert_eq!(compare_romanized("عِلم", "elm"), fit(1, 0));
        assert_eq!(compare_romanized("عِلم", "alam"), fit(0, 1));
        assert_eq!(compare_romanized("گِل", "gel"), fit(1, 0));
        assert_eq!(compare_romanized("گِل", "gol"), fit(0, 1));
        assert_eq!(compare_romanized("گُل", "gol"), fit(1, 0));
        assert_eq!(compare_romanized("مَلِک", "malek"), fit(2, 0));
        assert_eq!(compare_romanized("مَلِک", "malak"), fit(1, 1));
        assert_eq!(compare_romanized("مُلْک", "molk"), fit(2, 0));
    }

    #[test]
    fn uncertain_romanization_is_neutral() {
        // A medial ع is not placeable, so nothing after it is judged.
        assert_eq!(compare_romanized("مَعنِی", "ma'nâ"), fit(1, 0));
        // A final kasra is ezafe, not part of the lemma.
        assert_eq!(compare_romanized("گلِ", "gol"), fit(0, 0));
    }
}
