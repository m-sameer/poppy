//! Runs `tests/scholar_tests.json`: the first reading must be the right one, with the right
//! evidence label and a named source.

use std::path::Path;

use morph_core::schema::{CandidateParse, Evidence, Language};
use morph_core::Engine;
use serde::Deserialize;
use unicode_normalization::UnicodeNormalization;

#[derive(Deserialize)]
struct Suite {
    cases: Vec<Case>,
}

#[derive(Deserialize)]
struct Case {
    id: String,
    language: Language,
    surface: String,
    expect: Expect,
}

#[derive(Deserialize)]
struct Expect {
    lemma: String,
    gloss_contains: String,
    evidence: Evidence,
    translit: Option<String>,
    tag: Option<String>,
}

/// Sources differ in whether shadda precedes its vowel; NFC makes the order canonical.
fn nfc(text: &str) -> String {
    text.nfc().collect()
}

fn root() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn open_engine() -> Engine {
    Engine::open(root().join("packs")).expect("compiled packs must be present")
}

fn parses(engine: &Engine, surface: &str, language: Language) -> Vec<CandidateParse> {
    engine
        .analyze(surface, Some(language), 10)
        .expect("analyze")
        .parses
}

#[test]
fn first_reading_matches_the_scholar_suite() {
    let raw = std::fs::read_to_string(root().join("tests/scholar_tests.json")).expect("suite");
    let suite: Suite = serde_json::from_str(&raw).expect("valid suite");
    let engine = open_engine();
    let mut failures = Vec::new();
    for case in &suite.cases {
        let found = parses(&engine, &case.surface, case.language);
        let want = &case.expect;
        let ok = found.first().is_some_and(|top| {
            nfc(&top.lemma) == nfc(&want.lemma)
                && top.gloss.contains(&want.gloss_contains)
                && top.evidence == want.evidence
                && !top.sources.is_empty()
                && (want.translit.is_none() || top.translit == want.translit)
                && want
                    .tag
                    .as_ref()
                    .is_none_or(|tag| top.unimorph_tags.contains(tag))
        });
        if !ok {
            let got = found.first().map(|p| {
                (
                    &p.lemma,
                    &p.gloss,
                    p.evidence,
                    &p.translit,
                    &p.unimorph_tags,
                )
            });
            failures.push(format!("{} {}: got {got:?}", case.id, case.surface));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn contradicted_readings_stay_visible() {
    let engine = open_engine();
    let found = parses(&engine, "عِلْم", Language::Ar);
    assert!(found.iter().any(|p| p.lemma == "عَلَم"));
}

#[test]
fn a_typed_ta_marbuta_is_never_read_as_a_pronoun() {
    let engine = open_engine();
    let typed = parses(&engine, "مدرسة", Language::Ar);
    assert!(!typed.is_empty());
    assert!(typed
        .iter()
        .all(|p| !p.unimorph_tags.iter().any(|t| t == "PSS3MS")));
    let undotted = parses(&engine, "مدرسه", Language::Ar);
    assert!(undotted.iter().any(|p| p.lemma == "مَدْرَسَة"));
    assert!(undotted
        .iter()
        .any(|p| p.unimorph_tags.iter().any(|t| t == "PSS3MS")));
}

#[test]
fn a_kasra_inside_a_listed_urdu_word_is_not_ezafe() {
    let engine = open_engine();
    for word in ["عِلْم", "مِلّت", "حاضِر"] {
        let found = parses(&engine, word, Language::Ur);
        assert!(!found.is_empty(), "{word}");
        assert!(
            found
                .iter()
                .all(|p| !p.unimorph_tags.iter().any(|t| t == "EZ")),
            "{word}"
        );
    }
}

/// Without vowels or context, the everyday reading comes first (`SPEC.md §4.2`).
#[test]
fn unmarked_arabic_puts_the_common_reading_first() {
    let engine = open_engine();
    for (word, lemma, gloss) in [
        ("أكتب", "كَتَبَ", "write"),
        ("من", "مِنْ", "from"),
        ("على", "عَلَى", "on"),
        ("كان", "كَانَ", "be"),
        ("هو", "هُوَ", "he"),
        ("وقال", "قَالَ", "say"),
        ("الكتاب", "كِتَاب", "book"),
    ] {
        let found = parses(&engine, word, Language::Ar);
        assert_eq!(nfc(&found[0].lemma), nfc(lemma), "{word}");
        assert!(found[0].gloss.contains(gloss), "{word}: {}", found[0].gloss);
        assert!(found.iter().all(|p| !p.lemma.contains('_')), "{word}");
    }
}

/// A word's own ة is not an added ending, and rare forms of other words stay behind it.
#[test]
fn a_feminine_noun_comes_before_feminine_forms_of_other_words() {
    let engine = open_engine();
    let found = parses(&engine, "مقدمة", Language::Ar);
    assert_eq!(nfc(&found[0].lemma), nfc("مُقَدِّمَة"));
    assert!(
        found[0].gloss.contains("introduction"),
        "{}",
        found[0].gloss
    );
}

/// The usual meaning comes first and is not cut off (`SPEC.md §4.2`).
#[test]
fn the_usual_meaning_of_an_arabic_word_comes_first() {
    let engine = open_engine();
    for (word, meanings) in [
        ("عِلْم", ["science", "knowledge"].as_slice()),
        ("وَجْه", &["face"]),
        ("يَوْم", &["day"]),
        ("حَقّ", &["right", "truth"]),
    ] {
        let gloss = &parses(&engine, word, Language::Ar)[0].gloss;
        assert!(
            meanings.iter().any(|m| gloss.starts_with(m)),
            "{word}: {gloss}"
        );
    }
}
