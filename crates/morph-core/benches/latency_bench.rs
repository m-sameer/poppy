use std::path::Path;

use criterion::{black_box, criterion_group, criterion_main, Criterion};
use morph_core::schema::Language;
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

    group.finish();
}

criterion_group!(benches, bench_queries);
criterion_main!(benches);
