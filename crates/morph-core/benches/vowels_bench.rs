//! Arabic sentences with their vowels. The apps ask for these in the background, after the
//! word itself is shown, so they are measured but not held to the limit for lookups
//! (`SPEC.md §4.5`).

use std::path::Path;

use criterion::{black_box, criterion_group, criterion_main, Criterion};
use morph_core::schema::Language;
use morph_core::Engine;

fn bench_vowels(c: &mut Criterion) {
    let packs_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packs");
    let engine = Engine::open(&packs_dir).expect("failed to open packs/");
    let prose = "قالت المرأة إن الطلاب لم يكتبوا الدرس في بيت المعلم الذي زار المدينة أمس مع أخيه \
        الصغير وكان الجو جميلا والشوارع مزدحمة بالناس الذين خرجوا بعد صلاة العصر ليشتروا الخبز \
        والفاكهة من السوق القديم قرب النهر ثم عادوا إلى منازلهم قبل غروب الشمس وتحدثوا عن أخبار \
        الحرب والسلام وعن الملك الذي أرسل رسالة طويلة إلى وزيره يطلب منه أن يجمع العلماء والقضاة \
        في القصر ليبحثوا مسألة الضرائب الجديدة التي أثقلت كاهل الفلاحين والتجار فوصل الوزير صباحا \
        واستقبله الحراس عند الباب الكبير وسألوه هل حملت معك كتاب القانون فأجاب نعم حملته كله ولكن \
        صفحاته الأخيرة ضاعت أثناء الرحلة الشاقة عبر الصحراء حيث هبت عاصفة رملية شديدة أخافت الجمال \
        وأطفأت النيران فلم نستطع أن نرى الطريق حتى طلع الفجر وظهرت النجوم البعيدة \
        فوق الجبال العالية فشكرنا الله على السلامة وواصلنا السير نحو العاصمة حيث ينتظرنا الأصدقاء";
    let words: Vec<&str> = prose.split_whitespace().collect();
    let mut group = c.benchmark_group("arabic_vowels");
    for count in [8, 24, 128] {
        let text = words[..count].join(" ");
        group.bench_function(format!("{count}_words"), |b| {
            b.iter(|| {
                engine
                    .analyze_sentence_with_vowels(black_box(&text), Some(Language::Ar), 3)
                    .unwrap()
            })
        });
    }
    group.finish();
}

criterion_group!(benches, bench_vowels);
criterion_main!(benches);
