use std::path::Path;

use morph_core::schema::{Language, MorphError, MorphemeType, PartOfSpeech, Script};
use morph_core::Engine;

fn open_test_engine() -> Engine {
    let packs_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packs");
    Engine::open(&packs_dir).expect("packs/de.pack and packs/ar.pack must be present")
}

#[test]
fn open_nonexistent_packs_dir_returns_pack_not_found() {
    let err = match Engine::open("/nonexistent/poppy/packs") {
        Ok(_) => panic!("expected PackNotFound error"),
        Err(e) => e,
    };
    assert!(matches!(err, MorphError::PackNotFound { .. }));
}

#[test]
fn loaded_packs_reports_all_five_languages_with_licenses() {
    let engine = open_test_engine();
    let packs = engine.loaded_packs();
    let langs: Vec<Language> = packs.iter().map(|p| p.language).collect();
    for expected in [
        Language::De,
        Language::En,
        Language::Ar,
        Language::Fa,
        Language::Ur,
    ] {
        assert!(langs.contains(&expected), "missing pack for {:?}", expected);
    }
    for p in packs {
        assert_eq!(p.schema_version, "1.2.0");
        assert!(!p.licenses_summary.is_empty());
        assert!(p.size_bytes > 0);
        assert!(p.size_bytes < 40 * 1024 * 1024);
    }
}

#[test]
fn auto_routes_german_and_arabic_without_language_hint() {
    let engine = open_test_engine();

    let de_resp = engine
        .analyze("Arbeitsvertragsrecht", None, 5)
        .expect("de analyze");
    assert_eq!(de_resp.detected_script, Script::Latin);
    assert_eq!(de_resp.parses[0].language, Language::De);
    assert_eq!(de_resp.parses[0].morphemes.len(), 5);

    let ar_resp = engine.analyze("وبكتابهم", None, 5).expect("ar analyze");
    assert_eq!(ar_resp.detected_script, Script::Arabic);
    assert_eq!(ar_resp.parses[0].language, Language::Ar);
}

#[test]
fn utf8_and_utf16_spans_are_valid_for_multibyte_german_and_arabic() {
    let engine = open_test_engine();

    let de = engine
        .analyze("Straßenverkehrsordnung", Some(Language::De), 5)
        .expect("de analyze");
    let parse = &de.parses[0];
    let norm = &de.normalized_surface;
    let total_utf16 = norm.encode_utf16().count() as u32;
    for m in &parse.morphemes {
        let sp = m.span.expect("span present");
        assert!(sp.byte_start <= sp.byte_end);
        assert!(sp.byte_end as usize <= norm.len());
        assert!(sp.utf16_start <= sp.utf16_end);
        assert!(sp.utf16_end <= total_utf16);
    }

    let ar = engine
        .analyze("وبكتابهم", Some(Language::Ar), 5)
        .expect("ar analyze");
    let ar_parse = ar
        .parses
        .iter()
        .find(|p| p.lemma_unvocalized.as_deref() == Some("كتاب"))
        .expect("kitab parse present");
    let root_chip = ar_parse
        .morphemes
        .iter()
        .find(|m| m.morpheme_type == MorphemeType::Root)
        .expect("root chip");
    let pat_chip = ar_parse
        .morphemes
        .iter()
        .find(|m| m.morpheme_type == MorphemeType::Pattern)
        .expect("pattern chip");
    assert!(root_chip.is_non_concatenative);
    assert!(pat_chip.is_non_concatenative);
    assert_eq!(root_chip.span, pat_chip.span);
}

#[test]
fn arabic_ambiguous_ktb_returns_both_broken_plural_and_verb() {
    let engine = open_test_engine();
    let resp = engine
        .analyze("كتب", Some(Language::Ar), 10)
        .expect("ar ktb");
    let has_broken_plural = resp.parses.iter().any(|p| {
        p.lemma_unvocalized.as_deref() == Some("كتاب")
            && p.notes.as_deref() == Some("Broken plural")
    });
    let has_verb = resp
        .parses
        .iter()
        .any(|p| p.lemma_unvocalized.as_deref() == Some("كتب"));
    assert!(has_broken_plural, "expected broken plural kitab in top-k");
    assert!(has_verb, "expected verb kataba in top-k");
}

#[test]
fn auto_disambiguates_arabic_persian_and_urdu_with_context_and_fallback() {
    let engine = open_test_engine();

    // Urdu-exclusive codepoints immediately route to Urdu
    let ur = engine
        .analyze_with_context("لڑکوں", "لڑکوں نے کتاب پڑھی۔", None, None, 5)
        .expect("ur auto");
    assert_eq!(ur.detected_script, Script::Arabic);
    assert_eq!(ur.language_candidates[0].language, Language::Ur);
    assert_eq!(ur.parses[0].language, Language::Ur);

    // Persian context + ZWNJ routes to Persian
    let fa = engine
        .analyze_with_context(
            "نمی‌توانستم",
            "بدون فرهنگ لغت نمی‌توانستم متن را بخوانم.",
            None,
            None,
            5,
        )
        .expect("fa auto");
    assert_eq!(fa.detected_script, Script::Arabic);
    assert_eq!(fa.language_candidates[0].language, Language::Fa);
    assert_eq!(fa.parses[0].language, Language::Fa);

    // Ambiguous Perso-Arabic loanword 'کتاب' without context triggers multi-language fallback
    let ambig = engine.analyze("کتاب", None, 10).expect("ambig kitab");
    assert_eq!(ambig.detected_script, Script::Arabic);
    let langs_returned: std::collections::HashSet<Language> =
        ambig.parses.iter().map(|p| p.language).collect();
    assert!(
        langs_returned.contains(&Language::Fa) && langs_returned.contains(&Language::Ur),
        "expected both FA and UR parses for isolated کتاب, got {:?}",
        langs_returned
    );
}

/// An app updated from 0.2.0 still has packs on disk for languages Poppy has since dropped.
#[test]
fn packs_for_unsupported_languages_are_skipped_not_fatal() {
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packs/ur.pack");
    let root = std::env::temp_dir().join(format!("poppy-old-packs-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("ur.pack")).unwrap();
    std::fs::create_dir_all(root.join("he.pack")).unwrap();
    for file in std::fs::read_dir(&source).unwrap().flatten() {
        std::fs::copy(file.path(), root.join("ur.pack").join(file.file_name())).unwrap();
    }
    let opened = Engine::open(&root).map(|e| (e.loaded_packs().len(), e.skipped_packs().to_vec()));

    // A supported language with a broken pack must still fail loudly.
    std::fs::create_dir_all(root.join("fa.pack")).unwrap();
    let broken = Engine::open(&root).is_err();
    std::fs::remove_dir_all(&root).unwrap();

    assert_eq!(opened.unwrap(), (1, vec!["he.pack".to_string()]));
    assert!(broken);
}

#[test]
fn linked_articles_read_as_articles() {
    let engine = open_test_engine();
    let sentence = engine
        .analyze_sentence(
            "Die Autorin erklärt die moderne Sprachwissenschaft",
            Some(Language::De),
            5,
        )
        .expect("analyze");
    for token in sentence
        .tokens
        .iter()
        .filter(|t| t.syntax.as_ref().is_some_and(|s| s.relation == "det"))
    {
        assert_eq!(token.parses[0].pos, PartOfSpeech::Det, "{}", token.surface);
        assert_eq!(token.parses[0].rank, 1);
    }
}

#[test]
fn german_parts_are_real_words() {
    let engine = open_test_engine();
    for (word, parts) in [
        ("Sprachwissenschaft", vec!["Sprach", "wissen", "schaft"]),
        ("Leidenschaft", vec!["Leiden", "schaft"]),
        ("gingen", vec!["gingen"]),
        ("Mitternacht", vec!["Mitternacht"]),
    ] {
        let response = engine
            .analyze(word, Some(Language::De), 5)
            .expect("analyze");
        let got: Vec<&str> = response.parses[0]
            .morphemes
            .iter()
            .map(|m| m.surface.as_str())
            .collect();
        assert_eq!(got, parts, "{word}");
    }
}

#[test]
fn classical_dictionaries_explain_the_root_of_an_arabic_word() {
    let engine = open_test_engine();
    let response = engine
        .analyze("وبكتابهم", Some(Language::Ar), 5)
        .expect("analyze ar");
    let root = response.parses[0].root.as_deref().expect("root");
    let articles = engine.classical_articles(root).expect("articles");
    let titles: Vec<&str> = articles.iter().map(|a| a.title.as_str()).collect();
    assert_eq!(
        titles,
        ["Maqāyīs al-Lugha", "al-Ṣiḥāḥ", "Mufradāt Alfāẓ al-Qurʾān"]
    );
    for article in &articles {
        assert!(article.text.chars().count() > 200, "{}", article.title);
        assert!(!article.text.contains("[["), "{}", article.title);
    }
    assert!(engine.classical_articles("ء-ء-ء").expect("none").is_empty());
}
