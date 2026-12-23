<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/brand/poppy-header-dark.svg" />
    <source media="(prefers-color-scheme: light)" srcset="assets/brand/poppy-header-light.svg" />
    <img alt="Poppy — Offline morphology for 12 languages" src="assets/brand/poppy-header-light.svg" width="100%" />
  </picture>
</p>

<!--[[[cog
import sys; sys.path.insert(0, 'scripts')
from readme_gen import build_badges
print(build_badges())
]]]-->
<p align="center">
  <a href="https://github.com/m-sameer/poppy/actions/workflows/ci.yml"><img src="https://github.com/m-sameer/poppy/actions/workflows/ci.yml/badge.svg" alt="CI" /></a>
  <img src="https://img.shields.io/badge/languages-12-E63946" alt="12 languages" />
  <img src="https://img.shields.io/badge/offline-100%25-0F766E" alt="100% offline" />
  <img src="https://img.shields.io/badge/golden_tests-121-1D4ED8" alt="121 golden tests" />
</p>
<!--[[[end]]] (sum: HbpGEhqcgl)-->

**An offline-first, system-wide morphological popup dictionary for macOS and Android.**

Select any word in any app and see its full morphological breakdown—morphemes, lemmas, English glosses, **UniMorph 4.0** tags, and Semitic roots & patterns—in under a millisecond, with **zero network calls**.

<!--[[[cog
import sys; sys.path.insert(0, 'scripts')
from readme_gen import build_supported_langs
print(build_supported_langs())
]]]-->
Supports **Arabic** (`ar`), **Azerbaijani** (`az`), **Bengali** (`bn`), **German** (`de`), **English** (`en`), **Persian** (`fa`), **Hebrew** (`he`), **Hindi** (`hi`), **Punjabi** (`pa`), **Sindhi** (`sd`), **Turkish** (`tr`), and **Urdu** (`ur`).
<!--[[[end]]] (sum: F4NFJdkeT/)-->

---

## Highlights

- **100% Offline & Private** — Zero HTTP clients, zero cloud APIs, zero telemetry. Every lexicon and finite-state transducer lives locally on disk and is memory-mapped (`mmap`).
- **Sub-Millisecond Core Engine** — Written in pure Rust (`morph-core`), achieving **20–77 µs** per query in release benchmarks (well below the `< 20 ms` p99 budget).
- **Genuine Linguistic Analysis** — No toy regex stemmers or hardcoded lookup tables. Handles concatenative compounds, separable verbs, non-concatenative Arabic roots & patterns, Persian `ZWNJ` restoration and light verbs, and Urdu *ezafe* and Nastaliq space-omission splitting.
- **Native macOS & Android Shells** — Shared Rust core bridged via **UniFFI** to a SwiftUI/AppKit menu-bar floating popup on macOS (`⌘⇧D`) and a zero-permission `ACTION_PROCESS_TEXT` Jetpack Compose bottom sheet on Android.
- **Accessible & BiDi-Safe UI** — Morpheme chips follow target-language reading order (LTR for `de`/`en`, RTL for `ar`/`fa`/`ur`), wrap every surface span in Unicode BiDi isolates (`FSI`/`PDI`), stack Arabic `Root` + `Pattern` badges vertically, and use Nastaliq-friendly line heights for Urdu.
- **Compact, Licensed Data Packs** — Every compiled language pack is strictly `< 40 MB` on disk, verified by SHA-256 manifest, and cleanly separated from application code to respect copyleft/ShareAlike dataset licenses.

---

## What Poppy Analyzes

| Language | Example Input | Decomposition | Lemma & Gloss | UniMorph 4.0 Tags |
| :--- | :--- | :--- | :--- | :--- |
| **German (`de`)** | `Arbeitsvertragsrecht` | `Arbeit` + `-s-` + `vertrag` + `-s-` + `recht` | `Arbeitsvertragsrecht` — *employment contract law* | `N;NEUT;SG;NOM` |
| **German (`de`)** | `aufgemacht` | `auf-` + `ge-` + `mach` + `-t` | `aufmachen` — *to open* | `V;V.PTCP;PST` |
| **English (`en`)** | `antidisestablishmentarianism` | `anti-` + `dis-` + `establish` + `-ment` + `-arian` + `-ism` | `establish` — *to establish* | `N;SG` |
| **Arabic (`ar`)** | `وبكتابهم` | `و` + `ب` + `ك-ت-ب` / `فِعَال` + `هم` | `كِتَاب` — *book* | `N;MASC;SG;GEN;PSS3MP` |
| **Arabic (`ar`)** | `كتب` | `ك-ت-ب` / `فُعُل` *(broken plural)* & `فَعَل` *(Form I past)* | `كِتَاب` (*books*) & `كَتَبَ` (*wrote*) | `N;MASC;PL` / `V;PST;3;MASC;SG` |
| **Persian (`fa`)** | `كتابهايمان` | `کتاب` + `ها` + `ی` + `مان` *(Arabic `ك/ي` normalized, `ZWNJ` restored)* | `کتاب` — *book* | `N;PL;PSS1P` |
| **Persian (`fa`)** | `انجام` *(with context `داد`)* | `انجام` *(light-verb MWE detection)* | `انجام دادن` — *to perform / carry out* | `N;SG` |
| **Urdu (`ur`)** | `وزیرِاعظم` | `وزیر` + `ِ` *(ezafe)* + `اعظم` | `وزیرِاعظم` — *prime minister* | `N;MASC;SG;EZ` |
| **Urdu (`ur`)** | `اسنے` | `اس` + `نے` *(Nastaliq space-omission split)* | `وہ` / `یہ` — *he/she/this (ergative)* | `PRON;3;SG;OBL;ERG` |

---

## Architecture

Poppy enforces strict separation between build-time ETL, the shared Rust engine, the UniFFI bridge, and thin native UI shells:

```mermaid
flowchart LR
    subgraph ETL["Build-Time Python ETL (data_pipeline/)"]
        DS["Open-Source Datasets\nKaikki • UniMorph • DEMorphy\nCharSplit • CAMeL • Hazm • Apertium"]
        PY["Normalize • Extract • Verify"]
        PACK["packs/<lang>.pack/\nlexicon.db + *.fst + manifest.json"]
        DS --> PY --> PACK
    end

    subgraph CORE["Shared Rust Core (crates/)"]
        MC["morph-core\nScript & Context Disambiguation\nDE • EN • AR • FA • UR Analyzers"]
        UF["morph-uniffi\nUniFFI Proc-Macro API"]
        CLI["morph-cli\nInteractive CLI & Golden Runner"]
        PACK -->|mmap + read-only SQLite| MC
        MC --> UF
        MC --> CLI
    end

    subgraph SHELLS["Native OS Shells (apps/)"]
        MAC["macOS App (SwiftUI + AppKit)\nAXUIElement + Floating NSPanel"]
        AND["Android App (Kotlin + Compose)\nACTION_PROCESS_TEXT + BottomSheet"]
        UF -->|.xcframework| MAC
        UF -->|cargo-ndk .so| AND
    end
```

### Repository Structure

```text
poppy/
├── SPEC.md                 # Architecture, schema, BiDi UI rules, and licensing spec
├── ROADMAP.md              # 6-phase vertical-slice delivery plan
├── AGENTS.md               # Engineering & linguistic integrity rules
├── data_pipeline/          # Offline Python ETL builders & pack verifier (< 40 MB gate)
├── crates/
│   ├── morph-core/         # Pure-Rust morphological engine + Criterion benchmarks
│   ├── morph-uniffi/       # UniFFI Swift & Kotlin bridge
│   └── morph-cli/          # Headless CLI for lookup, pack inspection, and golden tests
├── apps/
│   ├── macos/              # macOS menu-bar app (AX capture, pasteboard fallback, NSPanel)
│   └── android/            # Android ACTION_PROCESS_TEXT Compose app
├── packs/                  # Compiled offline language packs (manifests & licenses tracked)
├── scripts/                # Cross-platform build & golden-test scripts
└── tests/
    └── golden_tests.json   # Immutable 50-case linguistic oracle (10 cases per language)
```

---

## Quick Start

### Install Prebuilt Releases

- **macOS (Homebrew)**:
  ```bash
  brew install --cask m-sameer/poppy/poppy
  brew install m-sameer/poppy/poppy-cli
  ```
- **Android & Offline Language Packs**: Download `Poppy-android-debug.apk` and `*.poppypack.zip` (`de`, `en`, `ar`, `fa`, `ur`) from [GitHub Releases](https://github.com/m-sameer/poppy/releases/latest) (verified with `SHA256SUMS.txt`).

### Prerequisites (Building from Source)

- **Rust** (1.80+ with `cargo`)
- **Python 3.11+** (for building offline language packs)
- **macOS build:** Xcode or Command Line Tools (`rustup target add aarch64-apple-darwin x86_64-apple-darwin`)
- **Android build:** Android SDK + NDK + `cargo-ndk` (`rustup target add aarch64-linux-android x86_64-linux-android`)

### 1. Build Offline Language Packs

Language pack binaries (`.db`, `.fst`) are gitignored and built reproducibly from pinned open-source datasets:

```bash
for lang in de en ar fa ur; do
  python3 -m data_pipeline.build_pack --lang "$lang"
  python3 -m data_pipeline.common.verify_pack "packs/${lang}.pack"
done
```

### 2. Query from the CLI

```bash
# Inspect loaded packs, sizes, and licenses
cargo run --release -p morph-cli -- info --packs ./packs

# Analyze words (with automatic script & language detection)
cargo run --release -p morph-cli -- analyze --packs ./packs "Arbeitsvertragsrecht"
cargo run --release -p morph-cli -- analyze --packs ./packs "وبكتابهم"
cargo run --release -p morph-cli -- analyze --packs ./packs "کتاب"
cargo run --release -p morph-cli -- analyze --packs ./packs --context "او این پژوهش را با دقت انجام داد." "انجام"
```

### 3. Run Tests & Benchmarks

```bash
# Python ETL & pack integrity tests
pytest data_pipeline/tests

# Rust formatting, linting, and unit/integration tests
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace

# 50-case linguistic golden oracle (de, en, ar, fa, ur)
./scripts/run-golden-tests.sh --langs de,en,ar,fa,ur

# Release-mode latency benchmarks
cargo bench -p morph-core
```

### 4. Build Native Apps

**macOS:**
```bash
./scripts/build-macos.sh
swift run --package-path apps/macos --build-system native PoppySmokeRunner
./scripts/bundle-macos-app.sh
```

**Android:**
```bash
./scripts/build-android.sh
cd apps/android && ANDROID_HOME="$HOME/Library/Android/sdk" ./gradlew assembleDebug testDebugUnitTest
```

---

## Performance & Pack Budgets

Measured locally on Apple Silicon (release builds):

<!--[[[cog
import sys; sys.path.insert(0, 'scripts')
from readme_gen import build_performance_table
print(build_performance_table())
]]]-->
| Language Pack | Size on Disk (`< 40 MB` limit) | Lemmas | Compiled Forms / Stems | Criterion Latency |
| :--- | :---: | ---: | ---: | :---: |
| **German** (`de.pack`) | **39.99 MB** | 80,281 | 274,603 | 29.8 – 74.2 µs |
| **English** (`en.pack`) | **38.06 MB** | 90,000 | 240,622 | 38.9 µs |
| **Arabic** (`ar.pack`) | **22.73 MB** | 36,753 | 25,000 | 28.1 – 76.9 µs |
| **Persian** (`fa.pack`) | **8.46 MB** | 29,472 | 39,655 | 20.7 µs |
| **Urdu** (`ur.pack`) | **11.92 MB** | 16,441 | 119,086 | 44.0 µs |
| **Hebrew** (`he.pack`) | **8.69 MB** | 12,461 | 25,000 | 26 – 186 µs |
| **Hindi** (`hi.pack`) | **18.20 MB** | 21,601 | 112,963 | 33 – 122 µs |
| **Azerbaijani** (`az.pack`) | **4.47 MB** | 10,504 | 16,754 | 22 – 160 µs |
| **Sindhi** (`sd.pack`) | **2.16 MB** | 4,182 | 20,475 | 4 – 129 µs |
| **Punjabi** (`pa.pack`) | **5.47 MB** | 7,291 | 45,589 | 40 – 143 µs |
| **Bengali** (`bn.pack`) | **10.91 MB** | 15,152 | 71,571 | 47 – 332 µs |
| **Turkish** (`tr.pack`) | **30.07 MB** | 19,310 | 120,000 | 16 – 30 µs |
| **Ambiguous Perso-Arabic** | *(no language hint)* | — | Multi-language fallback (`کتاب`) | **43.7 µs** |

<!--[[[end]]] (sum: Qd5sWZ7j/o)-->

---

## Licensing & Dataset Attribution

- **Poppy Source Code** (`crates/`, `data_pipeline/`, `apps/`, `scripts/`): Dual-licensed under **MIT OR Apache-2.0**.
- **Compiled Language Packs** (`packs/<lang>.pack/`): Loaded dynamically at runtime from disk—never embedded into compiled binaries—to preserve clean data/code license isolation. Every pack includes a `LICENSE-<lang>.txt` file and embedded `pack_meta` attribution.

> Proprietary and non-commercial datasets (including LDC SAMA / `calima-msa-s31` and CLE Urdu) are explicitly excluded and enforced by automated checks in `data_pipeline/common/download.py` and `verify_pack.py`.

---

## Documentation & Community

- **Installation & Usage**: [macOS Guide](docs/install-macos.md) · [Android Guide](docs/install-android.md)
- **Architecture & Internals**: [Specification (`SPEC.md`)](SPEC.md) · [Pack Format](docs/pack-format.md) · [Adding a New Language](docs/adding-a-language.md)
- **Community & Governance**: [Contributing Guide](CONTRIBUTING.md) · [Code of Conduct](CODE_OF_CONDUCT.md) · [Security & Privacy](SECURITY.md) · [Third-Party Notices](THIRD_PARTY_NOTICES.md) · [Changelog](CHANGELOG.md) · [Citation (`CITATION.cff`)](CITATION.cff)

<!--[[[cog
import sys; sys.path.insert(0, 'scripts')
from readme_gen import build_pack_stats_table
print(build_pack_stats_table())
]]]-->
| Language Pack | Schema | Size on Disk (`< 40 MB`) | Lemmas | Etymologies | Literary Examples |
| :--- | :---: | :---: | ---: | ---: | ---: |
| **German** (`de.pack`) | `1.1.0` | **39.99 MB** | 80,281 | 0 | 0 |
| **English** (`en.pack`) | `1.1.0` | **38.06 MB** | 90,000 | 0 | 0 |
| **Arabic** (`ar.pack`) | `1.1.0` | **22.73 MB** | 36,753 | 11,983 | 5,593 |
| **Persian** (`fa.pack`) | `1.1.0` | **8.46 MB** | 29,472 | 12,256 | 5,001 |
| **Urdu** (`ur.pack`) | `1.1.0` | **11.92 MB** | 16,441 | 6,813 | 961 |
| **Hebrew** (`he.pack`) | `1.1.0` | **8.69 MB** | 12,461 | 6,526 | 5,314 |
| **Hindi** (`hi.pack`) | `1.1.0` | **18.20 MB** | 21,601 | 13,390 | 4,255 |
| **Azerbaijani** (`az.pack`) | `1.1.0` | **4.47 MB** | 10,504 | 9,572 | 4,468 |
| **Sindhi** (`sd.pack`) | `1.1.0` | **2.16 MB** | 4,182 | 1,488 | 65 |
| **Punjabi** (`pa.pack`) | `1.1.0` | **5.47 MB** | 7,291 | 4,943 | 865 |
| **Bengali** (`bn.pack`) | `1.1.0` | **10.91 MB** | 15,152 | 4,046 | 1,631 |
| **Turkish** (`tr.pack`) | `1.1.0` | **30.07 MB** | 19,310 | 17,473 | 3,465 |

> Automatically generated from `packs/*/manifest.json` and `tests/golden_tests.json` (**12 languages**, **121 golden test cases**) via `cogapp`.
<!--[[[end]]] (sum: QbaowFCQE/)-->

<!--[[[cog
import sys; sys.path.insert(0, 'scripts')
from readme_gen import build_licenses_table
print(build_licenses_table())
]]]-->
| Language | Datasets Used | Licenses |
| :--- | :--- | :--- |
| **German (`de`)** | Kaikki.org German Wiktionary (wiktextract), UniMorph German (deu), DEMorphy / german-morph-dictionaries, CharSplit German Compound Splitter Model, Universal Dependencies v2.14 German-GSD (train), Universal Dependencies v2.14 German-GSD (dev), Universal Dependencies v2.14 German-GSD (test) | CC BY-SA 3.0; CC BY-SA 4.0; CC BY-SA 4.0 / GFDL; MIT |
| **English (`en`)** | UniMorph English (eng), Kaikki.org English Wiktionary (wiktextract) | CC BY-SA 3.0; CC BY-SA 4.0 / GFDL |
| **Arabic (`ar`)** | CAMeL Morph MSA v1.0 (LREC-COLING 2024 open MSA DB), Apertium Arabic Morphological Dictionary (apertium-ara), UniMorph Arabic (ara), Kaikki.org Arabic Wiktionary (wiktextract) | CC BY 4.0; CC BY-SA 3.0; CC BY-SA 4.0 / GFDL; GPL-3.0 |
| **Persian (`fa`)** | Kaikki.org Persian Wiktionary (wiktextract), Hazm Persian Verb Stems (verbs.dat), Hazm Persian Word Frequency Lexicon (words.dat), UniMorph Persian (fas), Apertium Persian Monodix (apertium-pes) | CC BY-SA 3.0; CC BY-SA 4.0 / GFDL; GPL-3.0; MIT |
| **Urdu (`ur`)** | Kaikki.org Urdu Wiktionary (wiktextract), UniMorph Urdu (urd), Apertium Urdu Monodix (apertium-urd) | CC BY-SA 3.0; CC BY-SA 4.0 / GFDL; GPL-3.0 |
| **Hebrew (`he`)** | UniMorph Hebrew (heb), Kaikki.org Hebrew Wiktionary (wiktextract) | CC BY-SA 3.0; CC BY-SA 4.0 / GFDL |
| **Hindi (`hi`)** | Kaikki.org Hindi Wiktionary (wiktextract) | CC BY-SA 4.0 / GFDL |
| **Azerbaijani (`az`)** | Kaikki.org Azerbaijani Wiktionary (wiktextract), UniMorph Azerbaijani (aze) | CC BY-SA 3.0; CC BY-SA 4.0 / GFDL |
| **Sindhi (`sd`)** | Kaikki.org Sindhi Wiktionary (wiktextract), Apertium Sindhi Monodix (apertium-snd) | CC BY-SA 4.0 / GFDL; GPL-3.0 |
| **Punjabi (`pa`)** | Kaikki.org Punjabi Wiktionary (wiktextract) | CC BY-SA 4.0 / GFDL |
| **Bengali (`bn`)** | Kaikki.org Bengali Wiktionary (wiktextract), UniMorph Bengali (ben), Apertium Bengali Monodix (apertium-ben) | CC BY-SA 3.0; CC BY-SA 4.0 / GFDL; GPL-3.0 |
| **Turkish (`tr`)** | Kaikki.org Turkish Wiktionary (wiktextract), UniMorph Turkish (tur) | CC BY-SA 3.0; CC BY-SA 4.0 / GFDL |
<!--[[[end]]] (sum: evbGYeTna0)-->
