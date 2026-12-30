<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/brand/poppy-header-dark.svg" />
    <source media="(prefers-color-scheme: light)" srcset="assets/brand/poppy-header-light.svg" />
    <img alt="Poppy — Offline morphology for Arabic, German, and Persian" src="assets/brand/poppy-header-light.svg" width="100%" />
  </picture>
</p>

<!--[[[cog
import sys; sys.path.insert(0, 'scripts')
from readme_gen import build_badges
print(build_badges())
]]]-->
<p align="center">
  <a href="https://github.com/m-sameer/poppy/actions/workflows/ci.yml"><img src="https://github.com/m-sameer/poppy/actions/workflows/ci.yml/badge.svg" alt="CI" /></a>
  <img src="https://img.shields.io/badge/languages-3-E63946" alt="3 languages" />
  <img src="https://img.shields.io/badge/offline-100%25-0F766E" alt="100% offline" />
  <img src="https://img.shields.io/badge/golden_tests-31-1D4ED8" alt="31 golden tests" />
</p>
<!--[[[end]]] (sum: K890xae6cr)-->

**An offline-first, system-wide morphological popup dictionary for macOS and Android — focused on Arabic, German, and Persian.**

Select any word or sentence in any app and inspect its full morphological breakdown—morphemes, lemmas, English glosses, **UniMorph 4.0** tags, Semitic roots & patterns, Arabic DP syntactic ambiguity analysis, live **Tashkeel Kitab** diacritization, neural **Bayan Arabic TTS**, on-device sentence translation, and optional **BYOK** context-aware AI explanations.

<!--[[[cog
import sys; sys.path.insert(0, 'scripts')
from readme_gen import build_supported_langs
print(build_supported_langs())
]]]-->
Supports **Arabic** (`ar`), **German** (`de`), and **Persian** (`fa`).
<!--[[[end]]] (sum: RF79Wg8v4e)-->

---

## Highlights

- **100% Offline Lookups (`morph-core`)** — Zero HTTP clients, zero telemetry, zero cloud calls in Rust. Every lexicon, external dictionary, and finite-state transducer lives locally on disk and is memory-mapped (`mmap`), achieving sub-millisecond query latency (well under the `< 20 ms` p99 budget). Optional dictionaries and on-device models are downloaded only when you explicitly request them.
- **External Dictionaries (Yomitan, StarDict, TEI, WordNet)** — Import your own dictionaries or download open-licence dictionaries (Lane's *Arabic-English Lexicon*, FreeDict Arabic-English, FreeDict German-English — SHA-512 verified) via **Dictionaries…** on macOS or `morph-cli dict`. Every dictionary is queried using Poppy's morphological base form and Arabic root, with one-line collapsible previews and scholarly citations.
- **Genuine Linguistic Analysis** — No toy regex stemmers or hardcoded lookup tables. Handles German recursive compounds (`CharSplit` + *Fugenlaute*) and separable verbs, non-concatenative Arabic roots/patterns & classical dictionaries, and Persian `ZWNJ` restoration, clitics, *ezafe*, and light verbs.
- **Tashkeel Kitab Live OpenType Arabic Font** — Bundles [`ieasybooks/tashkeel-kitab`](https://github.com/ieasybooks/tashkeel-kitab) (`TashkeelKitab.ttf`, SIL OFL 1.1) alongside Amiri, with toggles for **Full Tashkeel** (`ccmp`), **Internal Vowels** (`ss01`), **Plain** (`ss02`), and 5 built-in `COLR`/`CPAL` palettes.
- **Bayan Arabic Neural TTS (4-ONNX Ensemble)** — Implements [`Amawawdeh/bayan-arabic-tts`](https://github.com/Amawawdeh/bayan-arabic-tts) across macOS and Android: pure-Rust phonetic consensus voting, MSA grammar/pausal/*waṣl* fusion, and Tiny-Voca phonemizer driving `CATT-EO`, `CATT-ED`, `Rawi`, and 24 kHz `Tiny-Voca` (`PM2` / `SM3`) ONNX models downloaded on demand (~212 MB, SHA-256 verified).
- **Arabic DP Syntactic Ambiguity Resolution (`arXiv:2610.02529`)** — Implements the neuro-symbolic Minimalist framework of Damom, Shormani et al. ([arXiv:2610.02529](https://arxiv.org/abs/2610.02529)): symbolic `Merge`/`Agree` candidate generation for Construct States (*iḍāfa*), Coordinated DPs, and VP/NP attachments in `morph-core`, paired with an on-demand int8 quantized **AraBERTv02** ONNX discriminator (~130 MB) and symbolic-prior fallback.
- **On-Device Sentence Translation (`ar`, `de`, `fa` → English)** — Uses Apple's native on-device `Translation` framework on macOS (plus an on-demand quantized `Xenova/opus-mt-mul-en` ONNX model for Persian `fa → en`) and Google ML Kit On-Device Translation on Android.
- **On-Device Context-Aware Word Meaning (`multilingual-e5-small` int8 ONNX)** — Zero-hallucination offline word-sense disambiguation across Arabic, German, and Persian (~129 MB int8 ONNX downloaded on demand, MIT license): ranks Poppy's own offline dictionary senses against the surrounding sentence via bi-encoder cosine similarity on ONNX Runtime.
- **BYOK Context-Aware Word Meaning** — Optional Bring Your Own Key explanations (OpenAI, Anthropic, Google Gemini, or custom/local OpenAI-compatible endpoints) implemented strictly in the native macOS/Android shells, with API keys encrypted in the macOS Keychain and Android Keystore.
- **Native macOS & Android Shells** — Shared Rust core bridged via **UniFFI** to a SwiftUI/AppKit menu-bar floating popup on macOS (`⌘⇧D`) and a zero-permission `ACTION_PROCESS_TEXT` Jetpack Compose bottom sheet on Android, with strict Unicode BiDi isolation (`U+2068`/`U+2069`) and RTL/LTR chip ordering.

---

## What Poppy Analyzes

| Language | Example Input | Decomposition | Lemma & Gloss | UniMorph 4.0 Tags |
| :--- | :--- | :--- | :--- | :--- |
| **German (`de`)** | `Arbeitsvertragsrecht` | `Arbeit` + `-s-` + `vertrag` + `-s-` + `recht` | `Arbeitsvertragsrecht` — *employment contract law* | `N;NEUT;SG;NOM` |
| **German (`de`)** | `aufgemacht` | `auf-` + `ge-` + `mach` + `-t` | `aufmachen` — *to open* | `V;V.PTCP;PST` |
| **Arabic (`ar`)** | `وبكتابهم` | `و` + `ب` + `ك-ت-ب` / `فِعَال` + `هم` | `كِتَاب` — *book* | `N;MASC;SG;GEN;PSS3MP` |
| **Arabic (`ar`)** | `كتب` | `ك-ت-ب` / `فُعُل` *(broken plural)* & `فَعَل` *(Form I past)* | `كِتَاب` (*books*) & `كَتَبَ` (*wrote*) | `N;MASC;PL` / `V;PST;3;MASC;SG` |
| **Arabic (`ar`)** | `كتاب الطالب الكبير` | `ConstructState` (*iḍāfa*) ambiguity (`N1` vs `N2` attachment) | High (`كتاب`) vs Low (`الطالب`) scored by AraBERTv02 int8 | `arXiv:2610.02529` |
| **Persian (`fa`)** | `كتابهايمان` | `کتاب` + `ها` + `ی` + `مان` *(Arabic `ك/ي` normalized, `ZWNJ` restored)* | `کتاب` — *book* | `N;PL;PSS1P` |
| **Persian (`fa`)** | `انجام` *(with context `داد`)* | `انجام` *(light-verb MWE detection)* | `انجام دادن` — *to perform / carry out* | `N;SG` |

---

## Architecture

Poppy enforces strict separation between build-time ETL, the shared zero-network Rust engine, the UniFFI bridge, and thin native UI shells:

```mermaid
flowchart LR
    subgraph ETL["Build-Time Python ETL (data_pipeline/)"]
        DS["Open-Source Datasets\nKaikki • UniMorph • DEMorphy\nCharSplit • CAMeL • Hazm • Apertium\nShormani DP • UD-PUD • Quranic"]
        PY["Normalize • Extract • Train • Verify"]
        PACK["packs/<lang>.pack/\nlexicon.db + *.fst + syntax.bin"]
        DS --> PY --> PACK
    end

    subgraph CORE["Shared Rust Core (crates/) — 100% Zero Network"]
        MC["morph-core\nDE • AR • FA Analyzers\nArabic DP Generator • Bayan Core"]
        UF["morph-uniffi\nUniFFI Proc-Macro API"]
        CLI["morph-cli\nInteractive CLI & Golden Runner"]
        PACK -->|mmap + read-only SQLite| MC
        MC --> UF
        MC --> CLI
    end

    subgraph SHELLS["Native OS Shells (apps/)"]
        MAC["macOS App (SwiftUI + AppKit)\nTashkeel Kitab • ONNX Runtime (Bayan + AraBERT + Opus-MT)\nApple Translation • Keychain BYOK"]
        AND["Android App (Kotlin + Compose)\nTashkeel Kitab • ONNX Runtime (Bayan + AraBERT)\nML Kit Translation • Keystore BYOK"]
        UF -->|.xcframework| MAC
        UF -->|cargo-ndk .so| AND
    end
```

### Repository Structure

```text
poppy/
├── SPEC.md                 # Architecture, schema, BiDi UI rules, and licensing spec
├── ROADMAP.md              # Vertical-slice delivery plan
├── AGENTS.md               # Engineering & linguistic integrity rules
├── assets/fonts/           # Amiri, TashkeelKitab.ttf (v2.2), IranNastaliq, Noto Sans Arabic
├── data_pipeline/          # Offline Python ETL builders, AraBERT DP trainer & pack verifier
├── crates/
│   ├── morph-core/         # Pure-Rust morphological engine, Arabic DP generator, Bayan core
│   ├── morph-uniffi/       # UniFFI Swift & Kotlin bridge
│   └── morph-cli/          # Headless CLI for lookup, pack inspection, and golden tests
├── apps/
│   ├── macos/              # macOS menu-bar app (AX capture, ONNX Runtime, Translation, BYOK)
│   └── android/            # Android ACTION_PROCESS_TEXT Compose app (ORT, ML Kit, BYOK)
├── packs/                  # Compiled offline language packs (`de`, `ar`, `fa`)
├── scripts/                # Cross-platform build, bundling & golden-test scripts
└── tests/
    └── golden_tests.json   # Immutable 31-case linguistic oracle (de: 11; ar: 10; fa: 10)
```

---

## Quick Start

### Install Prebuilt Releases

- **macOS (Homebrew)**:
  ```bash
  brew install --cask m-sameer/poppy/poppy
  brew install m-sameer/poppy/poppy-cli
  ```
- **Android & Offline Language Packs**: Download `Poppy-android-debug.apk` and `*.poppypack.zip` (`de`, `ar`, `fa`) from [GitHub Releases](https://github.com/m-sameer/poppy/releases/latest) (verified with `SHA256SUMS.txt`).

### Prerequisites (Building from Source)

- **Rust** (1.80+ with `cargo`)
- **Python 3.11+** (for building offline language packs)
- **macOS build:** Xcode or Command Line Tools (`rustup target add aarch64-apple-darwin x86_64-apple-darwin`)
- **Android build:** Android SDK + NDK + `cargo-ndk` (`rustup target add aarch64-linux-android x86_64-linux-android`)

### 1. Build Offline Language Packs

Language pack binaries (`.db`, `.fst`) are gitignored and built reproducibly from pinned open-source datasets:

```bash
for lang in de ar fa; do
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

# 31-case linguistic golden oracle (de, ar, fa)
./scripts/run-golden-tests.sh --langs de,ar,fa

# Release-mode latency benchmarks
cargo bench -p morph-core
```

### 4. Build Native Apps

**macOS:**
```bash
./scripts/build-macos.sh
swift test --package-path apps/macos
./scripts/bundle-macos-app.sh
```

**Android:**
```bash
./scripts/build-android.sh
cd apps/android && ANDROID_HOME="$HOME/Library/Android/sdk" ./gradlew assembleDebug testDebugUnitTest
```

---

## Performance & Pack Sizes

Measured locally on Apple Silicon (release builds):

<!--[[[cog
import sys; sys.path.insert(0, 'scripts')
from readme_gen import build_performance_table
print(build_performance_table())
]]]-->
| Language Pack | Size on Disk | Lemmas | Compiled Forms / Stems | Criterion Latency |
| :--- | :---: | ---: | ---: | :---: |
| **German** (`de.pack`) | **45.06 MB** | 80,356 | 274,881 | 29.8 – 74.2 µs |
| **Arabic** (`ar.pack`) | **35.91 MB** | 36,753 | 132,200 | 28.1 – 76.9 µs |
| **Persian** (`fa.pack`) | **10.05 MB** | 30,106 | 40,467 | 20.7 µs |
| **Ambiguous Perso-Arabic** | *(no language hint)* | — | Multi-language fallback (`کتاب`) | **43.7 µs** |

<!--[[[end]]] (sum: Or3UReQ+rj)-->

---

## Licensing & Dataset Attribution

- **Poppy Source Code** (`crates/`, `data_pipeline/`, `apps/`, `scripts/`): Free software under the **GNU General Public License, version 3 or later** ([`LICENSE`](LICENSE)). You may use, study, change and share it; if you pass on a changed version, you must pass on these freedoms and its source too. Releases up to 0.3.1 remain available under MIT OR Apache-2.0.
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
| Language Pack | Schema | Size on Disk | Lemmas | Etymologies | Literary Examples |
| :--- | :---: | :---: | ---: | ---: | ---: |
| **German** (`de.pack`) | `1.2.0` | **45.06 MB** | 80,356 | 66,750 | 16,928 |
| **Arabic** (`ar.pack`) | `1.2.0` | **35.91 MB** | 36,753 | 0 | 0 |
| **Persian** (`fa.pack`) | `1.2.0` | **10.05 MB** | 30,106 | 12,475 | 4,227 |

> Automatically generated from `packs/*/manifest.json` and `tests/golden_tests.json` (**3 languages**, **31 golden test cases**) via `cogapp`.
<!--[[[end]]] (sum: v/sZ943wGu)-->

<!--[[[cog
import sys; sys.path.insert(0, 'scripts')
from readme_gen import build_licenses_table
print(build_licenses_table())
]]]-->
| Language | Datasets Used | Licenses |
| :--- | :--- | :--- |
| **German (`de`)** | Kaikki.org German Wiktionary (wiktextract), UniMorph German (deu), DEMorphy / german-morph-dictionaries, CharSplit German Compound Splitter Model, Universal Dependencies v2.14 German-GSD (train), Universal Dependencies v2.14 German-GSD (dev), Universal Dependencies v2.14 German-GSD (test) | CC BY-SA 3.0; CC BY-SA 4.0; CC BY-SA 4.0 / GFDL; MIT |
| **Arabic (`ar`)** | CAMeL Morph MSA v1.0 (LREC-COLING 2024 open MSA DB), Apertium Arabic Morphological Dictionary (apertium-ara), UniMorph Arabic (ara), Kaikki.org Arabic Wiktionary (wiktextract), Maqāyīs al-Lugha, al-Ṣiḥāḥ, Mufradāt Alfāẓ al-Qurʾān, Tashkeela diacritization benchmark (train), Extended Quranic Treebank, Kaikki.org English Wiktionary (wiktextract) | CC BY 4.0; CC BY-SA 3.0; CC BY-SA 4.0 / GFDL; GPL-3.0; MIT (benchmark); GPL-2.0 (Tashkeela corpus); MIT / CC BY 4.0 (treebank); GPL (Quranic Arabic Corpus) |
| **Persian (`fa`)** | Kaikki.org Persian Wiktionary (wiktextract), Hazm Persian Verb Stems (verbs.dat), Hazm Persian Word Frequency Lexicon (words.dat), UniMorph Persian (fas), Apertium Persian Monodix (apertium-pes), Universal Dependencies Persian-PerDT (UD v2.14) (train), Universal Dependencies Persian-PerDT (UD v2.14) (dev), Universal Dependencies Persian-PerDT (UD v2.14) (test) | CC BY-SA 3.0; CC BY-SA 4.0; CC BY-SA 4.0 / GFDL; GPL-3.0; MIT |
<!--[[[end]]] (sum: xmpP/9DWpT)-->
