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

    // Running prose, not a repeated clause: a word that occurs twice is analyzed only once.
    let prose = "قالت المرأة إن الطلاب لم يكتبوا الدرس في بيت المعلم الذي زار المدينة أمس مع أخيه \
        الصغير وكان الجو جميلا والشوارع مزدحمة بالناس الذين خرجوا بعد صلاة العصر ليشتروا الخبز \
        والفاكهة من السوق القديم قرب النهر ثم عادوا إلى منازلهم قبل غروب الشمس وتحدثوا عن أخبار \
        الحرب والسلام وعن الملك الذي أرسل رسالة طويلة إلى وزيره يطلب منه أن يجمع العلماء والقضاة \
        في القصر ليبحثوا مسألة الضرائب الجديدة التي أثقلت كاهل الفلاحين والتجار فوصل الوزير صباحا \
        واستقبله الحراس عند الباب الكبير وسألوه هل حملت معك كتاب القانون فأجاب نعم حملته كله ولكن \
        صفحاته الأخيرة ضاعت أثناء الرحلة الشاقة عبر الصحراء حيث هبت عاصفة رملية شديدة أخافت الجمال \
        وأطفأت النيران فلم نستطع أن نرى الطريق حتى طلع الفجر وظهرت النجوم البعيدة \
        فوق الجبال العالية فشكرنا الله على السلامة وواصلنا السير نحو العاصمة حيث ينتظرنا الأصدقاء";
    let long_ar = prose
        .split_whitespace()
        .take(128)
        .collect::<Vec<_>>()
        .join(" ");
    assert_eq!(long_ar.split_whitespace().count(), 128);
    group.bench_function("ar_sentence_128_tokens_vowels", |b| {
        b.iter(|| {
            engine
                .analyze_sentence(black_box(&long_ar), Some(Language::Ar), 3)
                .unwrap()
        })
    });

    // The longest verse of the Quran (2:282): vowels and sentence links together.
    let verse = "يَٰٓأَيُّهَا ٱلَّذِينَ ءَامَنُوٓا۟ إِذَا تَدَايَنتُم بِدَيْنٍ إِلَىٰٓ أَجَلٍ مُّسَمًّى فَٱكْتُبُوهُ وَلْيَكْتُب بَّيْنَكُمْ \
        كَاتِبٌۢ بِٱلْعَدْلِ وَلَا يَأْبَ كَاتِبٌ أَن يَكْتُبَ كَمَا عَلَّمَهُ ٱللَّهُ فَلْيَكْتُبْ وَلْيُمْلِلِ \
        ٱلَّذِى عَلَيْهِ ٱلْحَقُّ وَلْيَتَّقِ ٱللَّهَ رَبَّهُۥ وَلَا يَبْخَسْ مِنْهُ شَيْـًٔا فَإِن كَانَ \
        ٱلَّذِى عَلَيْهِ ٱلْحَقُّ سَفِيهًا أَوْ ضَعِيفًا أَوْ لَا يَسْتَطِيعُ أَن يُمِلَّ هُوَ \
        فَلْيُمْلِلْ وَلِيُّهُۥ بِٱلْعَدْلِ وَٱسْتَشْهِدُوا۟ شَهِيدَيْنِ مِن رِّجَالِكُمْ فَإِن لَّمْ يَكُونَا رَجُلَيْنِ فَرَجُلٌ \
        وَٱمْرَأَتَانِ مِمَّن تَرْضَوْنَ مِنَ ٱلشُّهَدَآءِ أَن تَضِلَّ إِحْدَىٰهُمَا فَتُذَكِّرَ إِحْدَىٰهُمَا ٱلْأُخْرَىٰ وَلَا \
        يَأْبَ ٱلشُّهَدَآءُ إِذَا مَا دُعُوا۟ وَلَا تَسْـَٔمُوٓا۟ أَن تَكْتُبُوهُ صَغِيرًا أَوْ كَبِيرًا \
        إِلَىٰٓ أَجَلِهِۦ ذَٰلِكُمْ أَقْسَطُ عِندَ ٱللَّهِ وَأَقْوَمُ لِلشَّهَٰدَةِ وَأَدْنَىٰٓ أَلَّا تَرْتَابُوٓا۟ إِلَّآ \
        أَن تَكُونَ تِجَٰرَةً حَاضِرَةً تُدِيرُونَهَا بَيْنَكُمْ فَلَيْسَ عَلَيْكُمْ جُنَاحٌ أَلَّا تَكْتُبُوهَا وَأَشْهِدُوٓا۟ \
        إِذَا تَبَايَعْتُمْ وَلَا يُضَآرَّ كَاتِبٌ وَلَا شَهِيدٌ وَإِن تَفْعَلُوا۟ فَإِنَّهُۥ فُسُوقٌۢ بِكُمْ \
        وَٱتَّقُوا۟ ٱللَّهَ وَيُعَلِّمُكُمُ ٱللَّهُ وَٱللَّهُ بِكُلِّ شَىْءٍ عَلِيمٌ";
    group.bench_function("ar_verse_128_tokens_links", |b| {
        b.iter(|| {
            engine
                .analyze_sentence(black_box(verse), Some(Language::Ar), 3)
                .unwrap()
        })
    });

    // English and Persian with sentence links; prose again, so words rarely repeat.
    let en = "When the old captain returned from his last voyage across the northern sea he found \
        that every house along the narrow street had been sold to strangers who neither knew his name \
        nor cared about the stories which sailors used to tell in winter beside a warm kitchen fire \
        so he walked slowly towards the harbour where three small boats were waiting for better \
        weather and asked a young fisherman whether anybody still remembered the great storm that had \
        destroyed half the town many years before because his brother had disappeared on that terrible \
        night leaving behind only an empty coat and one unfinished letter to their mother but nobody \
        could answer him except a quiet woman mending nets near the wall who said she kept something \
        under her bed which he ought to read alone before the ship sailed again at dawn and took \
        its last passengers away";
    let fa = "پیرمرد دانشمند پس از سال‌ها سفر در سرزمین‌های دور به شهر کوچک خود بازگشت و دید که \
        خانه‌های قدیمی کوچه را ویران کرده‌اند و مردمی تازه در آنجا زندگی می‌کنند که نه نام او را \
        می‌دانستند و نه داستان‌هایی را که مادران در شب‌های زمستان برای کودکان می‌گفتند پس آرام به \
        سوی بازار رفت تا از دوست جوانش بپرسد آیا کسی هنوز کتابخانه بزرگ مسجد را به یاد دارد زیرا \
        برادرش نامه‌ای مهم میان برگ‌های یک کتاب پنهان کرده بود اما هیچکس پاسخی نداد جز زنی خاموش \
        که کنار دیوار فرش می‌بافت و گفت من آن کتاب را سال گذشته از دست فروشنده‌ای خریدم و هرگز \
        نتوانستم خط عجیب آن را بخوانم اگر بخواهی فردا صبح آن را با خود می‌آورم تا شاید تو \
        معنای این کلمات را روشن کنی و راز آن برادر گمشده سرانجام پس از این همه انتظار تلخ برای \
        همه مردم شهر آشکار شود و دل پیر تو نیز آرام گیرد";
    for (name, text, language) in [
        ("en_sentence_links", en, Language::En),
        ("fa_sentence_links", fa, Language::Fa),
    ] {
        let words: Vec<_> = text.split_whitespace().take(128).collect();
        assert_eq!(words.len(), 128, "{name}");
        let text = words.join(" ");
        group.bench_function(name, |b| {
            b.iter(|| {
                engine
                    .analyze_sentence(black_box(&text), Some(language), 3)
                    .unwrap()
            })
        });
    }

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
            lexical: Default::default(),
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
