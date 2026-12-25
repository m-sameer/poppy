//! Every fully marked form the Arabic dictionary allows for a written word.
//!
//! The analyzer yields one parse per stem, affix and case ending. Each carries the marks
//! that go with it; here they are placed on the letters the reader typed, so vowelling a
//! text never changes its spelling.

use std::collections::HashMap;

use crate::analyzers::arabic;
use crate::normalize::{clean_query_token, is_arabic_diacritic, to_nfc};
use crate::pack::LoadedPack;
use crate::schema::{CandidateParse, Language, MorphError, Morpheme, MorphemeType, TextSpan};
use crate::vowels;

const FATHATAN: char = '\u{064B}';
const FATHA: char = '\u{064E}';
const DAMMA: char = '\u{064F}';
const KASRA: char = '\u{0650}';
const SHADDA: char = '\u{0651}';
const SUKUN: char = '\u{0652}';
const DAGGER_ALIF: char = '\u{0670}';

/// One letter with its marks.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Marked {
    letter: char,
    shadda: bool,
    vowel: Option<char>,
    dagger: bool,
}

/// One analysis of a word, with the word written out in full.
#[derive(Debug, Clone)]
pub struct Candidate {
    /// The typed letters with every mark, case ending included.
    pub marked: String,
    pub parse: CandidateParse,
}

fn split_marks(text: &str) -> Vec<Marked> {
    let mut out: Vec<Marked> = Vec::new();
    for ch in to_nfc(text).chars() {
        let last = out.last_mut();
        match (ch, last) {
            (SHADDA, Some(l)) => l.shadda = true,
            (DAGGER_ALIF, Some(l)) => l.dagger = true,
            ('\u{064B}'..='\u{0650}', Some(l)) => l.vowel = Some(ch),
            // Some dictionary rows carry a vowel and a sukun on one letter; the vowel is meant.
            (SUKUN, Some(l)) => l.vowel = l.vowel.or(Some(SUKUN)),
            _ if is_arabic_diacritic(ch) => {}
            _ => out.push(Marked {
                letter: ch,
                shadda: false,
                vowel: None,
                dagger: false,
            }),
        }
    }
    out
}

/// Marks go out in Unicode's canonical order, so the result is NFC without a second pass.
fn join_marks(letters: &[Marked]) -> String {
    let mut out = String::with_capacity(letters.len() * 5);
    for l in letters {
        out.push(l.letter);
        let sukun = l.vowel == Some(SUKUN);
        out.extend(l.vowel.filter(|_| !sukun));
        if l.shadda {
            out.push(SHADDA);
        }
        if sukun {
            out.push(SUKUN);
        }
        if l.dagger {
            out.push(DAGGER_ALIF);
        }
    }
    out
}

/// Letters that writers use for one another; the lookup key folds them too.
fn fold(letter: char) -> char {
    match letter {
        'أ' | 'إ' | 'آ' | 'ٱ' => 'ا',
        'ى' | 'ی' => 'ي',
        'ة' => 'ه',
        'ک' => 'ك',
        other => other,
    }
}

/// Bring dictionary marks to the usual conventions of printed vowelled text.
fn regularize(letters: &mut [Marked]) {
    let n = letters.len();
    if n == 0 {
        return;
    }
    // كتابًا, not كتاباً.
    if n >= 2
        && letters[n - 1].vowel == Some(FATHATAN)
        && matches!(letters[n - 1].letter, 'ا' | 'ى')
    {
        letters[n - 1].vowel = None;
        letters[n - 2].vowel = Some(FATHATAN);
    }
    // A bare alif only lengthens the vowel before it, or is a hamzat al-wasl, which is silent
    // after another word. Either way it carries no mark of its own.
    for l in letters.iter_mut() {
        if matches!(l.letter, 'ا' | 'ٱ') {
            l.vowel = None;
            l.dagger = false;
        }
        if l.letter == 'إ' && l.vowel.is_none() {
            l.vowel = Some(KASRA);
        }
    }
    // The dictionary leaves the article's lam bare; it is silent only before a doubled letter.
    for i in 0..n.saturating_sub(1) {
        let bare = letters[i].letter == 'ل' && letters[i].vowel.is_none() && !letters[i].shadda;
        if bare && !letters[i + 1].shadda {
            letters[i].vowel = Some(SUKUN);
        }
    }
}

/// `vocalized` with its marks moved onto the letters of `typed`, or `None` when the two
/// spellings do not line up letter by letter.
pub fn place_marks(typed: &str, vocalized: &str) -> Option<String> {
    place_on(&split_marks(typed), vocalized)
}

fn place_on(typed: &[Marked], vocalized: &str) -> Option<String> {
    let mut marked = split_marks(vocalized);
    if typed.len() != marked.len() {
        return None;
    }
    regularize(&mut marked);
    for (m, t) in marked.iter_mut().zip(typed) {
        if fold(m.letter) != fold(t.letter) {
            return None;
        }
        m.letter = t.letter;
    }
    Some(join_marks(&marked))
}

/// `marked` in the conventions `place_marks` uses. For forms taken from vowelled texts.
pub fn regular_form(marked: &str) -> String {
    let mut letters = split_marks(marked);
    regularize(&mut letters);
    join_marks(&letters)
}

/// The vowel that joins a word ending in sukun to a following hamzat al-wasl:
/// `مِنْ ٱل` -> `مِنَ ٱل`, `هُمْ ٱل` -> `هُمُ ٱل`, otherwise kasra (`قَالَتِ ٱل`).
pub fn join_to_wasla(word: &str, next: &str) -> String {
    let next = split_marks(next);
    let starts_with_wasla = next
        .first()
        .is_some_and(|l| matches!(l.letter, 'ا' | 'ٱ') && l.vowel.is_none());
    let mut letters = split_marks(word);
    let n = letters.len();
    if !starts_with_wasla || n < 2 || letters[n - 1].vowel != Some(SUKUN) {
        return word.to_string();
    }
    let before_article = next.get(1).is_some_and(|l| l.letter == 'ل');
    let stem: String = letters.iter().map(|l| l.letter).collect();
    letters[n - 1].vowel = Some(if stem == "من" && before_article {
        FATHA
    } else if letters[n - 1].letter == 'م'
        && matches!(letters[n - 2].letter, 'ه' | 'ك' | 'ت')
        && matches!(letters[n - 2].vowel, Some(DAMMA | KASRA))
    {
        DAMMA
    } else {
        KASRA
    });
    join_marks(&letters)
}

/// All analyses of `surface` whose spelling matches it, best context-free score first.
pub fn candidates(pack: &LoadedPack, surface: &str) -> Result<Vec<Candidate>, MorphError> {
    let (parses, forms) = readings(pack, &clean_query_token(surface))?;
    Ok(with_parses(forms, parses))
}

/// The word in today's spelling when it uses the Quran's: `ٱلْكِتَٰبُ` -> `ٱلْكِتَابُ`,
/// `ٱلصَّلَوٰةَ` -> `ٱلصَّلَاةَ`, `ءَامَنَ` -> `آمَنَ`. The dictionary only knows the modern one.
fn modern_spelling(word: &str) -> Option<String> {
    let mut letters = split_marks(word);
    let before = letters.clone();
    let mut i = 0;
    while i < letters.len() {
        let last = i + 1 == letters.len();
        let follows = letters.get(i + 1).map(|l| l.letter);
        if letters[i].dagger && !(last && letters[i].letter == 'ى') {
            letters[i].dagger = false;
            if letters[i].vowel.is_none() && matches!(letters[i].letter, 'و' | 'ى') {
                letters[i].letter = 'ا';
            } else {
                letters.insert(
                    i + 1,
                    Marked {
                        letter: 'ا',
                        shadda: false,
                        vowel: None,
                        dagger: false,
                    },
                );
                i += 1;
            }
        } else if letters[i].letter == 'ء' && follows == Some('ا') {
            letters[i] = Marked {
                letter: 'آ',
                shadda: false,
                vowel: None,
                dagger: false,
            };
            letters.remove(i + 1);
        }
        i += 1;
    }
    (letters != before).then(|| join_marks(&letters))
}

/// Whether `vocalized` has every long `a` that `typed` writes as a dagger alif.
/// `مَٰلِك` is "owner" (`مَالِك`), not "king" (`مَلِك`), though no short vowel differs.
fn has_daggers_of(typed: &str, vocalized: &str) -> bool {
    let count = |text: &str| {
        split_marks(text)
            .iter()
            .filter(|l| l.dagger && l.letter != 'ى')
            .count()
    };
    count(typed) <= count(vocalized)
}

/// What follows a vocative `يَٰ`, which the Quran writes onto the next word: `يَٰٓأَيُّهَا`.
/// No other word starts with a ya that carries a dagger alif.
fn after_vocative(word: &str) -> Option<String> {
    let letters = split_marks(word);
    let vocative = letters
        .first()
        .is_some_and(|l| l.letter == 'ي' && l.dagger && l.vowel == Some(FATHA));
    (vocative && letters.len() > 2).then(|| join_marks(&letters[1..]))
}

fn with_vocative(parse: &mut CandidateParse) {
    const YA: &str = "يا";
    for span in parse.morphemes.iter_mut().filter_map(|m| m.span.as_mut()) {
        span.byte_start += YA.len() as u32;
        span.byte_end += YA.len() as u32;
        span.utf16_start += 2;
        span.utf16_end += 2;
    }
    parse.morphemes.insert(
        0,
        Morpheme {
            morpheme_type: MorphemeType::Proclitic,
            surface: YA.to_string(),
            citation: Some("يَا".to_string()),
            gloss: "O (calling)".to_string(),
            span: Some(TextSpan::from_byte_range(YA, 0, YA.len())),
            is_non_concatenative: false,
            features: vec!["CLIT".to_string()],
        },
    );
    parse.vocalized = parse.vocalized.take().map(|v| format!("يَا{v}"));
}

/// A fully marked form and the index of the reading it belongs to.
pub type Form = (String, usize);

/// Joins the forms `readings` found with the parses they point to.
pub fn with_parses(forms: Vec<Form>, parses: Vec<CandidateParse>) -> Vec<Candidate> {
    // Every parse has one form, so each is taken at most once.
    let mut parses: Vec<_> = parses.into_iter().map(Some).collect();
    forms
        .into_iter()
        .filter_map(|(marked, at)| {
            let parse = parses.get_mut(at)?.take()?;
            Some(Candidate { marked, parse })
        })
        .collect()
}

/// The readings of a word, scored against the vowels typed, and their fully marked forms, each
/// with the index of its reading.
/// Quranic spellings are looked up in today's spelling as well.
pub fn readings(
    pack: &LoadedPack,
    cleaned: &str,
) -> Result<(Vec<CandidateParse>, Vec<Form>), MorphError> {
    if let Some(rest) = after_vocative(cleaned) {
        let (mut parses, mut forms) = readings(pack, &rest)?;
        if !parses.is_empty() {
            parses.iter_mut().for_each(with_vocative);
            for (marked, _) in &mut forms {
                marked.insert_str(0, "يَا");
            }
            return Ok((parses, forms));
        }
    }
    let mut parses = arabic::analyze(pack, cleaned, None)?;
    if let Some(modern) = modern_spelling(cleaned) {
        let fits = |p: &CandidateParse, typed: &str| {
            p.vocalized.as_deref().is_some_and(|v| {
                vowels::compare_vocalized(typed, v).conflicts == 0 && has_daggers_of(typed, v)
            })
        };
        if !parses.iter().any(|p| fits(p, cleaned)) {
            let mut respelled = arabic::analyze(pack, &modern, None)?;
            if !respelled.is_empty() {
                vowels::apply_vowel_evidence(&modern, Language::Ar, &mut respelled);
                vowels::apply_vowel_evidence(cleaned, Language::Ar, &mut parses);
                let forms = marked_forms(&modern, &respelled);
                for parse in &mut parses {
                    parse.score *= vowels::CONFLICT_FACTOR;
                }
                respelled.append(&mut parses);
                return Ok((respelled, forms));
            }
        }
    }
    vowels::apply_vowel_evidence(cleaned, Language::Ar, &mut parses);
    let forms = marked_forms(cleaned, &parses);
    Ok((parses, forms))
}

/// Whether the writer vowelled the word themselves, ending included. Such a word is shown
/// exactly as written, whatever the model would have chosen.
pub fn is_fully_marked(surface: &str) -> bool {
    let letters = split_marks(surface);
    let marked = letters
        .iter()
        .filter(|l| l.vowel.is_some() || l.shadda || l.dagger)
        .count();
    letters
        .last()
        .is_some_and(|l| l.vowel.is_some() || l.dagger || matches!(l.letter, 'ا' | 'ى' | 'و' | 'ي'))
        && marked >= 1
        && 2 * marked + 1 >= letters.len()
}

fn marked_forms(cleaned: &str, parses: &[CandidateParse]) -> Vec<Form> {
    let typed = split_marks(cleaned);
    type Key<'a> = (String, &'a str, &'a str, &'a [String]);
    let mut best: HashMap<Key, Form> = HashMap::new();
    for (at, parse) in parses.iter().enumerate() {
        let Some(marked) = parse.vocalized.as_deref().and_then(|v| place_on(&typed, v)) else {
            continue;
        };
        let key = (
            marked.clone(),
            parse.lemma.as_str(),
            parse.pos.as_str(),
            parse.unimorph_tags.as_slice(),
        );
        match best.get(&key) {
            Some((_, kept)) if parses[*kept].score >= parse.score => {}
            _ => {
                best.insert(key, (marked, at));
            }
        }
    }
    let mut keyed: Vec<_> = best.into_iter().collect();
    // Marks the reader typed settle the matter wherever a form agrees with all of them.
    let agrees = |marked: &str| vowels::compare_vocalized(cleaned, marked).conflicts == 0;
    if vowels::has_vowel_marks(cleaned) && keyed.iter().any(|(_, c)| agrees(&c.0)) {
        keyed.retain(|(_, c)| agrees(&c.0));
    }
    // The key breaks ties, so the order never depends on the hash map.
    keyed.sort_by(|(ka, a), (kb, b)| {
        parses[b.1]
            .score
            .total_cmp(&parses[a.1].score)
            .then_with(|| ka.cmp(kb))
    });
    keyed.truncate(MAX_CANDIDATES);
    keyed.into_iter().map(|(_, form)| form).collect()
}

const MAX_CANDIDATES: usize = 160;

/// Attached words before the stem, e.g. `و+ال`.
pub fn proclitics(parse: &CandidateParse) -> String {
    parse
        .morphemes
        .iter()
        .filter(|m| m.morpheme_type == MorphemeType::Proclitic)
        .map(|m| m.citation.as_deref().unwrap_or(&m.surface))
        .collect::<Vec<_>>()
        .join("+")
}

#[cfg(test)]
mod tests {
    use super::*;
    use unicode_normalization::UnicodeNormalization;

    fn nfc(text: &str) -> String {
        text.nfc().collect()
    }

    #[test]
    fn marks_land_on_the_typed_letters() {
        assert_eq!(
            place_marks("المعلم", "ٱلمُعَلِّمُ").as_deref(),
            Some(nfc("الْمُعَلِّمُ").as_str())
        );
        assert_eq!(
            place_marks("الطالب", "ٱلطَّالِبُ").as_deref(),
            Some(nfc("الطَّالِبُ").as_str())
        );
        // The writer left the hamza off; the letter stays as typed.
        assert_eq!(place_marks("الى", "إِلَى").as_deref(), Some("اِلَى"));
        assert_eq!(place_marks("كتابا", "كِتَاباً").as_deref(), Some("كِتَابًا"));
        assert_eq!(place_marks("كتب", "كِتَاب"), None);
    }

    #[test]
    fn quranic_spelling_is_modernized() {
        for (quranic, modern) in [
            ("ٱلْكِتَٰبُ", "ٱلْكِتَابُ"),
            ("ٱلصَّلَوٰةَ", "ٱلصَّلَاةَ"),
            ("ٱلسَّمَٰوَٰتِ", "ٱلسَّمَاوَاتِ"),
            ("هَدَىٰهُمْ", "هَدَاهُمْ"),
            ("ءَامَنَ", "آمَنَ"),
        ] {
            assert_eq!(
                modern_spelling(quranic).as_deref(),
                Some(nfc(modern).as_str())
            );
        }
        assert_eq!(modern_spelling("هُدَىٰ"), None);
        assert_eq!(modern_spelling("كِتَاب"), None);
    }

    #[test]
    fn the_writers_own_vowels_are_recognized() {
        assert!(is_fully_marked("ٱلْكِتَٰبُ"));
        assert!(is_fully_marked("قَالُوا"));
        assert!(is_fully_marked("فِي"));
        assert!(!is_fully_marked("الكِتابِ"));
        assert!(!is_fully_marked("كِتَاب"));
        assert!(!is_fully_marked("قالوا"));
    }

    #[test]
    fn sukun_opens_before_hamzat_al_wasl() {
        assert_eq!(join_to_wasla("مِنْ", "الْبَيْتِ"), "مِنَ");
        assert_eq!(join_to_wasla("قَالَتْ", "الْمَرْأَةُ"), "قَالَتِ");
        assert_eq!(join_to_wasla("هُمْ", "الْقَوْمُ"), "هُمُ");
        assert_eq!(join_to_wasla("مِنْ", "أَهْلِ"), "مِنْ");
    }
}
