# Changelog

All notable changes to **Poppy** are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Removed
- **Seven languages**: `he`, `hi`, `bn`, `pa`, `sd`, `tr` and `az` were removed from the engine, pipeline, packs, apps and CI. Poppy now targets exactly `de`, `en`, `ar`, `fa` and `ur`; the golden oracle holds their 51 cases, unedited.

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
  - German recursive CharSplit + *Fugenlaute* compounding, separable verbs, umlaut/ablaut, and derivation.
  - English irregulars and multi-affix derivational peeling with orthographic restoration.
  - Arabic 3-part CAMeL-style prefix × stem × suffix segmentation with O(1) `AB`/`BC`/`AC` compatibility bitsets, root/pattern extraction, and broken plurals.
  - Persian `ك/ي → ک/ی` normalization, `ZWNJ` tolerance/restoration, enclitics, ezafe, and light-verb MWE detection.
  - Urdu direct/oblique/vocative inflections, explicit kasra *ezafe*, causative/demonym derivation, and conservative Nastaliq space-omission splitting.
  - Script detection and Arabic/Persian/Urdu context disambiguation with multi-language fallback.
- **UniFFI Cross-Platform Bridge (`crates/morph-uniffi/`)** and **Headless CLI (`crates/morph-cli/`)**.
- **macOS Menu-Bar App (`apps/macos/`)**: Global hotkey (`⌘⇧D`), `AXUIElement` + pasteboard fallback capture, floating `NSPanel`, and BiDi-isolated RTL/LTR morpheme chips.
- **Android App (`apps/android/`)**: Zero-permission `ACTION_PROCESS_TEXT` Jetpack Compose bottom sheet with BiDi-isolated morpheme chips and offline pack storage.
- **Verification**: 50/50 golden test oracle passing across all 5 languages at 20–77 µs Criterion benchmark latency.
