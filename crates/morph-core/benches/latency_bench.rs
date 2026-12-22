use std::path::Path;

use criterion::{black_box, criterion_group, criterion_main, Criterion};
use morph_core::pack::LoadedPack;
use morph_core::schema::Language;
use morph_core::syntax::model::TokenFeatures;
use morph_core::Engine;

fn bench_queries(c: &mut Criterion) {
    let packs_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packs");
    let engine = Engine::open(&packs_dir).expect("failed to open packs/");

    let mut group = c.benchmark_group("morph_core_queries");

    group.bench_function("de_compound_Arbeitsvertragsrecht", |b| {
        b.iter(|| {
            engine
                .analyze_with_context(
                    black_box("Arbeitsvertragsrecht"),
                    black_box("Das Arbeitsvertragsrecht regelt die Beziehungen."),
                    None,
                    Some(Language::De),
                    10,
                )
                .unwrap()
        })
    });

    group.bench_function("de_separable_aufgemacht", |b| {
        b.iter(|| {
            engine
                .analyze_with_context(
                    black_box("aufgemacht"),
                    black_box("Er hat das Fenster aufgemacht."),
                    None,
                    Some(Language::De),
                    10,
                )
                .unwrap()
        })
    });

    group.bench_function("de_derivation_Unabhaengigkeit", |b| {
        b.iter(|| {
            engine
                .analyze_with_context(
                    black_box("Unabhängigkeit"),
                    black_box("Das Land feiert seine Unabhängigkeit."),
                    None,
                    Some(Language::De),
                    10,
                )
                .unwrap()
        })
    });

    group.bench_function("ar_stacked_clitics_wbktabhm", |b| {
        b.iter(|| {
            engine
                .analyze_with_context(
                    black_box("وبكتابهم"),
                    black_box("قرأ الطلاب وبكتابهم الجديد."),
                    None,
                    Some(Language::Ar),
                    10,
                )
                .unwrap()
        })
    });

    group.bench_function("ar_ambiguous_ktb", |b| {
        b.iter(|| {
            engine
                .analyze_with_context(
                    black_box("كتب"),
                    black_box("اشترى ثلاث كتب من المكتبة."),
                    None,
                    Some(Language::Ar),
                    10,
                )
                .unwrap()
        })
    });

    group.bench_function("en_stacked_antidisestablishmentarianism", |b| {
        b.iter(|| {
            engine
                .analyze_with_context(
                    black_box("antidisestablishmentarianism"),
                    black_box("Historians debated antidisestablishmentarianism."),
                    None,
                    Some(Language::En),
                    10,
                )
                .unwrap()
        })
    });

    group.bench_function("fa_zwnj_enclitic_ketabhayeman", |b| {
        b.iter(|| {
            engine
                .analyze_with_context(
                    black_box("كتابهايمان"),
                    black_box("كتابهايمان را در كتابخانه گذاشتيم."),
                    None,
                    Some(Language::Fa),
                    10,
                )
                .unwrap()
        })
    });

    group.bench_function("ur_nastaliq_split_usne", |b| {
        b.iter(|| {
            engine
                .analyze_with_context(
                    black_box("اسنے"),
                    black_box("اسنے وقت پر کام مکمل کر لیا۔"),
                    None,
                    Some(Language::Ur),
                    10,
                )
                .unwrap()
        })
    });

    group.bench_function("ambig_perso_arabic_kitab_no_hint", |b| {
        b.iter(|| engine.analyze(black_box("کتاب"), None, 10).unwrap())
    });

    // 128-token German sentence (8x a 16-word clause, one sentence) — the
    // SPEC.md §3.2 syntax latency budget (<= 5 ms parse) plus the morph
    // front-end, held under the 10 ms CI guard (scripts/check_latency.py).
    // Note: exercises the int8 dependency parser only when packs/de.pack/
    // ships a syntax.bin component.
    let clause = "Der Mann liest das Buch im Garten und er spricht leise mit der Frau am Tisch ";
    let long_de: String = clause.repeat(8);
    assert_eq!(long_de.split_whitespace().count(), 128);
    group.bench_function("de_sentence_128_tokens_syntax", |b| {
        b.iter(|| {
            engine
                .analyze_sentence(black_box(&long_de), Some(Language::De), 3)
                .unwrap()
        })
    });

    group.finish();
}

/// Isolate the int8 parser cost (no morphological front-end) to check the
/// SPEC.md §3.2 <= 5 ms 128-token syntax budget on its own.
fn bench_syntax_only(c: &mut Criterion) {
    let packs_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packs");
    let pack = LoadedPack::open(&packs_dir.join("de.pack")).expect("open de.pack");
    let Some(model) = &pack.syntax else {
        eprintln!("de.pack has no syntax.bin; skipping syntax-only bench");
        return;
    };
    let clause = "Der Mann liest das Buch im Garten und er spricht leise mit der Frau am Tisch ";
    let long_de: String = clause.repeat(8);
    let surfaces: Vec<&str> = long_de.split_whitespace().collect();
    let toks: Vec<TokenFeatures> = surfaces
        .iter()
        .map(|s| TokenFeatures {
            surface: s,
            upos: None,
            tags: &[],
        })
        .collect();
    let feats = model.build_features(&toks);
    let mut group = c.benchmark_group("syntax_only");
    group.bench_function("de_features_parse_128", |b| {
        b.iter(|| black_box(model.parse_sentence(black_box(&toks))))
    });
    group.bench_function("de_parse_matrix_128", |b| {
        b.iter(|| black_box(model.parse_matrix(black_box(&feats))))
    });
    group.finish();
}

criterion_group!(benches, bench_queries, bench_syntax_only);
criterion_main!(benches);
