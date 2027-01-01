//! Vowels for whole Arabic sentences, through the call the apps make (`SPEC.md §4.5`).

use std::path::Path;

use morph_core::normalize::strip_arabic_diacritics;
use morph_core::schema::{Language, PartOfSpeech, SentenceAnalysisResponse};
use morph_core::Engine;
use unicode_normalization::UnicodeNormalization;

fn analyze(text: &str) -> SentenceAnalysisResponse {
    let packs = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packs");
    let engine = Engine::open(&packs).expect("packs must be built");
    engine.analyze_sentence_with_vowels(text, None, 3).unwrap()
}

fn vowelled(text: &str) -> String {
    let words: Vec<String> = analyze(text)
        .tokens
        .into_iter()
        .map(|t| t.vocalization.map_or(t.surface, |v| v.text))
        .collect();
    words.join(" ").nfc().collect()
}

fn nfc(text: &str) -> String {
    text.nfc().collect()
}

#[test]
fn case_and_mood_follow_the_sentence() {
    assert_eq!(vowelled("لن يذهب أحد"), nfc("لَنْ يَذْهَبَ أَحَدٌ"));
    assert_eq!(
        vowelled("قالت المرأة إن الطلاب لم يكتبوا الدرس"),
        nfc("قَالَتِ الْمَرْأَةُ إِنَّ الطُّلَّابَ لَمْ يَكْتُبُوا الدَّرْسَ")
    );
}

#[test]
fn the_first_reading_agrees_with_the_vowels() {
    let answer = analyze("كتب الطالب الرسالة إلى المعلم");
    let verb = &answer.tokens[0];
    assert_eq!(verb.parses[0].pos, PartOfSpeech::Verb);
    for token in &answer.tokens {
        let shown = &token.vocalization.as_ref().unwrap().text;
        assert_eq!(token.parses[0].vocalized.as_ref(), Some(shown));
        assert_eq!(strip_arabic_diacritics(shown), token.surface);
        assert_eq!(token.parses[0].rank, 1);
    }
}

#[test]
fn typed_marks_are_kept() {
    let answer = analyze("قرأت الكِتابِ");
    let word = answer.tokens[1].vocalization.as_ref().unwrap();
    assert_eq!(nfc(&word.text), nfc("الْكِتَابِ"));
}

#[test]
fn other_languages_get_no_vowels() {
    let answer = analyze("Der Mann liest das Buch.");
    assert_eq!(answer.dominant_language, Some(Language::De));
    assert!(answer.tokens.iter().all(|t| t.vocalization.is_none()));
}

#[test]
fn the_quran_is_never_respelled() {
    let verse = "ذَٰلِكَ ٱلْكِتَٰبُ لَا رَيْبَ ۛ فِيهِ ۛ هُدًى لِّلْمُتَّقِينَ";
    let answer = analyze(verse);
    for token in &answer.tokens {
        let shown = token.vocalization.as_ref().unwrap();
        assert_eq!(shown.text, token.surface);
        assert!(!shown.uncertain);
    }
    let verse = "يَٰٓأَيُّهَا ٱلنَّاسُ ٱعْبُدُوا۟ رَبَّكُمُ ٱلَّذِى خَلَقَكُمْ وَٱلَّذِينَ مِن قَبْلِكُمْ";
    assert_eq!(vowelled(verse), nfc(verse));
    let calling = &analyze(verse).tokens[0].parses[0];
    assert_eq!(calling.morphemes[0].gloss, "O (calling)");
    // "the Book", not "the books" (كتب), which plain letter lookup finds.
    assert_eq!(answer.tokens[1].parses[0].lemma, "كِتَاب");
}
