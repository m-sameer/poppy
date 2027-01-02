# Changelog

All notable changes to **Poppy** are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added

- **Choose which dictionaries appear under a word**, in Settings on the Mac. The others stay installed.
- **45 more Arabic dictionaries to download on the Mac**: Lisān al-ʿArab, Tāj al-ʿArūs, al-Qāmūs al-Muḥīṭ, Kitāb al-ʿAyn, Tahdhīb al-Lugha, al-Muḥkam, Shams al-ʿUlūm, dictionaries of Hadith, law, technical terms and places, and Salmoné's Arabic-English dictionary. Each opens at the word or its root.

### Changed

- **New logo**: a poppy whose lower petals are an open book.
- Arabic in dictionary entries is set in Amiri and reads from the right. Long articles open with their beginning.
- **Arabic vowels come from Ichkil**, a model by Maaouia BenHamed. On classical texts 4.6% of words have a wrong vowel (was 7.8%), on modern news 10.6% (was 26.9%). Names and other words missing from the dictionary are vowelled too. It works offline, on every platform, and the Arabic pack is 1 MB smaller.
- The apps no longer alter the vowels the engine chose, which had been making them worse.
- The apps use the colours of shamela.ws: parchment, brown and maroon, in light and dark.
- The lookup popup no longer lists Arabic attachment ambiguities.
- **No size limit on language packs** (formerly 40 MB). Word origins and example sentences are no longer cut to fit: English has 87,573 origins (was 14,617) and 91,401 examples (was 22,668); German has 66,750 (was 20,953) and 16,928 (was 8,694). The English pack grows from 39 to 61 MB, the German one from 39 to 45 MB.

## [0.4.1] - 2026-12-25

### Fixed

- English words that are also a form of another word keep their own meaning. In 0.4.0 `people`, `better` and others had lost it.
- English forms open on the word they belong to (`years`, `asked`, `things`), and everyday words on their main entry (`duck`, `bear`).
- Persian nouns and adjectives that look like a past tense open as nouns again (`مرد` "man", `شکست` "fracture"); where the verb is usual, it leads (`دید` "saw"). `کند` is "does", not "dug".
- Persian words in `ی` are split at the longest known word (`کمانی`: "bow", not "few").
- Arabic vowels are as accurate as in 0.3.1 again (7.74% of words wrong; 7.79% in 0.4.0).

### Changed

- Opening an Arabic word is faster.
- German and English packs hold more word origins or example sentences.

## [0.4.0] - 2026-12-25

### Added

- **Traditional grammar for Arabic words** (الصرف): under each word, how Arabic grammars describe it: verb family (`باب نَصَرَ يَنْصُرُ`), measure, root type, verbal noun, participles, command and prohibition, and on tap all fourteen persons. Nouns show their kind and broken plurals. CLI: `morph-cli sarf`.
- **Sentence links for English and Persian**: the sentence view now shows who does what in these languages too. On texts kept out of training 84% of links are right for English (80% with the right label) and 88% for Persian (84%). Uncertain ones are marked `?`; more than half of those were wrong.

### Changed

- **Licence: GNU GPL, version 3 or later**, for Poppy's own code. Releases up to 0.3.1 stay available under MIT OR Apache-2.0. Language packs keep the licences of their sources.

### Fixed

- Persian "he/she" past forms (`گفت`, `می‌کرد`), `هستند`, ezafe after `ا`/`و` (`جای`), "a, some" (`مدتی`, `کسانی`) and `زنان` had no entry.
- Everyday English words (`because`, `their`, `also`, `am`, `these`) had no entry, and common ones opened on a rare reading (`his` as the plural of "hi", `is` as a noun).
- Arabic measures are written as one word (`مَفْعَلَة`, formerly `مَفْعَل+َة`), and foreign words no longer show a garbled one.

## [0.3.1] - 2026-12-25

### Changed

- Long Arabic sentences are analyzed about 10% faster, with identical results.

### Fixed

- German possessives (`seiner`, `ihre`) are labelled as possessives in sentence links. The two training treebanks label them differently, and the parser had learned both.
- Golden case `de-sent-01`: `eines` is the object of `besuchen`, and `Seminare` depends on it (maintainer-approved). Both German treebanks annotate this construction that way, 840 times against 3. All 51 cases pass.

## [0.3.0] - 2026-12-25

### Added

- **Who does what, at a glance**: the sentence view shows each clause on its own line, with subject, verb, object and circumstances tinted, underlined and named. Tap a word to see curves to the words it is linked with, and its details below. For German, and for the Quran with the traditional terms (`مفعول به`).
- **Uncertain links are marked** with `?`. More than half of the marked links were wrong in testing.
- **Legible Arabic grammar terms**: they are set in Noto Sans Arabic.
- **Sentence links for the Quran**: 87% of links are right on chapters kept out of training, 80% with the right label. Other Arabic texts get none yet, because only about half would be right.
- **Quranic spelling**: words like `ٱلْكِتَٰبُ`, `ءَامَنَ` and `يَٰٓأَيُّهَا` are found, and printed vowels are kept exactly as they are.
- **Vowels for Arabic sentences, case endings included**: the sentence view shows `قَالَتِ الْمَرْأَةُ` for `قالت المرأة`, and each word opens on the reading it has there. On classical test texts 92% of words are fully right. Modern texts are weaker (noun and adjective case right 81% of the time). Doubtful words are grey and marked "Vowels uncertain".
- **Classical dictionaries for Arabic**: under each word, what Maqāyīs al-Lugha, al-Ṣiḥāḥ and Mufradāt Alfāẓ al-Qurʾān say about its root. Covers 93% of the Arabic words that have a root. CLI: `morph-cli root ك-ت-ب`.
- **Usual meanings first for Arabic**: 5,355 entries now start with the common English meaning (`علم` "science; knowledge", formerly "in view of the fact"), and common meanings are no longer cut off. `مقدمة` now means "preface; front part; introduction" before "lieutenant colonel".
- **Evidence labels and sources**: every reading says whether it is listed in a source, built by rule, or a guess, and names its datasets (CLI, macOS, Android, iOS).
- **Typed vowels count**: short vowels, sukun, shadda and Arabic hamza rank the matching reading first (`عِلْم` "knowledge", `عَلَم` "banner"; Persian `گِل` "clay", `گُل` "flower"). Contradicted readings stay visible.
- **Persian and Urdu homographs** with different etymologies are separate entries, with vocalization and romanization where Wiktionary has them. A final kasra (`کتابِ`) is read as ezafe.
- **Caution line under sentence diagrams** (macOS, Android): links are automatic and can be wrong.
- **Scholar test suite** (`tests/scholar_tests.json`), separate from the golden oracle.

### Changed

- **Fonts ship with the apps**: Amiri for Arabic, IranNastaliq for Persian, Gulzar for Urdu, with line heights that fit them.
- **Arabic readings are ranked by real word frequency** (CAMeL's corpus counts) instead of the number of Wiktionary senses. On held-out sentences the first reading is right 80% of the time, up from 53%; German scores 71% on the same sentences.
- **German sentence links retrained** on the word classes the app really has. Through the app, on held-out sentences, 82% of links are right (75% with the right label). The previous model scored about 50% in the app.
- German accuracy minimum `85 → 82`, now measured with the engine's inputs; `verify_pack` rejects accuracy measured on treebank word classes.
- Golden case `de-sent-01` now holds the treebank's hand-corrected analysis; it had pinned a parser's mistakes. The new parser reads `eines` differently, so the case fails.
- Pack schema `1.1.0 → 1.2.0`; older packs still load. Compact morpheme encoding makes room for etymologies and examples in the `de` and `en` packs.
- Guessed compounds and derivations no longer show a gloss that looks like a definition.

### Fixed

- German sentence links ignored part of the spelling of words with umlauts. Links right through the app rise from 82% to 83%.
- **Crash after updating from 0.2.0**: packs left on the device for removed languages are now skipped.
- **Common German words returned nothing** (`die`, `im`, `eine`, `zum`, `diese`).
- Arabic glosses of basic words described a fused form (`هُوَ` was "here he is", `فِي` "in+what/which").
- Arabic dictionary forms no longer show CAMeL's homograph numbers (`أَحَد_1`).
- **Arabic words ending in `ة` returned nothing** (`لغة`, `كلمة`, `ترجمة`): the lookup key did not match CAMeL's folded key.
- Urdu words with a vowel kasra (`مِلّت`) are no longer split as ezafe.
- Etymologies attach to the exact entry instead of the first one with the same spelling.

### Removed

- **Seven languages**: `he`, `hi`, `bn`, `pa`, `sd`, `tr` and `az` were removed from the engine, pipeline, packs, apps and CI. Poppy now targets exactly `de`, `en`, `ar`, `fa` and `ur`; the golden oracle holds their 51 cases.

## [0.2.0] - 2026-12-21

### Added

- **7 new languages (12 total)**: Hebrew (`he`), Hindi (`hi`), Bengali (`bn`), Punjabi (`pa`, dual-script Gurmukhi/Shahmukhi with surface-aware RTL), Sindhi (`sd`), Turkish (`tr`), and Azerbaijani (`az`) — each with a genuine FST/lexicon pack compiled from open datasets (Kaikki.org Wiktionary, Apertium, UniMorph) and a dedicated analyzer in `morph-core`. All packs verified `< 40 MB`.
- **Sentence-level analysis** (`crates/morph-core/src/tokenize.rs`): pure-Rust 7-script sentence splitter & word tokenizer with exact byte/UTF-16 span preservation, ZWNJ/ZWJ, ezafe, Hebrew maqaf/geresh/niqqud, Indic dandas and matras; exposed via `analyze_sentence` / `tokenize_sentence` UniFFI APIs and the Android `SentenceTokenRibbon` UI.
- **Etymology & literary examples** (pack schema 1.1.0): structured etymologies and literary example sentences extracted from cached Kaikki.org Wiktionary JSONL dumps by `data_pipeline/common/{etymology,examples,enrich_pack}.py`; backward compatible (1.0.0 packs load unchanged). Android `EtymologyCard` and `LiteraryExampleCard` UI.
- **Golden test oracle expanded 50 → 120 cases** (10 per language × 12 languages); the original 50 baseline cases are byte-identical to v0.1.0.
- **Android app**: Settings screen, Quick Guide, official pack downloader with SHA-256 verification (`PackDownloader`), vector adaptive launcher icons.
- **macOS app**: 12-language UI support (RTL for `he`/`sd`, Naskh typography for `sd`, matra line-height for `hi`/`bn`/`pa`, display names, settings round-trip).
- Open-source governance & community files (`LICENSE-MIT`, `LICENSE-APACHE`, `THIRD_PARTY_NOTICES.md`, `CONTRIBUTING.md`, `CODE_OF_CONDUCT.md`, `SECURITY.md`, `CITATION.cff`, issue/PR templates, Dependabot).
- User & contributor documentation guides under `docs/` (`install-macos.md`, `install-android.md`, `adding-a-language.md`, `pack-format.md`).
- F-Droid store metadata (`apps/android/fastlane/metadata/android/en-US/`) and reproducible APK configuration (`dependenciesInfo` disabled).
- GitHub Actions CI (`ci.yml`) and Release (`release.yml`) pipelines covering Rust, Python ETL, 12-pack build + `enrich_pack`, 120-case golden tests, macOS `.xcframework`/`.app`, and Android NDK `.so`/APK.

### Changed

- Pack schema `1.0.0 → 1.1.0` (etymology/literary-example tables; engine accepts both versions).
- Ranker: gender-aware dedup key — distinct paradigm cells (e.g. FEM.SG vs MASC.SG) no longer collapse, fixing clobbered parses while preserving case-syncretism collapsing.
- Arabic analyzer: colloquial negation enclitic `-ش` fallback.
- Hebrew analyzer: unaffixed standalone stems allowed; canonical UniMorph POS tags (`N`, `PRO`, …) across the `he` oracle cases.

### Performance

- Release-build latency gate: worst release sample ≈ 6.6 ms (`en: antidisestablishmentarianism`), well under the 20 ms p99 budget; median in the low single-digit milliseconds for typical tokens.
- Known regression (tracked for 0.2.1): heavy/ambiguous queries are slower than v0.1.0 (e.g. `ur_nastaliq_split` ≈ 40 µs → 1.27 ms, +3032%; `ambig_perso_arabic_kitab_no_hint` +1260%). Suspected cause: etymology/example hydration per candidate parse across multi-language fallback paths.

## [0.1.0] - 2026-12-20

### Added

- **Offline Python ETL (`data_pipeline/`)**: Reproducible pack builders and `< 40 MB` SHA-256 pack verifier for German (`de`), English (`en`), Arabic (`ar`), Persian (`fa`), and Urdu (`ur`).
- **Pure-Rust Morphological Core (`crates/morph-core/`)**:
  - German recursive CharSplit + _Fugenlaute_ compounding, separable verbs, umlaut/ablaut, and derivation.
  - English irregulars and multi-affix derivational peeling with orthographic restoration.
  - Arabic 3-part CAMeL-style prefix × stem × suffix segmentation with O(1) `AB`/`BC`/`AC` compatibility bitsets, root/pattern extraction, and broken plurals.
  - Persian `ك/ي → ک/ی` normalization, `ZWNJ` tolerance/restoration, enclitics, ezafe, and light-verb MWE detection.
  - Urdu direct/oblique/vocative inflections, explicit kasra _ezafe_, causative/demonym derivation, and conservative Nastaliq space-omission splitting.
  - Script detection and Arabic/Persian/Urdu context disambiguation with multi-language fallback.
- **UniFFI Cross-Platform Bridge (`crates/morph-uniffi/`)** and **Headless CLI (`crates/morph-cli/`)**.
- **macOS Menu-Bar App (`apps/macos/`)**: Global hotkey (`⌘⇧D`), `AXUIElement` + pasteboard fallback capture, floating `NSPanel`, and BiDi-isolated RTL/LTR morpheme chips.
- **Android App (`apps/android/`)**: Zero-permission `ACTION_PROCESS_TEXT` Jetpack Compose bottom sheet with BiDi-isolated morpheme chips and offline pack storage.
- **Verification**: 50/50 golden test oracle passing across all 5 languages at 20–77 µs Criterion benchmark latency.
