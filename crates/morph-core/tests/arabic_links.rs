//! Arabic sentence links, through the call the apps make (`SPEC.md §10.8`).

use std::path::Path;

use morph_core::schema::SentenceAnalysisResponse;
use morph_core::Engine;

fn analyze(text: &str) -> SentenceAnalysisResponse {
    let packs = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packs");
    let engine = Engine::open(&packs).expect("packs must be built");
    engine.analyze_sentence(text, None, 3).unwrap()
}

/// `(head word, role)` per word; a main word is its own head.
fn links(text: &str) -> Vec<(u32, String)> {
    let tokens = analyze(text).tokens.into_iter();
    tokens
        .map(|t| t.syntax.expect("every word is linked"))
        .map(|s| (s.head, s.relation))
        .collect()
}

#[test]
fn a_verse_is_linked_with_or_without_vowels() {
    let expected: Vec<(u32, String)> = [
        (0, "root"),
        (0, "irab:poss"),
        (1, "irab:adj"),
        (1, "irab:adj"),
    ]
    .map(|(head, role)| (head, role.to_string()))
    .to_vec();
    assert_eq!(links("بِسْمِ ٱللَّهِ ٱلرَّحْمَٰنِ ٱلرَّحِيمِ"), expected);
    assert_eq!(links("بسم الله الرحمن الرحيم"), expected);
}

#[test]
fn the_vocative_may_be_typed_apart() {
    assert!(!links("يا أيها الناس اعبدوا ربكم الذي خلقكم").is_empty());
}

#[test]
fn modern_prose_gets_no_links() {
    let answer = analyze("أعلنت الحكومة اليوم خطة جديدة لدعم الاقتصاد الوطني");
    assert!(answer.tokens.iter().all(|t| t.syntax.is_none()));
    assert!(answer.tokens.iter().any(|t| t.vocalization.is_some()));
}

#[test]
fn phrases_name_who_does_what() {
    let answer = analyze("إِيَّاكَ نَعْبُدُ وَإِيَّاكَ نَسْتَعِينُ");
    let labels: Vec<&str> = answer.phrases.iter().map(|p| p.label.as_str()).collect();
    assert_eq!(
        labels,
        [
            "Object (\u{2068}مفعول به\u{2069})",
            "Verb (\u{2068}فعل\u{2069})",
            "Object (\u{2068}مفعول به\u{2069})",
            "Verb (\u{2068}فعل\u{2069})"
        ]
    );
    // Every linked word is in exactly one phrase, in reading order.
    let answer = analyze("Der Lehrer, den die Schüler lieben, liest ein Buch.");
    let covered: Vec<u32> = answer
        .phrases
        .iter()
        .flat_map(|p| p.first_token..=p.last_token)
        .collect();
    assert_eq!(covered, (0..9).collect::<Vec<u32>>());
    assert_eq!(
        answer.phrases[1].clause_label,
        "Describes \u{2068}Lehrer\u{2069}"
    );
}
