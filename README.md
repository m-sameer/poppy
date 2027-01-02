<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/brand/poppy-header-dark.svg" />
  <source media="(prefers-color-scheme: light)" srcset="assets/brand/poppy-header-light.svg" />
  <img alt="Poppy — Offline morphology for Arabic, German, and Persian" src="assets/brand/poppy-header-light.svg" width="100%" />
</picture>

<br />

**Offline-first morphosyntactic popup dictionary for Arabic, German, and Persian.**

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

[Install](#install) · [Features](#features) · [Dictionaries](#dictionaries--on-device-models) · [Architecture](#architecture) · [Build](#development) · [License](#license)

</div>

---

Poppy breaks down any word or sentence you select in any app on **macOS**, **Android**, or the **CLI**—showing morphemes, lemmas, glosses, inflection paradigms, dependency syntax, and optional external dictionaries with zero cloud calls in its core engine.

<!--[[[cog
import sys; sys.path.insert(0, 'scripts')
from readme_gen import build_supported_langs
print(build_supported_langs())
]]]-->
Supports **Arabic** (`ar`), **German** (`de`), and **Persian** (`fa`).
<!--[[[end]]] (sum: RF79Wg8v4e)-->

## Features

- **Offline Rust Core (`morph-core`)** — Memory-mapped FSTs and read-only SQLite packs with sub-millisecond lookups (`< 20 ms` p99) and zero network dependencies.
- **Linguistic Analysis** — German recursive compounds (*Fugenlaute*) and separable verbs; Arabic non-concatenative roots/patterns, *Ṣarf* & classical dictionaries, and DP ambiguity resolution ([arXiv:2610.02529](https://arxiv.org/abs/2610.02529)); Persian `ZWNJ` restoration, clitics, *ezafe*, and light verbs.
- **Progressive Morphosyntactic UI** — Three-tier disclosure (overview → interactive morpheme inspector → paradigms & details), Leipzig/UD or plain-language labels, and strict Unicode BiDi isolation (`U+2068`/`U+2069`).
- **Arabic Typography & Audio** — Bundled [Tashkeel Kitab](https://github.com/ieasybooks/tashkeel-kitab) (`ccmp`/`ss01`/`ss02` + `COLR`/`CPAL` palettes) alongside Amiri, on-demand [Bayan Arabic TTS](https://github.com/Amawawdeh/bayan-arabic-tts), and offline system TTS for German and Persian.
- **External Dictionaries** — Import Yomitan v3, StarDict, TEI, or WordNet files—or download SHA-512-verified open dictionaries (Lane, Salmoné, Lisān al-ʿArab, Tāj al-ʿArūs and 42 more classical works, FreeDict)—queried automatically via Poppy's base form and Arabic root.
- **On-Device Translation & Context AI** — Offline sentence translation (Apple Translation / Opus-MT / ML Kit), fast `E5-Small` sense ranking, grounded local SLM, and optional BYOK LLM explanations (Keychain / Keystore).

## Examples

| Language | Input | Morphemes | Lemma & Gloss | UniMorph |
| :--- | :--- | :--- | :--- | :--- |
| **German** | `Arbeitsvertragsrecht` | `Arbeit` `-s-` `vertrag` `-s-` `recht` | `Arbeitsvertragsrecht` — *employment contract law* | `N;NEUT;SG;NOM` |
| **German** | `aufgemacht` | `auf-` `ge-` `mach` `-t` | `aufmachen` — *to open* | `V;V.PTCP;PST` |
| **Arabic** | `وبكتابهم` | `و=` `ب=` `√ك-ت-ب / فِعَال` `=هم` | `كِتَاب` — *book* | `N;MASC;SG;GEN;PSS3MP` |
| **Persian** | `كتابهايمان` | `کتاب` `-ها` `-ی` `=مان` | `کتاب` — *book* | `N;PL;PSS1P` |

## Install

### macOS

```bash
brew install --cask m-sameer/poppy/poppy
brew install m-sameer/poppy/poppy-cli
```

Press `⌘⇧D` over any selected word or sentence, or open **Dictionaries…** from the menu bar to manage external dictionaries. See [docs/install-macos.md](docs/install-macos.md).

### Android

Download the latest APK and language packs (`de`, `ar`, `fa`) from [GitHub Releases](https://github.com/m-sameer/poppy/releases/latest) (verified with `SHA256SUMS.txt`). Select text in any app and tap **Poppy** via `ACTION_PROCESS_TEXT`. See [docs/install-android.md](docs/install-android.md).

### CLI

```bash
# Analyze a word or sentence
morph-cli analyze --packs ./packs "Arbeitsvertragsrecht"
morph-cli analyze --packs ./packs "وبكتابهم"

# Manage and query external dictionaries
morph-cli dict import ./my-dict.zip --lang ar
morph-cli dict lookup --packs ./packs "وبكتابهم"
```

## Dictionaries & On-Device Models

Lookups never touch the network. Optional dictionaries and neural models are downloaded **only** when explicitly requested and verified by cryptographic checksum:

| Add-on | Purpose | License |
| :--- | :--- | :--- |
| **Lane's Lexicon / FreeDict** | Open external Arabic & German dictionaries (SHA-512 verified) | CC BY-SA 3.0 / GPL |
| **CAMeLBERT-Mix Multi-Task** | Arabic Biaffine syntax MST + 14-class word-final *iʿrāb* (~110 MB) | MIT |
| **AraBERTv02 DP** | Arabic DP attachment disambiguator (`arXiv:2610.02529`, ~130 MB) | MIT |
| **Bayan Arabic TTS** | 4-ONNX Arabic vocalizer + 24 kHz vocoder (~212 MB) | Open ONNX |
| **E5-Small / Local SLM** | On-device context sense ranking (~129 MB) / offline SLM | MIT / Apache-2.0 |

## Architecture

```mermaid
flowchart LR
    ETL["Python ETL (data_pipeline/)\nOpen datasets → packs/*.pack"] -->|mmap + SQLite| CORE["Rust Core (morph-core)\nZero-network engine & dictionaries"]
    CORE --> UNIFFI["UniFFI Bridge (morph-uniffi)"]
    CORE --> CLI["CLI (morph-cli)"]
    UNIFFI --> MAC["macOS App (SwiftUI + AppKit)"]
    UNIFFI --> AND["Android App (Kotlin + Compose)"]
```

## Performance & Packs

<!--[[[cog
import sys; sys.path.insert(0, 'scripts')
from readme_gen import build_performance_table
print(build_performance_table())
]]]-->
| Language Pack | Size on Disk | Lemmas | Compiled Forms / Stems | Criterion Latency |
| :--- | :---: | ---: | ---: | :---: |
| **German** (`de.pack`) | **45.06 MB** | 80,356 | 274,881 | 29.8 – 74.2 µs |
| **Arabic** (`ar.pack`) | **37.30 MB** | 36,753 | 25,000 | 28.1 – 76.9 µs |
| **Persian** (`fa.pack`) | **10.05 MB** | 30,106 | 40,467 | 20.7 µs |
| **Ambiguous Perso-Arabic** | *(no language hint)* | — | Multi-language fallback (`کتاب`) | **43.7 µs** |

<!--[[[end]]] (sum: gqCrSVQS2/)-->

<details>
<summary>Pack schema & enrichment statistics</summary>

<!--[[[cog
import sys; sys.path.insert(0, 'scripts')
from readme_gen import build_pack_stats_table
print(build_pack_stats_table())
]]]-->
| Language Pack | Schema | Size on Disk | Lemmas | Etymologies | Literary Examples |
| :--- | :---: | :---: | ---: | ---: | ---: |
| **German** (`de.pack`) | `1.2.0` | **45.06 MB** | 80,356 | 66,750 | 16,928 |
| **Arabic** (`ar.pack`) | `1.2.0` | **37.30 MB** | 36,753 | 9,268 | 5,593 |
| **Persian** (`fa.pack`) | `1.2.0` | **10.05 MB** | 30,106 | 12,475 | 4,227 |

> Automatically generated from `packs/*/manifest.json` and `tests/golden_tests.json` (**3 languages**, **31 golden test cases**) via `cogapp`.
<!--[[[end]]] (sum: kG3A4AWQka)-->

</details>

## Development

<details>
<summary>Build packs, run tests, and package native apps</summary>

```bash
# 1. Build & verify offline packs (Python 3.11+)
for lang in de ar fa; do
  python3 -m data_pipeline.build_pack --lang "$lang"
  python3 -m data_pipeline.common.verify_pack "packs/${lang}.pack"
done

# 2. Verify Python & Rust suites + 31-case golden oracle
pytest data_pipeline/tests
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
./scripts/run-golden-tests.sh --langs de,ar,fa

# 3. Build macOS app
./scripts/build-macos.sh
swift test --package-path apps/macos
./scripts/bundle-macos-app.sh

# 4. Build Android app
./scripts/build-android.sh
cd apps/android && ./gradlew assembleDebug testDebugUnitTest
```

</details>

## License

- **Source code:** [GNU General Public License v3.0 or later](LICENSE) (releases up to 0.3.1 remain available under MIT OR Apache-2.0).
- **Language packs:** Loaded dynamically from disk at runtime (never embedded in binaries) with per-pack `LICENSE-<lang>.txt` attribution. Proprietary/non-commercial datasets (LDC SAMA, CLE Urdu) are strictly excluded.

<details>
<summary>Dataset attribution & licenses</summary>

<!--[[[cog
import sys; sys.path.insert(0, 'scripts')
from readme_gen import build_licenses_table
print(build_licenses_table())
]]]-->
| Language | Datasets Used | Licenses |
| :--- | :--- | :--- |
| **German (`de`)** | Kaikki.org German Wiktionary (wiktextract), UniMorph German (deu), DEMorphy / german-morph-dictionaries, CharSplit German Compound Splitter Model, Universal Dependencies v2.14 German-GSD (train), Universal Dependencies v2.14 German-GSD (dev), Universal Dependencies v2.14 German-GSD (test) | CC BY-SA 3.0; CC BY-SA 4.0; CC BY-SA 4.0 / GFDL; MIT |
| **Arabic (`ar`)** | CAMeL Morph MSA v1.0 (LREC-COLING 2024 open MSA DB), Apertium Arabic Morphological Dictionary (apertium-ara), UniMorph Arabic (ara), Kaikki.org Arabic Wiktionary (wiktextract), Maqāyīs al-Lugha, al-Ṣiḥāḥ, Mufradāt Alfāẓ al-Qurʾān, Ichkil v0.3.0 (Arabic vowelling model), Extended Quranic Treebank, Kaikki.org English Wiktionary (wiktextract) | CC BY 4.0; CC BY-SA 3.0; CC BY-SA 4.0 / GFDL; GPL-3.0; MIT; MIT / CC BY 4.0 (treebank); GPL (Quranic Arabic Corpus) |
| **Persian (`fa`)** | Kaikki.org Persian Wiktionary (wiktextract), Hazm Persian Verb Stems (verbs.dat), Hazm Persian Word Frequency Lexicon (words.dat), UniMorph Persian (fas), Apertium Persian Monodix (apertium-pes), Universal Dependencies Persian-PerDT (UD v2.14) (train), Universal Dependencies Persian-PerDT (UD v2.14) (dev), Universal Dependencies Persian-PerDT (UD v2.14) (test) | CC BY-SA 3.0; CC BY-SA 4.0; CC BY-SA 4.0 / GFDL; GPL-3.0; MIT |
<!--[[[end]]] (sum: ehNYVMWS9l)-->

</details>

## Documentation & Community

[Specification](SPEC.md) · [Pack Format](docs/pack-format.md) · [Contributing](CONTRIBUTING.md) · [Code of Conduct](CODE_OF_CONDUCT.md) · [Security](SECURITY.md) · [Third-Party Notices](THIRD_PARTY_NOTICES.md) · [Changelog](CHANGELOG.md) · [Citation](CITATION.cff)
