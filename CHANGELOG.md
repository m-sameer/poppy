# Changelog

All notable changes to **Poppy** are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added
- Open-source governance & community files (`LICENSE-MIT`, `LICENSE-APACHE`, `THIRD_PARTY_NOTICES.md`, `CONTRIBUTING.md`, `CODE_OF_CONDUCT.md`, `SECURITY.md`, `CITATION.cff`, issue/PR templates, Dependabot).
- User & contributor documentation guides under `docs/` (`install-macos.md`, `install-android.md`, `adding-a-language.md`, `pack-format.md`).
- F-Droid store metadata (`apps/android/fastlane/metadata/android/en-US/`) and reproducible APK configuration (`dependenciesInfo` disabled).
- GitHub Actions CI (`ci.yml`) and Release (`release.yml`) pipelines covering Rust, Python ETL, 50-case golden tests, macOS `.xcframework`/`.app`, and Android NDK `.so`/APK.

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
