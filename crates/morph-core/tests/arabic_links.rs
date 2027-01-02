//! Arabic sentence links, through the call the apps make (`SPEC.md §10.8`).

use std::path::Path;

use morph_core::schema::SentenceAnalysisResponse;
use morph_core::Engine;

fn analyze(text: &str) -> SentenceAnalysisResponse {
    let packs = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packs");
    let engine = Engine::open(&packs).expect("packs must be built");
    engine.analyze_sentence_with_vowels(text, None, 3).unwrap()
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
fn modern_prose_gets_links() {
    let answer = analyze("أعلنت الحكومة اليوم خطة جديدة لدعم الاقتصاد الوطني");
    assert!(answer.tokens.iter().all(|t| t.syntax.is_some()));
    assert!(answer.tokens.iter().any(|t| t.vocalization.is_some()));
    assert!(!answer.phrases.is_empty());

    let dp = analyze("اعتمدت على كتاب الطالب الكبير");
    assert!(dp.tokens.iter().all(|t| t.syntax.is_some()));
    assert!(!dp.phrases.is_empty());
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

#[test]
fn links_carry_what_the_details_show() {
    let answer = analyze("Ich hatte Gelegenheit, eines seiner Seminare zu besuchen.");
    let link = |i: usize| answer.tokens[i].syntax.as_ref().unwrap();
    assert_eq!(link(2).short_label, "object");
    assert_eq!(answer.tokens[2].after, ",");
    assert_eq!(answer.tokens[7].after, ".");
    assert!(link(2)
        .source
        .starts_with("Universal Dependencies: obj. Parser score "));
    assert!(link(2).source.contains("Trained on UD v2.14 German-GSD"));
    for i in 0..answer.tokens.len() {
        let confidence = link(i).confidence;
        assert!((0.0..=1.0).contains(&confidence));
        assert_eq!(link(i).uncertain, confidence < 0.7);
    }
    // The parser takes the wrong head here, and says that it is not sure.
    assert!(link(3).uncertain);
}
