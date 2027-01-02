# Poppy — Offline Morphological Popup Dictionary Specification (`SPEC.md`)

**Version:** 0.5.0  
**Status:** Production Architecture & Specification  
**Target Platforms:** macOS (Apple Silicon + Intel) and Android (ARM64 + x86_64 emulator)  
**Target Languages:** German (`de`), Arabic (`ar`), Persian (`fa`)

---

## 1. System Overview & Hard Constraints

**Poppy** is a system-wide, offline-first morphological popup dictionary. When a user selects a word in any application (along with its surrounding sentence when available), Poppy decomposes the word into its constituent morphemes, extracts lemmas, glosses, and **UniMorph** morphological features, and displays ranked candidate parses in a lightweight floating overlay.

### Non-Negotiable Constraints

| Constraint                | Requirement                                                                                                                                                                                                                            |
| :------------------------ | :------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **Offline-First**         | Zero network calls at query time. All lexicons, FSTs, and scoring tables live locally on disk.                                                                                                                                         |
| **Latency Budget**        | `< 20 ms` p99 end-to-end query latency inside `morph-core` (target `< 5 ms` median on M-series macOS and mid-range Android ARM64).                                                                                                     |
| **Pack Size**             | No hard limit since 2026-12-26 (formerly `< 40 MB`). `verify_pack.py` reports each pack's size.                                                                                                                                        |
| **Shared Core**           | Single Rust library (`morph-core`) exposed to Swift (macOS `.xcframework`) and Kotlin (Android `.so` via `cargo-ndk`) through **UniFFI**.                                                                                              |
| **Linguistic Fidelity**   | Genuine morphological analysis across concatenative (DE/EN), non-concatenative root-and-pattern (AR), and Perso-Arabic clitic/ZWNJ/case-inflected (FA/UR) families. No toy stemmers, regex hacks, or hardcoded test-word dictionaries. |
| **Open-Source Licensing** | Only permissive or copyleft open-source code and linguistic datasets; every dataset license is explicitly documented and embedded in compiled pack metadata.                                                                           |

### High-Level Architecture

```mermaid
flowchart LR
    subgraph ETL["Offline Python ETL (Build-Time Only)"]
        DS["Open Datasets\n(Wiktionary/Kaikki, UniMorph,\nCAMeL, Apertium, DEMorphy,\nCharSplit, Hazm)"]
        PY["data_pipeline/\nNormalize • Extract • Compile"]
        PACK["packs/<lang>.pack/\nlexicon.db + *.fst + *.rfst"]
        DS --> PY --> PACK
    end

    subgraph CORE["Shared Rust Core (Runtime, Offline)"]
        MC["crates/morph-core\nScript Detect • Normalize\nFST/Table Analyzers • Ranker"]
        UF["crates/morph-uniffi\nUniFFI Bindings"]
        CLI["crates/morph-cli\nGolden Test & Bench Runner"]
        PACK -->|mmap + ro SQLite| MC
        MC --> UF
        MC --> CLI
    end

    subgraph SHELLS["Native OS Shells (Zero Morph Logic)"]
        MAC["apps/macos/ (Swift + SwiftUI/AppKit)\nAXUIElement + NSPanel"]
        AND["apps/android/ (Kotlin + Compose)\nACTION_PROCESS_TEXT + BottomSheet"]
        UF -->|.xcframework| MAC
        UF -->|cargo-ndk .so| AND
    end
```

---

## 2. Monorepo Directory Layout

```text
poppy/
├── SPEC.md                          # This specification (single source of truth)
├── AGENTS.md                        # Strict engineering rules for coding agents
├── ROADMAP.md                       # 6-phase vertical-slice delivery plan
├── Cargo.toml                       # Rust workspace manifest
├── Cargo.lock
├── crates/
│   ├── morph-core/                  # Pure-Rust morphological engine (zero OS/UI deps)
│   │   ├── Cargo.toml
│   │   ├── benches/
│   │   │   ├── latency_bench.rs     # Criterion benchmarks (< 20 ms p99 gate)
│   │   │   └── vowels_bench.rs      # Arabic vowels, measured without a gate (§4.5)
│   │   └── src/
│   │       ├── lib.rs               # Public Rust API
│   │       ├── schema.rs            # OntoLex-Morph–inspired AST & UniMorph types
│   │       ├── pack.rs              # Pack loader (SQLite mmap + FST mmap)
│   │       ├── script.rs            # Unicode script detection & AR/FA/UR disambiguation
│   │       ├── labels.rs            # Plain-language wording shared by all shells
│   │       ├── normalize.rs         # Per-language orthographic & ZWNJ normalization
│   │       ├── transducer.rs        # TransducerBackend trait (rustfst / hfst-rs)
│   │       ├── ranker.rs            # Frequency + context + morphological plausibility ranker
│   │       └── analyzers/
│   │           ├── mod.rs
│   │           ├── german.rs        # Concatenative + CharSplit compounds + Fugenlaute + separable verbs
│   │           ├── english.rs       # Concatenative inflection + multi-affix derivation
│   │           ├── arabic.rs        # 3-part prefix×stem×suffix + compatibility bitsets + root/pattern
│   │           ├── persian.rs       # ZWNJ restoration + clitics + ezafe + light verbs
│   │           └── urdu.rs          # Direct/oblique case + ezafe + compound verbs + Nastaliq split
│   ├── morph-uniffi/                # UniFFI wrapper crate (cdylib + staticlib)
│   │   ├── Cargo.toml
│   │   ├── uniffi.toml
│   │   └── src/
│   │       ├── lib.rs               # #[uniffi::export] API surface
│   │       └── morph_core.udl       # Reference UDL (if UDL mode used; proc-macro primary)
│   └── morph-cli/                   # Headless CLI for interactive lookup, golden tests, pack inspection
│       ├── Cargo.toml
│       └── src/main.rs
├── data_pipeline/                   # Modular Python ETL (strictly build-time, never shipped)
│   ├── pyproject.toml               # uv / pip dependencies (sqlite3, fst builder, hf/apertium tools)
│   ├── common/
│   │   ├── download.py              # Checksummed dataset fetcher with license manifest
│   │   ├── schema_sql.py            # Canonical SQLite DDL & pack_meta writer
│   │   ├── unimorph_map.py          # Tag normalizer -> UniMorph 4.0 canonical tags
│   │   ├── fst_compile.py           # Compiles BurntSushi .fst + AT&T/.rfst transducers
│   │   └── verify_pack.py           # Enforces referential integrity, license check
│   ├── langs/
│   │   ├── de.py                    # DEMorphy + CharSplit + UniMorph deu + Kaikki de
│   │   ├── en.py                    # UniMorph eng + Kaikki en + derivational affix rules
│   │   ├── ar.py                    # CAMeL Morph MSA (CC BY 4.0/GPL-2.0) + apertium-ara + Kaikki ar
│   │   ├── fa.py                    # Hazm + apertium-pes + UniMorph fas + Kaikki fa
│   │   └── ur.py                    # apertium-urd + UniMorph urd + Kaikki ur
│   └── build_pack.py                # CLI entry: python -m data_pipeline.build_pack --lang de
├── packs/                           # Compiled offline packs (gitignored binaries; manifest tracked)
│   ├── .gitkeep
│   └── README.md                    # Pack layout & checksum verification docs
├── scripts/
│   ├── build-macos.sh               # Builds universal .xcframework + Swift UniFFI bindings
│   ├── build-android.sh             # Builds cargo-ndk .so (arm64-v8a, x86_64) + Kotlin bindings
│   └── run-golden-tests.sh          # Runs morph-cli against tests/golden_tests.json
├── apps/
│   ├── macos/                       # Swift + SwiftUI/AppKit menu-bar app
│   │   ├── Package.swift / Poppy.xcodeproj
│   │   ├── Sources/
│   │   │   ├── PoppyApp.swift       # NSStatusItem menu-bar lifecycle
│   │   │   ├── Capture/
│   │   │   │   ├── AccessibilityCapture.swift  # AXUIElement selection + context sentence
│   │   │   │   ├── PasteboardFallback.swift    # Save/restore NSPasteboard Cmd+C fallback
│   │   │   │   └── HotkeyManager.swift         # Global hotkey registration
│   │   │   ├── UI/
│   │   │   │   ├── FloatingPanel.swift         # Non-activating NSPanel positioning
│   │   │   │   ├── PopupContentView.swift      # Popup header, shortcuts and states
│   │   │   │   ├── BiDiFormatting.swift        # Isolation, direction, fonts
│   │   │   │   └── Reading/                    # Shared reading view (linked into apps/ios)
│   │   │   └── Bridge/
│   │   │       └── MorphEngineBridge.swift     # Thin wrapper over UniFFI generated Swift
│   │   └── Tests/
│   │       └── SmokeTests.swift
│   └── android/                     # Kotlin + Jetpack Compose Android app
│       ├── build.gradle.kts
│       ├── app/src/main/
│       │   ├── AndroidManifest.xml  # ACTION_PROCESS_TEXT intent filter
│       │   └── kotlin/com/poppy/
│       │       ├── ProcessTextActivity.kt      # Popup sheet that becomes the app
│       │       ├── ReadingSession.kt           # Lookup state shared by popup and app
│       │       ├── capture/
│       │       │   └── TextCaptureProvider.kt  # Interface + future AccessibilityService hook
│       │       ├── ui/
│       │       │   ├── PoppyShell.kt           # Search field, pages, navigation
│       │       │   └── ReadingView.kt          # Sentence, word and outline
│       │       └── bridge/
│       │           └── MorphEngineBridge.kt    # Thin wrapper over UniFFI generated Kotlin
│       └── app/src/test/
│           └── kotlin/com/poppy/SmokeTest.kt
└── tests/
    └── golden_tests.json            # IMMUTABLE 51-case linguistic test oracle (de: 11; en/ar/fa/ur: 10 each)
```

---

## 3. Unified Morphological Decomposition Schema (OntoLex-Morph–Inspired)

The schema models both **concatenative** (linear surface-span morphemes) and **non-concatenative** (intercalated root-and-pattern templates) morphology in a single strongly typed structure.

### 3.1 Core Data Structures

- **`AnalysisResponse`**:
  - `query_surface: String` — Original selected token as received from the OS.
  - `normalized_surface: String` — Orthographically normalized form used for lookup.
  - `detected_script: Script` — `Latin`, `Arabic`, `Mixed`, `Unknown`.
  - `language_candidates: Vec<LanguageScore>` — Ranked language probabilities (e.g., `[{lang: "ar", score: 0.94}, {lang: "fa", score: 0.06}]`).
  - `parses: Vec<CandidateParse>` — Ranked morphological analyses (sorted descending by `score`, max `k` = 10 by default).
  - `elapsed_us: u64` — Core engine execution time in microseconds.

- **`CandidateParse`**:
  - `rank: u8` — 1-based rank.
  - `language: Language` — `De`, `En`, `Ar`, `Fa`, `Ur`.
  - `score: f32` — Normalized `[0.0, 1.0]` composite score (lexicon log-frequency + morphological simplicity + context agreement).
  - `lemma: String` — Dictionary citation form (vocalized for Arabic where available, e.g., `كِتَاب`, plus `lemma_unvocalized`).
  - `lemma_unvocalized: Option<String>` — Unvocalized citation form for Arabic/Persian/Urdu matching.
  - `pos: PartOfSpeech` — Universal POS tag (`NOUN`, `VERB`, `ADJ`, `ADV`, `PRON`, `ADP`, `CONJ`, `PART`, `DET`, `NUM`, `PROPN`, `INTJ`, `AUX`).
  - `gloss: String` — Concise English gloss of the lemma/sense (e.g., `"book"`, `"employment contract law"`).
  - `morphemes: Vec<Morpheme>` — Ordered in logical reading order (proclitics → prefixes → stem/root+pattern/compound parts → suffixes → enclitics).
  - `unimorph_tags: Vec<String>` — Canonical **UniMorph 4.0** feature bundle (e.g., `["N", "PL", "GEN"]`, `["V", "IND", "PRS", "1", "SG"]`).
  - `root: Option<String>` — Consonantal root for Semitic non-concatenative parses (e.g., `"ك-ت-ب"`).
  - `pattern: Option<String>` — Morphological template/wazn for Semitic parses (e.g., `"فِعَال"` or `"اِسْتِفْعَال"`).
  - `notes: Option<String>` — Optional linguistic note (e.g., `"Broken plural"`, `"Separable verb: auf|machen"`, `"ZWNJ restored"`).
  - `evidence: Evidence` — How the reading is supported ([§3.3](#33-evidence-and-sources)).
  - `sources: Vec<String>` — Names of the datasets behind the lemma and form, in pack order. Empty for packs older than schema 1.2.0.
  - `vocalized: Option<String>` — Fully marked form: the analyzed surface for `ar`, the headword for `fa`/`ur`.
  - `translit: Option<String>` — Romanized headword as the source gives it (`fa`/`ur`).

- **`Morpheme`**:
  - `morpheme_type: MorphemeType` — Enum:
    - `Proclitic` (e.g., Arabic `وـ`, `بـ`, `فـ`, `الـ`; Urdu/Persian attached particles)
    - `Prefix` (e.g., German `un-`, `auf-`, `ge-`; English `anti-`, `dis-`; Persian `می‌`, `نـ`)
    - `Root` (e.g., Arabic `ك-ت-ب` — non-concatenative, `span` covers the host stem)
    - `Pattern` (e.g., Arabic `فِعَال` — non-concatenative template, `span` covers the host stem)
    - `Stem` (lexical stem or compound constituent, e.g., `Arbeit`, `Vertrag`, `Recht`, `كتاب`)
    - `LinkingElement` (German _Fugenlaut_, e.g., `-s-`, `-es-`, `-n-`, `-en-`, `-er-`)
    - `Suffix` (inflectional/derivational suffix, e.g., `-ung`, `-lich`, `-keit`, `-ين`, `-ها`, `-وں`)
    - `Enclitic` (e.g., Arabic `ـهم`, `ـها`; Persian `ـش`, `ـمان`, `ـام`, ezafe `ـِ`)
    - `ZeroMorpheme` (covert inflectional marker when structurally required, `span: None`)
  - `surface: String` — Surface realization in the token (or canonicalized form for `Root`/`Pattern`).
  - `citation: Option<String>` — Canonical morpheme form (e.g., `"machen"` for stem `mach`, `"أكل"` for stem).
  - `gloss: String` — Short functional or lexical gloss (e.g., `"and"`, `"with"`, `"work"`, `"PL"`, `"POSS.3MP"`).
  - `span: Option<TextSpan>` — `{ byte_start: u32, byte_end: u32, utf16_start: u32, utf16_end: u32 }` relative to `normalized_surface`. Non-concatenative `Root`/`Pattern` morphemes share the `Stem` span with `is_non_concatenative: true`.
  - `is_non_concatenative: bool` — `true` for intercalated Semitic `Root` and `Pattern` chips.
  - `features: Vec<String>` — Morpheme-local UniMorph tags (e.g., `["3", "PL", "MASC", "POSS"]`).

- **Sentence-level analysis** (`analyze_sentence`, added with the sentence ribbon; syntax fields added in S1 — see [§10](#10-syntactic-analysis-dependency-parsing)):
  - `SentenceAnalysisResponse` — `text: String`, `detected_script: Script`, `dominant_language: Option<Language>`, `tokens: Vec<TokenAnalysis>`, `elapsed_us: u64`, `phrases: Vec<Phrase>` (default empty; §8.4). At most 128 tokens are analyzed per response.
  - `TokenAnalysis` — `index: u32` (0-based, per response), `surface: String`, `normalized_surface: String`, `span: TextSpan`, `detected_script: Script`, `parses: Vec<CandidateParse>`, `syntax: Option<TokenSyntax>` (serde default `None`; additive — old clients ignore the field), `vocalization: Option<Vocalization>` (`text`, `confidence: f32`, `uncertain: bool`; Arabic only, §4.5), `after: String` (punctuation written right after the word).
  - `TokenSyntax` — dependency attachment for one token, present only when the sentence was parsed by a syntax-enabled pack ([§10](#10-syntactic-analysis-dependency-parsing)):
    - `head: u32` — 0-based index **within the sentence** of the head token; root tokens point to themselves.
    - `relation: String` — Universal Dependencies relation label (e.g., `nsubj`, `amod`, `root`); for `ar` a label of traditional grammar (`irab:subj`, §10.8).
    - `pos: PartOfSpeech` — POS of the chosen morphological parse for this token.
    - `pos_score: f32` — score of that chosen parse.
    - `confidence: f32`, `uncertain: bool` (§10.6), `short_label: String` ("object") and `source: String` (technical label, score and training data, for display).
  - `Phrase` — words that play one part in a clause: `first_token`, `last_token` (inclusive, global), `role: PhraseRole` (`subject`, `predicate`, `object`, `recipient`, `detail`, `connector`), `label` (for display), `clause: u32` (its main word), `clause_label`, `depth: u32` (0 for a main clause).
  - Single-word `analyze` / `analyze_with_context` responses never carry syntax by definition (no sentence context is parsed).

### 3.2 Concrete JSON Examples

#### Example A: German Compound with _Fugenlaute_ (`Arbeitsvertragsrecht`)

```json
{
  "query_surface": "Arbeitsvertragsrecht",
  "normalized_surface": "Arbeitsvertragsrecht",
  "detected_script": "Latin",
  "language_candidates": [{ "language": "de", "score": 0.99 }],
  "parses": [
    {
      "rank": 1,
      "language": "de",
      "score": 0.94,
      "lemma": "Arbeitsvertragsrecht",
      "lemma_unvocalized": null,
      "pos": "NOUN",
      "gloss": "employment contract law",
      "root": null,
      "pattern": null,
      "unimorph_tags": ["N", "NEUT", "SG", "NOM"],
      "morphemes": [
        {
          "morpheme_type": "Stem",
          "surface": "Arbeit",
          "citation": "Arbeit",
          "gloss": "work",
          "span": { "byte_start": 0, "byte_end": 6, "utf16_start": 0, "utf16_end": 6 },
          "is_non_concatenative": false,
          "features": ["N"]
        },
        {
          "morpheme_type": "LinkingElement",
          "surface": "s",
          "citation": "-s-",
          "gloss": "Fugenlaut",
          "span": { "byte_start": 6, "byte_end": 7, "utf16_start": 6, "utf16_end": 7 },
          "is_non_concatenative": false,
          "features": ["LNK"]
        },
        {
          "morpheme_type": "Stem",
          "surface": "vertrag",
          "citation": "Vertrag",
          "gloss": "contract",
          "span": { "byte_start": 7, "byte_end": 14, "utf16_start": 7, "utf16_end": 14 },
          "is_non_concatenative": false,
          "features": ["N"]
        },
        {
          "morpheme_type": "LinkingElement",
          "surface": "s",
          "citation": "-s-",
          "gloss": "Fugenlaut",
          "span": { "byte_start": 14, "byte_end": 15, "utf16_start": 14, "utf16_end": 15 },
          "is_non_concatenative": false,
          "features": ["LNK"]
        },
        {
          "morpheme_type": "Stem",
          "surface": "recht",
          "citation": "Recht",
          "gloss": "law",
          "span": { "byte_start": 15, "byte_end": 20, "utf16_start": 15, "utf16_end": 20 },
          "is_non_concatenative": false,
          "features": ["N", "NEUT", "SG"]
        }
      ],
      "notes": "Recursive compound (Arbeit + -s- + Vertrag + -s- + Recht)"
    }
  ],
  "elapsed_us": 1420
}
```

#### Example B: Unvocalized Arabic Stacked Clitics + Root & Pattern (`وبكتابهم`)

```json
{
  "query_surface": "وبكتابهم",
  "normalized_surface": "وبكتابهم",
  "detected_script": "Arabic",
  "language_candidates": [
    { "language": "ar", "score": 0.91 },
    { "language": "fa", "score": 0.06 },
    { "language": "ur", "score": 0.03 }
  ],
  "parses": [
    {
      "rank": 1,
      "language": "ar",
      "score": 0.96,
      "lemma": "كِتَاب",
      "lemma_unvocalized": "كتاب",
      "pos": "NOUN",
      "gloss": "book",
      "root": "ك-ت-ب",
      "pattern": "فِعَال",
      "unimorph_tags": ["N", "MASC", "SG", "GEN", "PSS3MP"],
      "morphemes": [
        {
          "morpheme_type": "Proclitic",
          "surface": "و",
          "citation": "وَ",
          "gloss": "and",
          "span": { "byte_start": 0, "byte_end": 2, "utf16_start": 0, "utf16_end": 1 },
          "is_non_concatenative": false,
          "features": ["CONJ"]
        },
        {
          "morpheme_type": "Proclitic",
          "surface": "ب",
          "citation": "بِ",
          "gloss": "with/in",
          "span": { "byte_start": 2, "byte_end": 4, "utf16_start": 1, "utf16_end": 2 },
          "is_non_concatenative": false,
          "features": ["ADP"]
        },
        {
          "morpheme_type": "Root",
          "surface": "ك-ت-ب",
          "citation": "ك-ت-ب",
          "gloss": "writing",
          "span": { "byte_start": 4, "byte_end": 12, "utf16_start": 2, "utf16_end": 6 },
          "is_non_concatenative": true,
          "features": []
        },
        {
          "morpheme_type": "Pattern",
          "surface": "فِعَال",
          "citation": "فِعَال",
          "gloss": "nominal pattern",
          "span": { "byte_start": 4, "byte_end": 12, "utf16_start": 2, "utf16_end": 6 },
          "is_non_concatenative": true,
          "features": ["SG"]
        },
        {
          "morpheme_type": "Enclitic",
          "surface": "هم",
          "citation": "هُم",
          "gloss": "their (m.pl)",
          "span": { "byte_start": 12, "byte_end": 16, "utf16_start": 6, "utf16_end": 8 },
          "is_non_concatenative": false,
          "features": ["PSS3MP"]
        }
      ],
      "notes": null
    }
  ],
  "elapsed_us": 1850
}
```

---

### 3.3 Evidence and Sources

Readers who cite a reading need to know how it was reached. Every `CandidateParse` carries one label:

| `Evidence`    | Meaning                                                         | Examples                                                                                                                    |
| :------------ | :-------------------------------------------------------------- | :-------------------------------------------------------------------------------------------------------------------------- |
| `Attested`    | A dataset lists this surface under this lemma                   | `morph_forms` rows; Arabic stems without affixes                                                                            |
| `Derived`     | Regular rules applied to a listed lemma                         | Arabic stem + clitics or endings; Persian suffixes; separable verbs; ezafe between two listed words                         |
| `Conjectured` | The word is not listed; the analysis is inferred from its parts | Unlisted German compounds; unlisted English derivations; Nastaliq splits; stacked classical and colloquial Arabic fallbacks |

- When one parse of a surface is `Attested`, other parses of the same surface with the same language, lemma and POS take that label too, since they only add a finer segmentation. Arabic is excluded.
- A `Conjectured` word has no dictionary definition, so its gloss must say what it is: `literally: hand + writing + …` (de) or `formed from contextual: …` (en).
- Shells show the label in plain language, followed by `sources`.

---

## 4. Linguistic Analysis Architecture by Family

### 4.1 German (`de`) & English (`en`)

- **German (`analyzers/german.rs`)**:
  1. **Direct Inflection Lookup**: Exact surface lookup in `surface.fst` → `morph_forms` table (built from DEMorphy + UniMorph `deu` + Kaikki `de`). Handles umlaut alternations (`Haus→Häuser`, `groß→größeren`) and strong verb ablaut (`schreiben→geschrieben`) directly without lossy stemming.
  2. **Separable Verb Prefix Resolution**: Detects `ge-` and `-zu-` infixation after known separable prefixes (`ab-`, `an-`, `auf-`, `aus-`, `ein-`, `mit-`, `nach-`, `vor-`, `weg-`, `zu-`, `zurück-`, `zusammen-`, etc.), reconstructing `<prefix> + <base_verb>` (e.g., `aufgemacht → auf- + ge- + mach + -t`, lemma `aufmachen`; `zurückzukommen → zurück- + zu- + komm + -en`, lemma `zurückkommen`).
  3. **Recursive Compound Splitting with _Fugenlaute_**: Uses a Rust port of **CharSplit**'s character n-gram boundary probability scorer (`charsplit.fst`) combined with `stems.fst` lexical validation. Tests split points with candidate linking elements (`∅`, `s`, `es`, `n`, `en`, `er`, `e`) recursively down to minimum stem length 3, validating that the right-most head determines POS, gender, and inflectional case/number.
     - Derivational endings (`-schaft`, `-heit`, `-ung`) are suffixes, never compound heads: `Sprachwissenschaft` is Sprach + wissen + schaft.
     - A first part that lost its final `-e` (`Sprach-` from `Sprache`) is accepted only when no other split exists, and only at the outermost level. Applied more widely it over-splits (`Mitt+elb+ein`).
     - Verb forms are never split as noun compounds.
  4. **Derivational Decomposition**: Strips productive prefixes (`un-`, `ver-`, `be-`, `ent-`, `er-`, `miss-`, `zer-`) and suffixes (`-heit`, `-keit`, `-ung`, `-schaft`, `-lich`, `-bar`, `-ig`, `-isch`) when the inner stem is verified in `stems.fst`.
- **English (`analyzers/english.rs`)**:
  1. **Direct Inflection & Irregulars**: Exact lookup in `surface.fst` → `morph_forms` (UniMorph `eng` + Kaikki `en`) for irregular verbs/plurals (`went`, `brought`, `children`) and orthographic allomorphy (`running`, `happiest`).
     Of the 90,000 entries, words that occur more than once in the English-EWT training split are kept whatever their rank, because everyday words (`because`, `their`) have short Wiktionary entries; `am`, `these` and US spellings are taken from form-of entries. The reading an everyday word usually has in that treebank ranks first (`his` before the plural of `hi`, `saw` as "see").
  2. **Multi-Affix Derivational Peel**: Iterative prefix/suffix transducer (`morph.rfst` / affix rules) validated against `stems.fst` with orthographic restoration rules (silent-`e` restoration, `i↔y`, consonant doubling) so words like `unbelievably` (`un- + believe + -able + -ly`) and `misunderstandings` (`mis- + under- + stand + -ing + -s`) decompose accurately into their full morpheme chain.

### 4.2 Arabic (`ar`)

- **Normalization (`normalize.rs`)**:
  - Strips tashkil/harakat (`U+064B..U+065F`, `U+0670`) and tatweel (`U+0640`) for lookup while preserving original character offsets for span mapping.
  - Normalizes alif variants (`أ إ آ ٱ → ا`) and alif maqsura/ya (`ى → ي`) for relaxed index lookup, while scoring exact orthographic matches higher during ranking (so `أكتب` prefers Form I/IV over unhamzated forms).
- **3-Part Table-Driven Analyzer (`analyzers/arabic.rs`)**:
  - Follows the **CAMeL Morph / Buckwalter** 3-part architecture, which maps directly to sub-2ms Rust execution without a monolithic C++ FST:
    1. **Prefix Segmentation**: Enumerate valid proclitic + verbal/nominal prefix strings `P` (length `0..=4` chars, e.g., `و + ب`, `ف + س + أ`, `ل + ال` with `ل + ال → لل` orthographic rule) via an in-memory prefix trie (~500 entries).
    2. **Suffix Segmentation**: Enumerate valid inflectional suffix + enclitic strings `S` (length `0..=5` chars, e.g., `ون`, `ات`, `هم`, `ها`, `ين`) via a reverse suffix trie (~600 entries).
    3. **Stem Lookup**: Query the remaining substring `M` in `stems.fst` → SQLite `arabic_stems` table (handling `ة↔ت` stem-final alternation before suffixes, e.g., `مدرسة + هم → مدرستهم`).
    4. **Compatibility Bitset Check (`AB`, `BC`, `AC`)**: Verify in O(1) using precompiled bitsets loaded into RAM (~150 KB) that `(prefix_cat, stem_cat) ∈ AB`, `(stem_cat, suffix_cat) ∈ BC`, and `(prefix_cat, suffix_cat) ∈ AC`.
       CAMeL keys fold `ة` to `ه`. Lookup uses the folded key, and a typed `ة` then accepts only rows whose vocalized ending has `ة`. A typed `ه` accepts both, because the dots are often left out.
    5. **Root, Pattern & Broken Plural Extraction**: Join each valid stem entry with its pre-extracted `root` (e.g., `ك-ت-ب`, `د-ر-س`, `خ-ر-ج`), `pattern` (e.g., `فِعَال`, `مَفَاعِل`, `اِسْتِفْعَال`), and `is_broken_plural` flag from `arabic_stems` + `lemmas`.
  - **Ranking**: Unvocalized Arabic is inherently ambiguous (e.g., `كتب` → _books_ [broken plural] vs. _he wrote_ [Form I past] vs. _was written_). All valid parses are retained and ranked by `log P(lemma, class)` minus three costs, all in natural-log units:
    - _Frequency:_ CAMeL's own `pos_lex_logprob` corpus counts, stored in `lemmas.log_freq`. CAMeL classes that share one UPOS are summed. Lemmas without counts get −14.0 if Wiktionary or Apertium lists them, else −15.0 (one occurrence is −13.13).
    - _Spelling:_ a letter that contradicts the reading costs 6; a left-off hamza 1; undotted `ة`/`ي` 2.
    - _Affixes and rare forms:_ each clitic or affix, imperative, passive, first/second person and dual have a fixed cost (`affix_cost`, `feature_cost` in `arabic.rs`). A ة that belongs to the dictionary form (`مُقَدِّمَة`) costs half as much as one added to another word (`مُقَدَّم` + ة).
    - Context is not used yet. Tried on the tuning half and rejected because they rank worse: favouring verbs at the start of a sentence, a cost for broken plurals, and sharing one count between numbered homographs.
  - **Order of meanings**: CAMeL lists a lemma's English meanings alphabetically, and a pack keeps three. `data_pipeline/common/gloss_order.py` first sorts them by how many senses of that English word Wiktionary translates with this Arabic word, then by the sense order of the Arabic Wiktionary entry. It never adds a meaning. Without evidence the source order stays.
  - **Measured** with `data_pipeline/common/score_readings.py` on the held-out half of UD PUD (the same sentences in both languages; names, numerals and symbols not scored): first reading right in lemma and word class `ar` 80.3 %, `de` 71.1 %; lemma alone 93.0 % and 84.9 %. Before this ranking `ar` scored 52.8 %. Much of the remaining `ar` gap is labelling: CAMeL calls `مع`, `بعد`, `خلال` nouns, UD prepositions.

#### 4.2.1 Traditional Morphology (ṣarf, `sarf.rs`)

`Engine::sarf(lemma_id, tags, pattern)` describes an Arabic reading the way Arabic grammars do. Nothing in it is a guess: whatever the pack does not record is left out.

- **Facts**, each with its Arabic term and a plain English note: this form (`فعل مضارع مرفوع`), build (`ثلاثي مجرد`), verb family (`باب نَصَرَ يَنْصُرُ`), measure (`فَعَلَ يَفْعُلُ`), root type (`أجوف واوي`), and for nouns their kind (`اسم فاعل`, `مصدر`, `اسم تفضيل`) and number (`جمع تكسير`).
- **Short conjugation** of verbs: past, present, verbal noun, participles, both passives, command, prohibition. For nouns: singular and plurals with their measures.
- **Fourteen persons** in the past, present and command, in the traditional order.
- **Sources**: verb forms are assembled from CAMeL's own prefixes, stems and suffixes through the compatibility tables of §4.2, the same path that reads them. Middle vowels, verbal nouns and participles come from Wiktionary, else from CAMeL nouns on the measure that is reserved for them (`data_pipeline/common/sarf.py`). The command of `أَفْعَلَ` is derived from the jussive (`تُحْزِنْ` → `أَحْزِنْ`), because CAMeL's command stems give `اِحْزِنْ`.
- **Measured** against Wiktionary's conjugation tables, for the 5,453 verbs found in both: 139,791 of 140,119 forms agree (99.8 %). Most differences are verbs with two accepted spellings or vowels.

### 4.3 Persian (`fa`) & Urdu (`ur`)

- **Character Normalization (`normalize.rs`)**:
  - Canonicalizes Arabic presentation forms to Perso-Arabic standard: `ك (U+0643) → ک (U+06A9)`, `ي (U+064A) / ى (U+0649) → ی (U+06CC)`, `ؤ → و` (fallback), strips Arabic diacritics except Urdu/Persian ezafe kasra (`U+0650`) which is captured as a morphological feature before stripping.
- **Persian (`analyzers/persian.rs`)**:
  1. **`ZWNJ` (`U+200C`) Tolerance & Restoration**: Queries both the original form and a ZWNJ-stripped/restored lattice. Recognizes `می` / `نمی` verb prefixes, plural `ها` / `های`, comparative `تر` / `ترین`, and present perfect enclitics `ام` / `ای` / `است` / `ایم` / `اید` / `اند` regardless of whether the writer typed a `ZWNJ`, a regular space, or concatenated them (`میروم` ↔ `می‌روم`, `کتابها` ↔ `کتاب‌ها`).
  2. **Clitics & _Ezafe_**: Strips enclitic pronouns (`م/ت/ش/مان/تان/شان`), indefinite/ezafe `ی` (`دانشگاه‌های`), and copula clitics, validating the remaining stem via `morph.rfst` (compiled from `apertium-pes`) + `stems.fst` (Hazm + Kaikki `fa`).
     The past has no ending for "he/she" (`گفت`, `می‌کرد`). When nothing else explains a word, `ی` is read as ezafe after `ا`/`و` (`جای`) and otherwise as "a, some" (`مدتی`, `کسانی`, `کتابهایی`).
  3. **Light Verb / Compound Recognition**: Uses the optional surrounding context window to detect Persian compound/light verbs (e.g., `انجام دادن`, `شروع کردن`, `استفاده کردن`) when the selected token is the nominal preverb or light verb.
- **Urdu (`analyzers/urdu.rs`)**:
  1. **Direct / Oblique / Vocative Inflections**: Uses `morph.rfst` (compiled from `apertium-urd`) + UniMorph `urd` + Kaikki `ur` to distinguish direct vs. oblique singular/plural (`لڑکا / لڑکے / لڑکوں`, `کتاب / کتابیں / کتابوں`, `شہر / شہروں`).
  2. **_Ezafe_ Constructions**: Detects both explicit kasra (`وزیرِاعظم`, `قابلِتوجہ`) and unmarked/space-separated ezafe bigrams in context, tagging the ezafe linker (`Enclitic`, gloss `"of (ezafe)"`, feature `EZ`).
  3. **Nastaliq Space-Omission Handling**: In Urdu digital text, non-joining final characters (`ا د ڈ ذ ر ڑ ز ژ و ے`) visually separate words in Nastaliq without an ASCII space, causing writers to omit spaces (`اسنے` for `اس نے`, `پڑھتاہے` for `پڑھتا ہے`, `ہوجاتا` for `ہو جاتا`). When direct lookup fails or has low confidence, the analyzer runs a constrained 2-way/3-way split at non-joining character boundaries validated by `stems.fst` + closed-class postposition/auxiliary set (`نے، کو، سے، میں، پر، کا، کی، کے، ہے، ہیں، تھا، تھی، تھے، گا، گی، گے`).

### 4.4 Typed Vowel Marks (`vowels.rs`)

Lookup ignores short vowels, so `عِلْم` and `عَلَم` fetch the same candidates. Marks the reader typed are then compared with each candidate, letter by letter:

- **Evidence:** short vowels, sukun, tanwin (by vowel quality), shadda, and in Arabic a written `أ`/`إ`/`آ`. A mark missing on either side is neutral. So is shadda on a sun letter after the article.
- **Scoring:** each contradiction multiplies the score by 0.55 (at most three times). A reading that confirms no mark keeps 94 % of its score. Contradicted readings rank lower but are never removed.
- **Comparison form:** the vocalized form when the pack has one, otherwise the romanization (`fa`, some `ur`). Romanized comparison stops at the first letter it cannot place, so an uncertain alignment never counts against a reading.
- **Final kasra (`fa`/`ur`):** `کتابِ` marks ezafe. Nominal readings get an `EZ` enclitic; others rank lower.
- **Medial kasra (`ur`):** it is read as ezafe only if both sides have at least two letters, and, when the whole word is itself listed, only if both sides are listed too.

With no marks typed, scores are unchanged.

### 4.5 Vowels for Whole Sentences (`vocalize/`, `ar`)

`analyze_sentence_with_vowels` writes out every vowel of an Arabic sentence, case and mood endings (iʿrāb) included, as `TokenAnalysis.vocalization`. The letters stay as typed.

- **Model:** Ichkil v0.3.0 (maintainer choice, 2027-01-01; it replaced a BiLSTM trained by this project). It reads the sentence letter by letter, punctuation included, and gives each letter a probability for each of 16 marks. `vocalize/network.rs` runs it in plain Rust; `vocalize.bin` holds its weights as int8, which costs no accuracy. Tests compare the output with ONNX Runtime's.
- **Shown form:** the model's own choice, in the spelling conventions of printed vowelled text. A dictionary form (§4.2) within 1 nat of it is shown instead. Allowing only dictionary forms was worse: 12.3 % of words wrong on news instead of 10.9 %. Names and other words the dictionary lacks are vowelled too. Marks the reader typed are kept.
- **Readings:** the dictionary form that fits the model's probabilities best moves its reading to the front. Spellings of one sound count as equal (`فِي` and `في`, `كتابًا` and `كتاباً`). Among words written alike with the same vowels (`طَالِب` "student", "requesting") the commoner one wins. When the shown form is not in the dictionary, the reading keeps its own vowels.
- **Joining:** before a word starting with hamzat al-wasl the helping vowel is written (`قَالَتِ الْمَرْأَةُ`).
- **Quranic spelling:** `ٱلْكِتَٰبُ`, `ٱلصَّلَوٰةَ` and `ءَامَنَ` are looked up in today's spelling (`الْكِتَاب`), and a vocative `يَٰ` is taken off the word it is written onto. A word the writer vowelled is shown exactly as typed; when most of a sentence is vowelled, so is every word that carries any mark.
- **Doubt:** `uncertain` is set when the word's least certain letter has a probability under 0.7.
- **The apps never change these vowels.** They used to correct them from the sentence tree and CATT; measured on news after this change, that raised the share of wrong words from 9.2 % to over 20 %.
- **Measured** (share of words with any wrong vowel; `data_pipeline/vocalize/score.py`, through the engine):

  | Texts                                      |                                Ichkil | Previous model |
  | :----------------------------------------- | ------------------------------------: | -------------: |
  | Classical (Tashkeela benchmark test split) | **4.6 %** (2.5 % ignoring the ending) |          7.8 % |
  | Modern news (WikiNews)                     |                    **10.6 %** (5.7 %) |         26.9 % |

  Ichkil's authors report that both tests were removed from its training texts; this was not checked. 6.6 % of classical and 12.2 % of news words are flagged as uncertain, which catches 58 % of all errors. On the held-out half of PUD the first reading is right for 81.0 % of words (80.1 % before). Links on PUD went from 77.5 % to 77.1 % right, because the parser was trained with the previous model's choices.

- **Time:** about 14 ms for 24 words and 68 ms for 128 on an M1 Pro, lookup included (`benches/vowels_bench.rs`). That is over the limit for lookups (§1), so vowels are a call of their own: `analyze_sentence` leaves them out and stays within the limit. The UniFFI `analyze_sentence` includes them; the apps call it in the background, after the word itself is shown.
- **Failure:** a pack without `vocalize.bin` gives `None`; a damaged file fails the pack load.

---

## 5. Offline Pack Format: SQLite Schema & Binary FST Strategy

Each language pack is a self-contained directory `<lang>.pack/` (distributable as an uncompressed `.zip` / `.poppypack` archive so internal files can be `mmap`'d directly or extracted once on install).

### 5.1 Pack Contents & Size

| File            | Purpose                                                                                                                                                  | Typical Size           | Loading Strategy                                                            |
| :-------------- | :------------------------------------------------------------------------------------------------------------------------------------------------------- | :--------------------- | :-------------------------------------------------------------------------- |
| `manifest.json` | Pack version, language, schema version, SHA-256 checksums, dataset licenses, row counts                                                                  | `< 4 KB`               | Read once on open                                                           |
| `lexicon.db`    | Read-only SQLite DB (lemmas, glosses, UniMorph tags, roots/patterns, compatibility tables)                                                               | `8 – 59 MB`            | `rusqlite` (`OPEN_READ_ONLY`, `PRAGMA mmap_size = 67108864`, `immutable=1`) |
| `surface.fst`   | BurntSushi `fst::Map` mapping `normalized_surface -> u64` (row ID or offset)                                                                             | `1 – 6 MB`             | `memmap2::Mmap` (zero-copy)                                                 |
| `stems.fst`     | BurntSushi `fst::Map` mapping `stem -> u64` (stem ID + packed frequency/POS bits)                                                                        | `0.5 – 3 MB`           | `memmap2::Mmap` (zero-copy)                                                 |
| `charsplit.fst` | _(German only)_ BurntSushi `fst::Map` of n-gram split scores (fixed-point `u64`)                                                                         | `0.5 – 2 MB`           | `memmap2::Mmap` (zero-copy)                                                 |
| `morph.rfst`    | _(Optional per lang)_ Pure-Rust weighted FST (`rustfst`) or `.hfstol` (`hfst-rs`) from Apertium                                                          | `1 – 5 MB`             | Loaded behind `TransducerBackend` trait                                     |
| `syntax.bin`    | _(Optional per lang; required for `de` since S1)_ int8 dependency-parser weights, format v1 (`POPSYN1\0`) — see [§10.4](#104-syntaxbin-binary-layout-v1) | `≤ 1 MB` (de: ~330 KB) | Read once on pack open; dequantized to f32 in RAM                           |
| `vocalize.bin`  | _(Required for `ar`)_ int8 vowelling model, format v2 (`POPVOC2\0`) — see [§4.5](#45-vowels-for-whole-sentences-vocalize-ar)                             | `~6 MB`                | Read once on pack open                                                      |
| **Total**       |                                                                                                                                                          | **`10 – 61 MB`**       | No hard limit; reported by `verify_pack.py`                                 |

### 5.2 Canonical SQLite Schema (`lexicon.db`)

```sql
PRAGMA page_size = 4096;
PRAGMA journal_mode = OFF;
PRAGMA synchronous = OFF;

-- Pack provenance, schema compatibility, and mandatory license attribution
CREATE TABLE pack_meta (
    key   TEXT PRIMARY KEY,
    value TEXT NOT NULL
) WITHOUT ROWID;
-- Required keys: 'lang', 'pack_version', 'schema_version', 'built_at', 'datasets_json', 'licenses_summary'

-- Dictionary lemmas
CREATE TABLE lemmas (
    id                INTEGER PRIMARY KEY,
    lemma             TEXT NOT NULL,          -- Citation form (vocalized for AR)
    lemma_unvocalized TEXT,                   -- Unvocalized form (AR/FA/UR)
    pos               TEXT NOT NULL,          -- Universal POS (NOUN, VERB, ADJ, ...)
    gloss             TEXT NOT NULL,          -- Concise English gloss
    root              TEXT,                   -- Semitic root (e.g. 'ك-ت-ب')
    pattern           TEXT,                   -- Default pattern (e.g. 'فِعَال')
    log_freq          REAL NOT NULL DEFAULT -10.0,
    vocalized         TEXT,                   -- Fully marked headword (UR, some FA; 1.2.0)
    translit          TEXT,                   -- Romanized headword from the source (FA/UR; 1.2.0)
    source_mask       INTEGER NOT NULL DEFAULT 0 -- Bit i = entry i of datasets_json (1.2.0)
);
CREATE INDEX idx_lemmas_unvoc ON lemmas(lemma_unvocalized) WHERE lemma_unvocalized IS NOT NULL;

-- Pre-compiled inflected / derived forms (DE, EN, FA, UR, and high-freq AR cache)
CREATE TABLE morph_forms (
    id                INTEGER PRIMARY KEY,
    surface_norm      TEXT NOT NULL,
    lemma_id          INTEGER NOT NULL REFERENCES lemmas(id),
    unimorph_tags     TEXT NOT NULL,          -- Semicolon-delimited UniMorph 4.0 tags, e.g. 'N;PL;GEN'
    morphemes_json    TEXT NOT NULL,          -- Compact morpheme arrays, see below (1.2.0)
    score_prior       REAL NOT NULL DEFAULT 0.0,
    source_mask       INTEGER NOT NULL DEFAULT 0 -- Datasets that list this form (1.2.0)
);
CREATE INDEX idx_morph_forms_surface ON morph_forms(surface_norm);

-- Arabic 3-part analyzer tables (populated for lang='ar'; empty for others)
CREATE TABLE arabic_affixes (
    id                INTEGER PRIMARY KEY,
    kind              TEXT NOT NULL CHECK (kind IN ('prefix', 'suffix')),
    surface_norm      TEXT NOT NULL,          -- Unvocalized surface
    vocalized         TEXT NOT NULL,
    cat_id            INTEGER NOT NULL,       -- Category ID for AB/BC/AC compatibility bitset
    morphemes_json    TEXT NOT NULL,          -- Proclitic/prefix or suffix/enclitic breakdown
    unimorph_tags     TEXT NOT NULL,
    score_prior       REAL NOT NULL DEFAULT 0.0
);
CREATE INDEX idx_ar_affixes_kind_surf ON arabic_affixes(kind, surface_norm);

CREATE TABLE arabic_stems (
    id                INTEGER PRIMARY KEY,
    surface_norm      TEXT NOT NULL,
    vocalized         TEXT NOT NULL,
    lemma_id          INTEGER NOT NULL REFERENCES lemmas(id),
    cat_id            INTEGER NOT NULL,
    pattern           TEXT,
    unimorph_tags     TEXT NOT NULL,
    is_broken_plural  INTEGER NOT NULL DEFAULT 0,
    score_prior       REAL NOT NULL DEFAULT 0.0
);
CREATE INDEX idx_ar_stems_surf ON arabic_stems(surface_norm);
CREATE INDEX idx_ar_stems_lemma ON arabic_stems(lemma_id);  -- crate::sarf

-- Precompiled compatibility matrices (AB, BC, AC) stored as compact binary bitsets
CREATE TABLE arabic_compat (
    matrix_name       TEXT PRIMARY KEY CHECK (matrix_name IN ('AB', 'BC', 'AC')),
    rows              INTEGER NOT NULL,
    cols              INTEGER NOT NULL,
    bitset_blob       BLOB NOT NULL
) WITHOUT ROWID;

-- Medieval dictionary articles, by root (Arabic only; optional, schema stays 1.2.0)
CREATE TABLE classical_articles (
    id                INTEGER PRIMARY KEY,
    title             TEXT NOT NULL,
    author            TEXT NOT NULL,          -- Name and year of death
    text_z            BLOB NOT NULL           -- zlib UTF-8; lines separated by \n
);
CREATE TABLE classical_roots (
    root              TEXT NOT NULL,          -- As in lemmas.root ('ك-ت-ب')
    article_id        INTEGER NOT NULL REFERENCES classical_articles(id),
    PRIMARY KEY (root, article_id)
) WITHOUT ROWID;

-- Traditional morphology (Arabic only; optional, schema stays 1.2.0). Lists are joined with '،'.
CREATE TABLE sarf_verbs (
    lemma_id          INTEGER PRIMARY KEY REFERENCES lemmas(id),
    vowels            TEXT,                   -- Middle vowels, past~present: 'a~u'; NULL if unknown
    masdars           TEXT NOT NULL,
    active            TEXT NOT NULL,          -- Participles
    passive           TEXT NOT NULL
);
CREATE TABLE sarf_derived (
    lemma_id          INTEGER NOT NULL REFERENCES lemmas(id),
    kind              TEXT NOT NULL CHECK (kind IN ('masdar', 'active', 'passive', 'elative')),
    verb_id           INTEGER REFERENCES lemmas(id),  -- NULL for 'elative'
    UNIQUE (lemma_id, kind, verb_id)
);

-- Light-verb / multi-word expression patterns (Persian, Urdu, German separable verbs)
CREATE TABLE mwe_patterns (
    id                INTEGER PRIMARY KEY,
    head_norm         TEXT NOT NULL,          -- Trigger word (e.g. 'انجام' or 'auf')
    partner_lemma     TEXT NOT NULL,          -- Partner verb/noun (e.g. 'دادن' or 'machen')
    combined_lemma    TEXT NOT NULL,
    gloss             TEXT NOT NULL,
    pos               TEXT NOT NULL
);
CREATE INDEX idx_mwe_head ON mwe_patterns(head_norm);
```

**Schema 1.2.0** (the engine still loads 1.0.0 and 1.1.0 packs, without sources or vowel data):

- `source_mask` lets every reading name its datasets. `verify_pack.py` rejects rows without a valid mask.
- `classical_roots` is computed when the pack is built. The dictionaries spell doubled, hollow and weak roots their own way (`عد`, `دار`, `علا`); where such a spelling could belong to another root, the link is made only if the article itself uses the root's letters (`data_pipeline/common/classical.py`).
- `morph_forms.morphemes_json` holds arrays, `[code, surface]` or `[code, surface, gloss]`, with `S` = Stem, `P` = Prefix, `X` = Suffix and any other type spelled out. A stem gloss is left out when it equals the lemma's short gloss (its first clause, at most 32 characters). An empty string means no stored segmentation. This is lossless and makes room for etymologies in the `de` and `en` packs. `arabic_affixes.morphemes_json` keeps the object form.
- In `fa` and `ur`, words that share a spelling and POS but not an etymology (`گل` _gol_ "flower", _gel_ "clay") have separate `lemmas` rows. Only their citation forms are listed for each; inflected forms stay with the first.

### 5.3 Binary FST Loading Strategy

1. **Zero-Copy Index (`fst` crate)**: `surface.fst`, `stems.fst`, and `charsplit.fst` are opened with `memmap2::Mmap` and wrapped in `fst::Map<Mmap>`. Lookups take `< 5 µs` with zero heap allocation and OS-managed page caching.
2. **Transducer Abstraction (`TransducerBackend` trait)**:
   ```rust
   pub trait TransducerBackend: Send + Sync {
       fn analyze(&self, surface: &str) -> Vec<TransducerOutput>;
   }
   ```
   - Default backend: `rustfst` (`.rfst` compiled from Apertium AT&T text FSTs during Python ETL) — 100% pure Rust, zero C++ cross-compilation risk.
   - Optional benchmarked backend: `divvun/hfst-rs` (`.hfstol` memory-mapped) — lower RAM footprint if `rustfst` heap usage exceeds mobile memory budgets (`> 25 MB` RSS per loaded pack).

---

## 6. Script Detection & Language Disambiguation

When the user selects a word without specifying a language, `morph-core` determines candidate languages in `< 0.2 ms`:

### 6.1 Stage 1: Unicode Script Segmentation

Scan codepoints of `query_surface` (ignoring punctuation and whitespace):

- **Latin (`U+0041..U+024F`)**: Candidate set `{de, en}`.
  - Disambiguation signals:
    - German-exclusive characters (`ä ö ü ß Ä Ö Ü`) → `+0.80` to `de`.
    - Title-case mid-sentence noun heuristic (when `context` is provided and token is not sentence-initial) → `+0.35` to `de`.
    - Exact lexicon hit in `de` vs `en` `surface.fst` + `stems.fst` + context-window token hit ratio (up to 6 surrounding words).
- **Arabic Script (`U+0600..U+06FF`, `U+0750..U+077F`, `U+FB50..U+FDFF`, `U+FE70..U+FEFF`)**: Candidate set `{ar, fa, ur}`.

### 6.2 Stage 2: Arabic vs. Persian vs. Urdu Disambiguation

Because Arabic, Persian, and Urdu share thousands of loanwords (e.g., `کتاب`, `سلام`, `علم`, `مدرسه`), disambiguation uses a deterministic weighted scoring model:

| Signal                                                                                                    |                                                                   Arabic (`ar`)                                                                   |   Persian (`fa`)   | Urdu (`ur`) |
| :-------------------------------------------------------------------------------------------------------- | :-----------------------------------------------------------------------------------------------------------------------------------------------: | :----------------: | :---------: |
| Urdu-exclusive codepoints: `ٹ ڈ ڑ ں ے ہ ھ ۂ ۓ` (`U+0679, 0688, 0691, 06BA, 06D2, 06C1, 06BE, 06C2, 06D3`) |                                                                `0.0` (eliminated)                                                                 | `0.0` (eliminated) |   `+1.00`   |
| Perso-Urdu codepoints: `پ چ ژ گ` (`U+067E, 0686, 0698, 06AF`)                                             |                                                                `0.0` (eliminated)                                                                 |      `+0.50`       |   `+0.50`   |
| Persian-standard `ک` (`U+06A9`) or `ی` (`U+06CC`)                                                         |                                                                      `-0.30`                                                                      |      `+0.35`       |   `+0.35`   |
| Arabic-standard `ك` (`U+0643`), `ي` (`U+064A`), `ة` (`U+0629`), `أ/إ/آ` with tanwin/tashkil               |                                                                      `+0.45`                                                                      |      `-0.15`       |   `-0.20`   |
| `ZWNJ` (`U+200C`) present in token or context                                                             |                                                                      `-0.20`                                                                      |      `+0.60`       |   `+0.10`   |
| Arabic definite article `الـ` at token start                                                              |                                                                      `+0.35`                                                                      |      `+0.05`       |   `+0.05`   |
| **Context Window Voting** (up to ±5 tokens around selection)                                              | Score all context tokens with the table above + function-word sets (`في، من، على، هذا` vs `است، در، به، را، که` vs `ہے، میں، کا، کی، کے، نے، سے`) |                    |             |

### 6.3 Multi-Language Ambiguity Fallback

- If the top language score exceeds the runner-up by `>= 0.25`, `morph-core` runs only the top language (for speed).
- If scores are within `0.25` (e.g., isolated single word `کتاب` with no context), `morph-core` analyzes the top-2 (or all 3) loaded candidate languages, interleaves parses by combined `language_prior * parse_score`, and tags each `CandidateParse` with its `language` so the UI displays a language badge (`AR` / `FA` / `UR`).
- Users may also pin an explicit `language_hint: Option<Language>` to bypass auto-detection.

---

## 7. UniFFI Interface (`crates/morph-uniffi`)

We use **UniFFI proc-macros** (`uniffi = "0.28"`) in `crates/morph-uniffi/src/lib.rs` to avoid `.udl`/Rust drift. All types are immutable value records (`Send + Sync`), and `MorphEngine` is exposed as an `Arc`-backed UniFFI `Object`.

### 7.1 Rust Proc-Macro API Surface

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, uniffi::Enum)]
pub enum Language { De, En, Ar, Fa, Ur }

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum Script { Latin, Arabic, Mixed, Unknown }

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum PartOfSpeech {
    Noun, Verb, Adj, Adv, Pron, Adp, Conj, Part, Det, Num, Propn, Intj, Aux, Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum MorphemeType {
    Proclitic, Prefix, Root, Pattern, Stem, LinkingElement, Suffix, Enclitic, ZeroMorpheme,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct TextSpan {
    pub byte_start: u32,
    pub byte_end: u32,
    pub utf16_start: u32,
    pub utf16_end: u32,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct Morpheme {
    pub morpheme_type: MorphemeType,
    pub surface: String,
    pub citation: Option<String>,
    pub gloss: String,
    pub span: Option<TextSpan>,
    pub is_non_concatenative: bool,
    pub features: Vec<String>,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct CandidateParse {
    pub rank: u8,
    pub language: Language,
    pub score: f32,
    pub lemma: String,
    pub lemma_unvocalized: Option<String>,
    pub pos: PartOfSpeech,
    pub gloss: String,
    pub root: Option<String>,
    pub pattern: Option<String>,
    pub morphemes: Vec<Morpheme>,
    pub unimorph_tags: Vec<String>,
    pub notes: Option<String>,
    pub etymology: Option<EtymologyEntry>,
    pub literary_examples: Vec<LiteraryExample>,
    pub evidence: Evidence,          // Attested | Derived | Conjectured
    pub sources: Vec<String>,
    pub vocalized: Option<String>,
    pub translit: Option<String>,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct LanguageScore {
    pub language: Language,
    pub score: f32,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct AnalysisResponse {
    pub query_surface: String,
    pub normalized_surface: String,
    pub detected_script: Script,
    pub language_candidates: Vec<LanguageScore>,
    pub parses: Vec<CandidateParse>,
    pub elapsed_us: u64,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct PackInfo {
    pub language: Language,
    pub pack_version: String,
    pub schema_version: String,
    pub size_bytes: u64,
    pub licenses_summary: String,
}

#[derive(Debug, thiserror::Error, uniffi::Error)]
pub enum MorphError {
    #[error("Pack directory not found: {path}")]
    PackNotFound { path: String },
    #[error("Invalid or corrupted pack ({lang}): {reason}")]
    InvalidPack { lang: String, reason: String },
    #[error("Incompatible schema version: expected {expected}, found {found}")]
    SchemaMismatch { expected: String, found: String },
    #[error("Internal engine error: {detail}")]
    Internal { detail: String }, // Named `detail` (not `message`) to avoid Kotlin `Throwable.message` clash in UniFFI 0.28
}

#[derive(uniffi::Object)]
pub struct MorphEngine { /* inner Arc<morph_core::Engine> */ }

#[uniffi::export]
impl MorphEngine {
    #[uniffi::constructor]
    pub fn open(packs_dir: String) -> Result<Arc<Self>, MorphError>;

    pub fn loaded_packs(&self) -> Vec<PackInfo>;

    pub fn analyze(
        &self,
        surface: String,
        language_hint: Option<Language>,
        max_parses: u8,
    ) -> Result<AnalysisResponse, MorphError>;

    pub fn analyze_with_context(
        &self,
        surface: String,
        context_sentence: String,
        cursor_utf16_offset: Option<u32>,
        language_hint: Option<Language>,
        max_parses: u8,
    ) -> Result<AnalysisResponse, MorphError>;

    /// Medieval dictionary articles (title, author, text) on an Arabic root.
    pub fn classical_articles(&self, root: String) -> Result<Vec<ClassicalArticle>, MorphError>;
    /// Traditional morphology of an Arabic reading (§4.2.1), found by `CandidateParse.entry_id`.
    pub fn sarf(&self, parse: CandidateParse) -> Result<Option<Sarf>, MorphError>;
}
```

### 7.2 Swift & Kotlin Consumption

- **Swift (macOS)**: `let engine = try MorphEngine(packsDir: packsURL.path)` → `let res = try engine.analyzeWithContext(surface: word, contextSentence: sentence, cursorUtf16Offset: offset, languageHint: nil, maxParses: 5)`. Called on a background `Task.detached` so the main UI thread never blocks (even though `< 5 ms`).
- **Kotlin (Android)**: `val engine = MorphEngine(packsDir)` (singleton in `Application`) → `engine.analyze(surface = selectedText, languageHint = null, maxParses = 5u)` called on `Dispatchers.Default`.

### 7.3 Plain-Language Labels

Interface wording lives once, in `morph-core/src/labels.rs`, so every shell says the same thing. UniFFI exports it as free functions:

| Function                          | Example                                                     |
| :-------------------------------- | :---------------------------------------------------------- |
| `word_class(pos)`                 | `Noun` → "noun"                                             |
| `form_label(language, pos, tags)` | `N MASC SG` → "noun, masculine singular"                    |
| `part_label(gloss)`               | a long dictionary gloss → the short label under a word part |
| `relation_label(relation)`        | `nsubj` → "Subject of" (the shell appends the head word)    |

These are wording only. They never change a parse; raw codes stay available under "Source and codes".

---

## 8. Native OS Capture & Popup UI Specification

### 8.1 macOS Shell (`apps/macos/`)

- **Lifecycle**: Menu-bar-only app (`LSUIElement = true`, `NSStatusItem` with pack manager, hotkey config, and Accessibility permission status).
- **Global Hotkey**: Default `⌘ + ⇧ + D` (configurable) registered via Carbon `RegisterEventHotKey` (requires no Input Monitoring permission).
- **Text & Context Capture Pipeline (`AccessibilityCapture.swift`)**:
  1. Query `AXUIElementCreateSystemWide()` → `kAXFocusedUIElementAttribute`.
  2. Read `kAXSelectedTextAttribute` (the selected word).
  3. Attempt to read `kAXValueAttribute` + `kAXSelectedTextRangeAttribute` to extract the surrounding sentence (±120 chars bounded by sentence punctuation `. ! ? ؟ \n`) and compute `cursor_utf16_offset`.
  4. **Pasteboard Fallback (`PasteboardFallback.swift`)**: If the focused app does not expose `AXSelectedText` (e.g., certain Electron/PDF/browser canvas views) or returns empty, snapshot the current `NSPasteboard.general` items, synthesize `⌘C` via `CGEvent`, wait up to `80 ms` for `changeCount` increment, read the string, and restore the original pasteboard contents. Never trigger on password fields (`kAXSubroleAttribute == kAXSecureTextFieldSubrole`).
  5. **Multi-word Selection Interpretation**: A selection containing ≥ 2 whitespace-separated words is **never** analyzed as a single surface. `AccessibilityCapture.lookupTarget(from:)` rewrites it: the lookup surface becomes the **first word**, the context becomes the extracted surrounding sentence (which always contains the full selection) or, when none was available, the selection itself anchored at UTF-16 offset 0. Every selected word is listed individually in the sentence ribbon, which is attached for multi-word selections regardless of the "Show Sentence Ribbon" setting (and without its 600-char incidental-context bound); the sentence preselects the first word and clicking any word swaps the popup to that word's parses.
- **Floating Popup (`FloatingPanel.swift`)**:
  - `NSPanel` subclass with style mask `[.nonactivatingPanel, .titled, .fullSizeContentView]` (titlebar hidden), `level = .floating`, `collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary]`.
  - Positioned near the selection bounding box (`kAXBoundsForRangeParameterizedAttribute`), falling back to `NSEvent.mouseLocation`, clamped to the active `NSScreen.visibleFrame`.
  - Dismisses on `Esc`, outside click, or focus loss (unless pinned by user).
  - Header: language read, Guide, Settings, Pin, Close. `←`/`→` step through the readings and `⌘1`–`⌘9` pick one. Below it is the shared reading view (§8.3).
  - "Show lookup details" (off by default) adds rank, score and lookup time under Source; they appear nowhere else.

### 8.2 Android Shell (`apps/android/`)

- **Zero-Permission Entry Point (`ProcessTextActivity.kt`)**:
  - Registers `<intent-filter>` for `android.intent.action.PROCESS_TEXT` with `mimeType="text/plain"`.
  - Uses `@style/Theme.Poppy.Translucent` (`windowIsTranslucent = true`, no title bar) so the underlying app remains visible behind the scrim.
  - Reads `intent.getCharSequenceExtra(Intent.EXTRA_PROCESS_TEXT)` and trims surrounding punctuation.
- **Popup and app are one surface**:
  - `ReadingSession` (held by `PoppyApplication`) owns the lookup, the open tab and the selected word. Popup and app both draw it with `PoppyShell`, so nothing is recomputed or reset between them.
  - The popup is an in-window `BottomSheetScaffold` with three rests: hidden, 60 % and full height. As it rises past 60 % its handle turns into the app's search field and the bottom navigation comes in.
  - At full height with no finger down, `ProcessTextActivity` starts `MainActivity` without an animation (`NEW_TASK | CLEAR_TOP | SINGLE_TOP | NO_ANIMATION`) and finishes in `onStop`, once the app covers it. The two frames are identical, so no hand-over is visible. `Theme.Poppy` sets `windowDisablePreview` to keep a starting window from flashing in between.
  - Back from the app returns to the app the text came from. Swiping the popup down, tapping outside or pressing Back closes it.
- **Two-phase lookup**: the single word first, then `analyzeSentence(context)` when several words were selected. A typed `MorphException` from the second phase is shown above the word, which stays (`AGENTS.md §6.3`).
- **Future `AccessibilityService` Hook (`TextCaptureProvider.kt`)**:
  - All capture sources implement `interface TextCaptureProvider { fun capture(): CapturedText? }` (where `CapturedText(val surface: String, val context: String?)`).
  - Phase 5 implements `ProcessTextCaptureProvider`. A future optional `AccessibilityCaptureProvider` can plug into the exact same ViewModel/UI without touching `ReadingView` or `MorphEngineBridge`.

### 8.3 The Reading View (all platforms)

One layout serves every language and both the popup and the app. Android draws it in `ui/ReadingView.kt`; macOS and iOS share `apps/macos/Sources/UI/Reading/`, which `apps/ios/Sources/PoppyCore/Reading/` links to.

1. **Order**: the sentence with tappable words and one line saying what the current word does; then two tabs.
   - **Word**: headword, meaning, form in plain words, how it is built, other readings ("It could also be"), origin, one quotation, then "Source and codes".
   - **Sentence**: the outline of §8.4.
   - A single-word lookup shows the Word content without tabs.
2. **No bare numbers or codes**: match percentages and lookup times are not shown. Evidence (§3.3), notes and UniMorph codes sit under "Source and codes".
3. **Word parts**: each part is its written letters over a short meaning, with a coloured line on top: maroon for the part that carries the meaning, brown for what is attached to it, grey for linking sounds. An Arabic root and pattern share the same letters, so they form **one** part; the root and pattern are named below the row. (This replaces the stacked chip pair: the pair hid the letters actually written.) The root has no `√` prefix (maintainer feedback, 2026-12-21).
4. **Other readings** that would look identical to one already listed are left out; readings with the same word and meaning are told apart by their form.
5. **Classical dictionaries** (Arabic, before "Source and codes"): what medieval dictionaries say about the word's root, one closed row per dictionary with author and date. Fetched on request with `classical_articles(root)`, never with a parse, because articles run to thousands of words.
   **Traditional grammar** (Arabic, after "How it is built"): the facts and short conjugation of §4.2.1, also fetched on request. All fourteen persons open on tap. Terms are set in Noto Sans Arabic, word forms in Amiri.
6. **Origin** lists ancestors only. Cognates are relatives, not ancestors, and stay in the prose.
7. **Direction**: sentence, parts, outline and quotations run left to right for `de`/`en` and right to left for `ar`/`fa`/`ur`. English labels keep their own direction.
8. **Isolation**: every studied-language string is wrapped in `U+2068` … `U+2069`, so hyphens and mixed scripts never reorder their neighbours.
9. **Vowelled Arabic**: the sentence, its outline and the headword show the vowels of §4.5. Uncertain words are grey and say "Vowels uncertain"; the outline ends with a caution that vowels are chosen automatically.
10. **Colour** (maintainer choice, 2027-01-01): the palette of shamela.ws, parchment paper with brown and maroon ink, in light and dark. Brown (`#76542E`, dark `#C9A77F`) marks what can be tapped or is linked; maroon (`#800000`, dark `#E8938C`) marks the current word. The dark maroon is stronger than Shamela's `#C9ACAC`, which is too close to its brown to tell the two apart. Colour is never the only sign: the current word is filled, linked words are underlined.
11. **Typography**: German and English use a serif, Arabic Amiri, Persian IranNastaliq, Urdu Gulzar (maintainer choice, 2026-12-24). Arabic grammar terms use Noto Sans Arabic. These fonts ship with every app from `assets/fonts/` (SIL OFL 1.1, unmodified), because phones do not have them. Line height follows each font's own metrics, since less makes Nastaliq lines collide: Urdu `2.7x`, Persian `2.4x`, Arabic `1.76x`, German and English `1.2x`. IranNastaliq and Gulzar have one weight and are never shown in simulated bold. IranNastaliq draws small letters and a very narrow space, so Persian text is set `1.2x` larger with wider spaces (Android adds `0.2em` to each; macOS and iOS use Amiri's space). The stroke of a first ک or گ reaches past the word's right edge; it must never be cut off (گ would read as ک), so `0.5em` (Persian) or `0.25em` (Urdu) is kept free there.

### 8.4 Sentence Links (all platforms)

The outline replaced the arc band (2026-12-24). Arcs over wrapped lines crossed each other, needed UD codes as labels, and left languages without a model looking like a different app.

0. **Sentence map** (design approved 2026-12-25): in place of the outline whenever a sentence has links. One line per clause, inside clauses indented. Each phrase is tinted by its role with the role's name below. The stroke under it differs per role (subject 3 px, verb 6 px, object double, indirect object dashed, circumstance dotted, connector 1 px), so colour is never the only sign. Curves join the current word to its head (thick) and its dependents (thin). `morph-core` groups the words (`syntax/phrases.rs`); the shells only draw.
   - **Doubtful links** carry a `?` and a dashed curve (§10.6).
   - **Details** stay pinned below the map: the word, its role, its meaning, the words that belong to it (tap to go there), a notice on a doubtful link, and the technical label with its source. The Android popup leaves out the meaning and the source, so the map has room; they grow in as it opens.
   - **Grammar terms** in Arabic (`مفعول به` beside "Object") are set in Noto Sans Arabic Medium, which stays legible at label size.
1. **Links**: `DependencyArcs.build(tokens, sentences)` turns `TokenSyntax.head`, a 0-based index **within the token's own sentence**, into a global token index using the sentence UTF-16 spans, like `attach_syntax` in `morph-core`. A token is a root when `head` equals its own position, whatever its label. Sentences with fewer than two tokens, tokens without `syntax` and out-of-range heads give no link.
2. **Outline** (sentences without a map): each word sits indented under the word it belongs to, siblings in sentence order. Words without a link stay at the margin. Links that form a loop are cut, so every word appears exactly once.
3. **In the sentence**: a solid line marks the word the current one belongs to; dotted lines mark the words that belong to it. The line below says it in words ("Subject of verlangt").
4. **Caution**: whenever links are shown, the view says "Links are automatic and can be wrong. Check them before citing." It is not dismissible. Evidence labels describe word readings only; without this a reader could take links to be equally well sourced.
5. **Arabic outside the Quran** gets the flat outline with "Sentence links for Arabic cover only the Quran so far." **Languages without a model** (Urdu, §10) get the same layout, with "Sentence links are not available for <language> yet." and a flat outline showing each word's form.
6. **Selecting** a word shows that token's parses and returns to its first reading. When the sentence arrives, the looked-up word is shown as read in the sentence, unless the reader already picked another reading: looked up alone, German "Die" can win as English "die". macOS uses the cursor offset to tell repeated words apart.
7. **Articles**: when the parser links a word as `det`, `attach_syntax` moves its first determiner reading to the front, so a linked article is not glossed as a pronoun.

---

## 9. Open-Source Dataset & Dependency Licensing Matrix

### 9.1 Linguistic Datasets

| Language                         | Dataset / Resource                                                                                                                                                                                                                                                             | Role in ETL                                                                                      | Exact License                                                                                             | Distribution Notes                                                                                                                                                                                                                                                       |
| :------------------------------- | :----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | :----------------------------------------------------------------------------------------------- | :-------------------------------------------------------------------------------------------------------- | :----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **German (`de`)**                | **DEMorphy** (`DuyguA/DEMorphy` + `german-morph-dictionaries`)                                                                                                                                                                                                                 | Inflectional lexicon & morphological tags                                                        | Code: **MIT**; Dict data: **CC BY-SA 4.0**                                                                | Attribution + ShareAlike applies to compiled `de.pack`                                                                                                                                                                                                                   |
| **German (`de`)**                | **CharSplit** (`dtuggener/CharSplit`)                                                                                                                                                                                                                                          | Compound splitting n-gram model                                                                  | **MIT**                                                                                                   | Permissive                                                                                                                                                                                                                                                               |
| **German (`de`)**                | **UniMorph `deu`** (`unimorph/deu`)                                                                                                                                                                                                                                            | Standardized UniMorph 4.0 inflectional paradigms                                                 | **CC BY-SA 3.0**                                                                                          | Attribution + ShareAlike applies to `de.pack`                                                                                                                                                                                                                            |
| **German (`de`)**                | **Kaikki.org / Wiktionary `de`** (`wiktextract`)                                                                                                                                                                                                                               | English glosses, lemmas, compound/separable verb metadata                                        | **CC BY-SA 4.0** / **GFDL**                                                                               | Attribution + ShareAlike applies to `de.pack`                                                                                                                                                                                                                            |
| **German (`de`)**                | **Universal Dependencies `German-GSD` r2.14** (`UniversalDependencies/UD_German-GSD`)                                                                                                                                                                                          | Dependency-syntax training/dev (word-only) for `syntax.bin` — train + frozen dev split           | **CC BY-SA 4.0**                                                                                          | Attribution + ShareAlike applies to `de.pack`; split SHA-256s pinned in `pack_meta.syntax`                                                                                                                                                                               |
| **German (`de`)**                | **Universal Dependencies `German-HDT` r2.14** (`UniversalDependencies/UD_German-HDT`)                                                                                                                                                                                          | Additional dependency-syntax training data (4 train files, 153,035 sentences; dev/test not used) | **CC BY-SA 4.0**                                                                                          | Attribution + ShareAlike applies to `de.pack`; file SHA-256s pinned in `pack_meta.syntax`                                                                                                                                                                                |
| **English (`en`)**               | **UniMorph `eng`** (`unimorph/eng`)                                                                                                                                                                                                                                            | Inflectional paradigms & irregulars                                                              | **CC BY-SA 3.0**                                                                                          | Attribution + ShareAlike applies to `en.pack`                                                                                                                                                                                                                            |
| **English (`en`)**               | **Kaikki.org / Wiktionary `en`** (`wiktextract`)                                                                                                                                                                                                                               | Glosses, lemmas, derivational affixes, etymology                                                 | **CC BY-SA 4.0** / **GFDL**                                                                               | Attribution + ShareAlike applies to `en.pack`                                                                                                                                                                                                                            |
| **English (`en`)**               | **Universal Dependencies `English-EWT` r2.14** (`UniversalDependencies/UD_English-EWT`)                                                                                                                                                                                        | Trains and tests `syntax.bin`; its training words are never cut from the lexicon                 | **CC BY-SA 4.0**                                                                                          | Attribution + ShareAlike applies to `en.pack`. **Other English treebanks (GUM, LinES, ParTUT) are non-commercial and must never be ingested**                                                                                                                            |
| **Arabic (`ar`)**                | **CAMeL Morph MSA** (`CAMeL-Lab/camel_morph` open MSA DB)                                                                                                                                                                                                                      | 3-part prefix/stem/suffix lexicon, AB/BC/AC compatibility, roots, patterns                       | Code: **MIT**; Modern MSA DB: **CC BY 4.0** (legacy `r13`: **GPL-2.0**)                                   | **Strictly exclude LDC SAMA–backed `calima-msa-s31`**                                                                                                                                                                                                                    |
| **Arabic (`ar`), German (`de`)** | **Universal Dependencies PUD r2.14** (`UD_Arabic-PUD`, `UD_German-PUD`)                                                                                                                                                                                                        | **Measurement only** (`score_readings.py`); never compiled into a pack                           | **CC BY-SA 3.0**                                                                                          | Not distributed                                                                                                                                                                                                                                                          |
| **Arabic (`ar`)**                | **Ichkil v0.3.0** (`ichkil/ichkil` on Hugging Face, Maaouia BenHamed)                                                                                                                                                                                                          | The weights in `vocalize.bin`                                                                    | **MIT**                                                                                                   | Approved by the maintainer 2027-01-01. Trained by its author on Tashkeela, Shamela, Hadith, Wikipedia and other vowelled texts, some made by machine; Poppy distributes only the weights                                                                                 |
| **Arabic (`ar`)**                | **Tashkeela diacritization benchmark** (`AliOsm/arabic-text-diacritization`, Fadel et al. 2019); **WikiNews** (Darwish et al. 2017, copy in `abjadai/catt`)                                                                                                                    | **Measurement only** (`vocalize/score.py`); never compiled into a pack                           | Benchmark: **MIT**, Tashkeela corpus: **GPL-2.0**; `abjadai/catt`: **Apache-2.0**                         | Not distributed                                                                                                                                                                                                                                                          |
| **Arabic (`ar`)**                | **Extended Quranic Treebank** (pinned commit `e791af7`)                                                                                                                                                                                                                        | Trains and tests the Arabic `syntax.bin`                                                         | Repository: **MIT**, data **CC BY 4.0**; built on the **Quranic Arabic Corpus** (Kais Dukes): **GNU GPL** | Approved by the maintainer 2026-12-25. **Open question:** the corpus file says it may not be changed, so it is unclear whether the treebank's authors could relicense it. Only model weights and a filter of hashed word pairs are distributed                           |
| **Arabic (`ar`)**                | **Apertium `apertium-ara`**                                                                                                                                                                                                                                                    | Cross-check & fallback MSA morphological rules                                                   | **GPL-3.0**                                                                                               | Copyleft; isolated inside `ar.pack` data artifact                                                                                                                                                                                                                        |
| **Arabic (`ar`)**                | **Kaikki.org / Wiktionary `ar`** + **UniMorph `ara`**                                                                                                                                                                                                                          | English glosses, broken plurals, UniMorph tags                                                   | **CC BY-SA 4.0** / **CC BY-SA 3.0**                                                                       | Attribution + ShareAlike applies to `ar.pack`                                                                                                                                                                                                                            |
| **Arabic (`ar`)**                | **Maqāyīs al-Lugha** (Ibn Fāris, d. 1004), **al-Ṣiḥāḥ** (al-Jawharī, d. c. 1003), **Mufradāt Alfāẓ al-Qurʾān** (al-Rāghib al-Iṣfahānī, d. c. 1108), read from `wizsk/arabic_lexicons` (offline since December 2026; fetched from forks at the same commit, checked by SHA-256) | Articles by root, shown as "Classical dictionaries"                                              | Texts: **public domain**; digital copy: **GPL-3.0**                                                       | Approved by the maintainer 2026-12-24. Modern editors' notes are removed. **The same file also holds modern, copyrighted dictionaries (Hans Wehr, al-Muʿāṣira, al-Ghanī, al-Wasīṭ, "al-Muḥīṭ"): these must never be ingested**; `verify_pack.py` rejects any other title |
| **Arabic (`ar`), downloads**     | **44 dictionaries from the Shamela library** (`AuthenticIlm/Shamela4_Full_DB` at commit `07554be`; list in `data_pipeline/lexica/books.py`)                                                                                                                                    | Optional dictionaries, §12.7; not part of `ar.pack`                                              | Texts: **public domain**; dataset: **MIT**                                                                | Requested by the maintainer 2027-01-02. Only authors who died more than 70 years ago. Editors' footnotes are not used. **Modern works (al-Wasīṭ, Aḥmad Mukhtār ʿUmar, al-Barakatī, the Arabic translation of Dozy) need written permission of the rights holder**        |
| **Arabic (`ar`), downloads**     | **Salmoné**, _An Advanced Learner's Arabic-English Dictionary_ (1889), Perseus text in `alpheios-project/sal`                                                                                                                                                                  | Optional dictionary, §12.7                                                                       | **CC BY-SA 3.0 US**                                                                                       | Downloaded from its source                                                                                                                                                                                                                                               |
| **Persian (`fa`)**               | **Hazm** (`roshan-research/hazm`)                                                                                                                                                                                                                                              | Persian verb/noun lexicons & ZWNJ normalization lists                                            | **MIT**                                                                                                   | Permissive                                                                                                                                                                                                                                                               |
| **Persian (`fa`)**               | **Apertium `apertium-pes`**                                                                                                                                                                                                                                                    | Persian inflectional/clitic FST                                                                  | **GPL-3.0**                                                                                               | Copyleft; isolated inside `fa.pack`                                                                                                                                                                                                                                      |
| **Persian (`fa`)**               | **UniMorph `fas`** + **Kaikki.org `fa`**                                                                                                                                                                                                                                       | UniMorph tags, English glosses, light verb MWEs                                                  | **CC BY-SA 3.0** / **CC BY-SA 4.0**                                                                       | Attribution + ShareAlike applies to `fa.pack`                                                                                                                                                                                                                            |
| **Persian (`fa`)**               | **Universal Dependencies `Persian-PerDT` r2.14** (`UniversalDependencies/UD_Persian-PerDT`)                                                                                                                                                                                    | Trains and tests `syntax.bin`                                                                    | **CC BY-SA 4.0**                                                                                          | Attribution + ShareAlike applies to `fa.pack`. `Persian-Seraji` labels links differently and is not mixed in                                                                                                                                                             |
| **Urdu (`ur`)**                  | **Apertium `apertium-urd`**                                                                                                                                                                                                                                                    | Urdu direct/oblique/verb FST                                                                     | **GPL-3.0**                                                                                               | Copyleft; isolated inside `ur.pack`                                                                                                                                                                                                                                      |
| **Urdu (`ur`)**                  | **UniMorph `urd`** + **Kaikki.org `ur`**                                                                                                                                                                                                                                       | UniMorph tags, English glosses, ezafe/compound entries                                           | **CC BY-SA 3.0** / **CC BY-SA 4.0**                                                                       | Attribution + ShareAlike applies to `ur.pack`                                                                                                                                                                                                                            |

### 9.2 Core Software Libraries

- **Poppy itself** (`crates/`, `data_pipeline/`, `apps/`, `scripts/`): **GPL-3.0-or-later** since 0.4.0; earlier releases were MIT OR Apache-2.0. Rationale: the packs already contain GPL-3.0 and CC BY-SA data, so copyleft code gives readers of the whole app one consistent promise, that every version stays free. CC BY-SA 4.0 may be adapted into GPL-3.0 works, and all libraries below are compatible with it. The packs stay separate files under their own licences.
- **Rust Crates**: `uniffi` (MPL-2.0), `rusqlite` with `bundled` SQLite (MIT / Public Domain), `fst` (Unlicense / MIT), `memmap2` (MIT / Apache-2.0), `rustfst` (Apache-2.0 / MIT), `unicode-normalization` (MIT / Apache-2.0), `serde` / `serde_json` (MIT / Apache-2.0), `criterion` (Apache-2.0 / MIT).

---

## 10. Syntactic Analysis (Dependency Parsing)

**Status:** German (`de`) since S1; Arabic (`ar`) for the text of the Quran since 0.3.0 (§10.8); English (`en`) and Persian (`fa`) since 0.4.0 (§10.9). Urdu has no parser yet.

Poppy attaches **Universal-Dependencies-style dependency syntax** to each token of a parsed sentence: head token + relation label. The analysis comes from a small learned parser (BiLSTM encoder + factorized bilinear arc scorers) trained on Universal Dependencies treebanks, exported to a per-language int8 `syntax.bin` pack component, and inferred in pure Rust inside `morph-core` (see `crates/morph-core/src/syntax/`). This satisfies the layering rules: the weights are compiled linguistic data (same species as the FSTs), loaded from disk, offline, zero network — not rules, regex, or hardcoded lookups (AGENTS.md §1, §2).

Design: [`docs/superpowers/specs/2026-12-21-syntactic-analysis-design.md`](docs/superpowers/specs/2026-12-21-syntactic-analysis-design.md).

### 10.1 Component Definition & Absence Semantics

- Optional per-language pack component: `syntax.bin` + a `pack_meta.syntax` key (below). Absent for packs of languages without a trained parser; **required for `de`, `ar`, `en` and `fa`**.
- `Engine::analyze_sentence` parses each sentence of the input (≥ 2 tokens) when the **dominant language's** pack has a syntax component, and fills `TokenAnalysis.syntax: Option<TokenSyntax>` ([§3.1](#31-core-data-structures)). Sentences longer than `seq_len_cap` (128) are parsed for their first 128 tokens; remaining tokens carry `syntax: None`.
- **Absence semantics:** `None` means "no syntax available" (pack lacks the component, sentence < 2 tokens, or token beyond the cap, or the text is outside the model's scope, §10.8) — never an inference failure. Single-word `analyze` / `analyze_with_context` responses never carry syntax.
- `TokenSyntax.head` is the 0-based index **within the sentence**; root tokens point to themselves. `TokenSyntax.pos` / `pos_score` describe the chosen morphological parse for that token (top parse of `TokenAnalysis.parses`).

### 10.2 Data & Training (`de`)

- **Training data (UD v2.14, CC BY-SA 4.0, word-only tokens):**
  - `German-GSD` train split (13,814 sentences)
  - `German-HDT` train split — all 4 files `a-1`, `a-2`, `b-1`, `b-2` (153,035 sentences; HDT dev/test are **not** used)
  - Pooled training set: 166,849 sentences. HDT was added in S1 because GSD-only training plateaued below the accuracy gate (see [§10.3](#103-model-architecture--documented-deviation)).
- **Frozen evaluation split:** `German-GSD` dev (799 sentences). The UAS gate is **always** measured on this frozen split, regardless of how much training data is added.
- **Reproducibility:** SHA-256 of every train/dev file is recorded in `pack_meta.syntax.train_split_sha256` / `dev_split_sha256`; training seed is recorded in `pack_meta.syntax.train_seed` and the `syntax.bin` header. `data_pipeline/syntax/train.py` (PyTorch, Adam, CPU, encoder dropout 0.2, up to 20 epochs of GSD twice plus a random half of HDT, early stopping on frozen-dev UAS, patience 6) is run **at build-machine time only**; CI never trains or downloads — the int8 artifact and its metadata are committed under `data_pipeline/syntax/models/<lang>/` and staged into the pack by `build_pack --lang <lang>`.

### 10.3 Model Architecture & Documented Deviation

- **Shipped architecture:** single-layer bidirectional LSTM, hidden **96 per direction** (arc context = 192-dim), over char n-gram features (3–5 letters, not bytes, lowercased, FNV-1a into 25,000 buckets, emb dim 24) + a UPOS **set** (18 bits) + 6 coarse morphology bits. Head selection uses **factorized bilinear arc scorers** over a ±15 offset window (offset classes: `0` = root, `1..15` = +d, `16..30` = −d; out-of-window heads train as class `0`); relations use a per-label factorized bilinear head over the same context, trained on root arcs too. Cycle repair is deterministic (lowest `(score, dependent, head)` arc removed, repeated).
- **Inputs come from the engine, in training and in use.** The word-class and morphology bits are the union over a word's ten best readings (`Engine::syntax_features`); `data_pipeline/syntax/engine_features.py` asks the engine for them and replaces the treebank's hand-corrected columns. Rationale: the first `de` model was trained and scored on those columns (85.78 UAS) but got only the single top reading in the app, where it scored 50.4 UAS / 25.5 LAS on the same split.
- **Deviation from the approved recipe** (h96 + MLP arc classifier): bilinear scorers replace the MLP to meet the latency budget. Hidden 96 had been ruled out on latency; vectorised inference removed that obstacle.
- **Possessives:** HDT labels possessive determiners `det`, GSD `det:poss`. HDT's are relabelled on loading (`conllu.with_gsd_possessives`), otherwise the parser learns both.
- **Averaged weights:** `de` ships an exponential moving average of the training steps (decay 0.9995). Accuracy equals the best single epoch within 0.1 points.
- **Capacity (engine inputs, GSD dev; before the two changes above):** h64/emb32 82.88 UAS / 76.07 LAS (891K params); h96/emb24 83.32 / 76.64 (767K params, shipped). Both had levelled off.
- **Numeric contract:** the Rust implementation must be **bit-identical** to the PyTorch/numpy reference (`data_pipeline/syntax/export.py::NumpyParser`) on the parity fixture (5 sentences, exact head + relation; hidden states within 1e-4). Every arc logit, the root included, adds its offset bias. Non-root arc logits use `A_i = H_i · W_head` (row-major reference term order); the root logit uses the transposed bilinear `H_i · (root_vec · W_head)`; both conventions are pinned by the fixture. Out-of-range arc candidates carry the fill value `f32_min/4`; argmax is first-max-wins.

### 10.4 `syntax.bin` Binary Layout (v1)

Little-endian; canonical source of truth is `data_pipeline/syntax/format.py` (mirrored by `crates/morph-core/src/syntax/format.rs`). Full field-level layout is documented in [`docs/pack-format.md`](docs/pack-format.md#syntaxbin-v1-optional-syntax-component). Summary:

- Header: magic `POPSYN1\0`, format version, language, arch params (seq cap, window, hidden, embedding dims, offset/label counts, train seed), label table, then per-tensor int8 scales.
- 21 tensors in fixed order (char embedding, 8 LSTM weight/bias tensors for both directions, head scorer `head_W`/`head_u`/`head_v`/`head_r`, relation head `rel_U`/`rel_V`/`rel_q`/`rel_p`/`rel_r`, offset bias, relation bias, `root_vec`); each tensor = `u32` element count + int8 payload.
- **Quantization:** per-tensor symmetric int8 (dequantized to f32 in RAM at load; the file stays int8). LSTM gate order `[i, f, g, o]` for both input and recurrent biases (torch 2.16 ATen convention; consumers must not reindex).
- **Scope (optional, header flag 1):** a Bloom filter of neighbouring word pairs after the tensors; see §10.8.
- Loaded once per pack open (eager, with the rest of the pack); `morph-core` performs no I/O after open.

### 10.5 `pack_meta.syntax` Keys

`build_pack` injects the committed `syntax_meta.json` → `pack_meta["syntax"]` (JSON string) and copies `syntax.bin` into the pack dir. Keys:

| Key                  | Meaning                                                                                                            |
| :------------------- | :----------------------------------------------------------------------------------------------------------------- |
| `format`             | `syntax.bin` format version (`1`)                                                                                  |
| `language`           | ISO-639-1 code (`de`)                                                                                              |
| `uas_dev`            | int8 model UAS on the frozen dev split with engine inputs (the gate value)                                         |
| `las_dev`            | int8 model LAS (head and relation both right), same conditions                                                     |
| `features`           | `engine`: inputs came from the engine, not the treebank. `verify_pack` rejects anything else                       |
| `uas_dev_fp32`       | pre-quantization UAS (quantization-drop audit)                                                                     |
| `quantization`       | `int8-symmetric`                                                                                                   |
| `dataset`            | Human-readable training-data description                                                                           |
| `dataset_license`    | `CC BY-SA 4.0`                                                                                                     |
| `train_split_sha256` | SHA-256 per train file (`gsd_train`, `hdt_train_a_1`, `hdt_train_a_2`, `hdt_train_b_1`, `hdt_train_b_2`)           |
| `dev_split_sha256`   | SHA-256 of the frozen GSD dev file                                                                                 |
| `tokens_cap`         | `seq_len_cap` (128)                                                                                                |
| `window`             | arc candidate radius (15)                                                                                          |
| `train_seed`         | training RNG seed                                                                                                  |
| `n_params`           | total parameter count of the model                                                                                 |
| `reference`          | reference sentence: `sentence` + per-token `{surface, upos, feats, head, relation}` — see [§10.6](#106-hard-gates) |

### 10.6 Hard Gates

Enforced twice: `data_pipeline/syntax/export.py` **refuses to emit** a violating `syntax.bin`, and `data_pipeline/common/verify_pack.py::verify_syntax_component` re-asserts every gate against the shipped component so a regressed rebuild fails the build (AGENTS.md §5).

| Gate                 | Requirement                                                                                                                                                                                                                                                                                                                                                                                                                                                                | Where                                                             |
| :------------------- | :------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | :---------------------------------------------------------------- |
| **Dev UAS floor**    | `de` ≥ 82.0, `en` ≥ 82.0, `ar` ≥ 85.0, `fa` ≥ 85.0 on the frozen dev split **with engine inputs** (`data_pipeline/syntax/gates.py`, asserted from `pack_meta.syntax.uas_dev`). `de` history: 92.0 (design), 85.0 (2026-12-22, on treebank inputs), 82.0 (maintainer-approved 2026-12-23, engine inputs). `en` was 94.0 in the design, a figure for treebank inputs that was never measured. The `en` and `fa` floors are maintainer-approved (2026-12-25). See §11 item 7. | export + verify                                                   |
| **File size**        | `syntax.bin` ≤ 1 MB (de ships ~750 KB)                                                                                                                                                                                                                                                                                                                                                                                                                                     | export + verify                                                   |
| **Quantization**     | int8 dev-UAS drop vs fp32 ≤ 0.5 pt                                                                                                                                                                                                                                                                                                                                                                                                                                         | export                                                            |
| **Reference vector** | the deterministic reference sentence (first frozen-dev sentence with 6–12 tokens, ≥ 4 distinct relations, all offset **and** relation logit margins ≥ 0.1) must parse to its recorded head/relation on the committed artifact                                                                                                                                                                                                                                              | export (selection) + Rust unit test (re-run) + verify (structure) |
| **Syntax latency**   | 128-token sentence, syntax-only ≤ 5 ms (spec budget); `analyze_sentence` total (the longest verse, 128 tokens with links, without the vowels of §4.5) ≤ 10 ms as enforced by `scripts/check_latency.py` on `cargo bench -p morph-core` (CI guard: any bench case criterion upper estimate > 10 ms fails)                                                                                                                                                                   | bench                                                             |

**Gate status (`de`, S1):** recorded here with the shipped artifact's measured numbers — see §11 item 7.

**Doubtful links.** `confidence` is the softmax probability of the chosen head. Below 0.7 a link is `uncertain`. Measured through the app:

| Test set               | Links marked | Of these wrong | Share of all wrong links caught |
| :--------------------- | -----------: | -------------: | ------------------------------: |
| `de` GSD test          |       11.2 % |         55.4 % |                            37 % |
| `de` GSD dev           |       10.4 % |         57.8 % |                            38 % |
| `ar` held-out chapters |       13.4 % |         51.6 % |                            52 % |
| `en` EWT test          |       15.4 % |         52.9 % |                            51 % |
| `fa` PerDT test        |        9.1 % |         54.4 % |                            42 % |

The notice "more than half of the links marked like this were wrong" depends on this; measure again after retraining. Most wrong `de` links are not marked, hence the general caution.

### 10.7 Error Handling (zero silent failures)

- A `<lang>.pack` directory for a language this version does not support (left by an older app version) → skipped at `Engine::open` and listed in `Engine::skipped_packs()`; it must not stop the supported packs from loading. A broken pack for a supported language still fails with `MorphError::InvalidPack`.
- `syntax.bin` **missing** from a pack → no syntax component; sentences carry `syntax: None` (graceful, not an error).
- `syntax.bin` **corrupt** (bad magic/version/lengths/label table) → `MorphError::InvalidPack` at pack load: a broken component fails the pack load, not a later lookup.
- Per-sentence inference **failure** → `syntax: None` for that sentence (explicit lookup-level degradation); never a panic, never swallowed.

### 10.8 Arabic (`ar`)

- **Data:** trained jointly on the Extended Quranic Treebank (vowelled and plain verses) and `UD_Arabic-PUD` (CC BY-SA 3.0, 80/20 deterministic split, 3× oversampled) so both Quranic and Modern Standard Arabic prose receive dependency links and phrase maps. Chapters 3, 12, 19, 26, 36, 40, 55, 67 and 78 remain held out.
- **Labels** are those of traditional grammar (`irab:subj` فاعل, `irab:pred` خبر, …), with `UD_Arabic-PUD` relations mapped onto the same `irab:*` set. A verse may have several roots.
- **Architecture:** as §10.3 with hidden 128 and, as extra inputs, 31 bits of the one reading the vowelling model chose. The vowelling therefore runs first.
- **Measured** (int8, engine inputs): Quranic held-out chapters UAS **86.53**, LAS **79.19** (0.00 pt int8 drop); `UD_Arabic-PUD` held-out MSA dev UAS **70.70**, LAS **59.44** (up from ~53% before joint training).
- **Scope:** no Quran-only bigram filter — all Arabic sentences (Quranic, classical, and modern MSA) receive dependency links and phrase maps, with the standard uncertainty marker (`?` when confidence < 0.7).

### 10.9 English (`en`) and Persian (`fa`)

- **Data:** English-EWT and Persian-PerDT, r2.14 (§9.1). Trained by `data_pipeline/syntax/train_ud.py`; the test split is scored once and decides nothing.
- **Words are Poppy's.** Treebanks cut `don't` in two and link commas and numbers; Poppy does neither. `data_pipeline/syntax/treebank.py` cuts the text with the app's tokenizer and carries the links over: words inside one Poppy word merge, skipped words pass their dependents to their head, and sentences where Poppy cuts a treebank word in two are left out (12–15 % of English, mostly single words; under 1 % of Persian).
- **Object marker:** PerDT calls `را` `case`, like a preposition. A `case` that follows its object is relabelled `case:acc`, the Universal Dependencies name for an object marker.
- **Architecture:** as §10.3 with hidden 128 and dropout on inputs and words.
- **Measured** (int8, engine inputs): dev split `en` UAS **83.24** / LAS 78.98, `fa` UAS **86.77** / LAS 82.07. Through the full app path on the test split (`data_pipeline/syntax/score_links.py`) `en` 84.08 / 80.13 and `fa` 88.25 / 83.62; the app path leaves out 62 of 1,717 and 3 of 1,451 test sentences that Poppy splits differently, on top of the ones dropped above.

---

## 11. Design Decisions & Open Risks

1. **CLE Urdu & LDC SAMA Arabic Exclusions (Licensing Risk)**
   - _Decision_: **CLE Urdu lexical data** is restricted to academic/non-commercial use and charges distribution fees; **CAMeL `calima-msa-s31`** requires a paid LDC SAMA license. Both are **strictly excluded** from Poppy.
   - _Mitigation_: Urdu relies on `apertium-urd` (GPL-3.0), UniMorph `urd` (CC BY-SA 3.0), and Kaikki.org Urdu Wiktionary (CC BY-SA 4.0). Arabic uses the open CC BY 4.0 / GPL-2.0 CAMeL Morph MSA databases supplemented by `apertium-ara` and Kaikki.org.
2. **Copyleft / ShareAlike Data Isolation (GPL-3.0 & CC BY-SA)**
   - _Risk_: Bundling GPL-3.0 (`apertium-*`) or CC BY-SA data directly into the compiled Rust binary could impose copyleft obligations on the application binaries.
   - _Status_: Poppy itself is GPL-3.0-or-later (§9.2), so this no longer threatens its licence. The separation still keeps each dataset's terms and attribution clear.
   - _Mitigation_: Compiled language packs (`packs/<lang>.pack/`) are **standalone data files** loaded dynamically at runtime via file path—never compiled into `morph-core` via `include_bytes!`. Each pack embeds its exact license list in `pack_meta` and is accompanied by a `LICENSE-<lang>.txt` attribution file.
3. **Rust FST Crate Trade-Offs (`fst` vs. `rustfst` vs. `divvun/hfst-rs` vs. `libhfst`)**
   - _Trade-off_:
     - C++ `libhfst` FFI is **rejected** due to heavy C++/ICU cross-compilation across macOS universal `.xcframework` and Android NDK ABIs.
     - BurntSushi `fst` is ultra-fast (`mmap`, `< 5 µs`) but is an acceptor/map (`&str -> u64`), not a string-to-string morphological transducer.
     - `rustfst` is mature pure Rust and handles full weighted OpenFST transduction, but loads transducers into heap RAM (higher memory usage than mmap).
     - `divvun/hfst-rs` reads memory-mapped `.hfstol`/`.thfst` in pure Rust with low RAM, but has a smaller ecosystem.
   - _Mitigation_: Use `fst` for all lexicon/stem/n-gram indices, a table-driven Rust analyzer for Arabic (fastest & smallest), and hide Apertium FST execution behind a `TransducerBackend` trait so we can start with `rustfst` and swap to `divvun/hfst-rs` if RSS exceeds `25 MB` per pack on Android.
4. **Dataset Download Stability & Reproducibility**
   - _Risk_: Kaikki.org dumps and GitHub raw URLs change frequently; large Wiktionary dumps (`en` is multi-GB raw) take time to download and filter.
   - _Mitigation_: `data_pipeline/common/download.py` pins exact commit hashes/release dates, caches downloads locally under `data_pipeline/.cache/`, verifies SHA-256 checksums, and streams Kaikki JSONL line-by-line without loading full dumps into RAM.
5. **Urdu Nastaliq Space-Omission Ambiguity**
   - _Risk_: Aggressively splitting concatenated Urdu words at non-joining characters can produce false-positive splits for valid single words.
   - _Mitigation_: Space-omission splitting runs **only** as a lower-priority fallback when exact/inflected lookup fails (or with a strict penalty score), and requires the right-hand segment to belong to a curated closed class of Urdu postpositions/auxiliaries or verified high-frequency stems.
6. **macOS Accessibility Permissions & Non-Standard Text Views**
   - _Risk_: Users must manually grant macOS Accessibility permission for `AXUIElement`, and some apps (Electron/Chromium PDF viewers, games, terminal emulators) do not expose `kAXSelectedTextAttribute` or `kAXBoundsForRangeParameterizedAttribute`.
   - _Mitigation_: Graceful `NSPasteboard` `⌘C` fallback (with full clipboard save/restore) and cursor-position fallback (`NSEvent.mouseLocation`), plus explicit bypass on `kAXSecureTextFieldSubrole` password fields.
7. **Syntactic Analysis: accuracy of the `de` parser**
   - _Risk_: readers may trust or cite arcs that are wrong. About one link in six is.
   - _Measured_ (int8, engine inputs, frozen GSD dev): UAS 83.31, LAS 77.05. Through the full app path, GSD test: 83.02 / 75.55 (83.07 / 75.26 in 0.3.0, before 0.3.1 aligned the possessive labels; 82.37 / 74.60 before 0.3.0, when Rust cut character n-grams by bytes and so missed words with umlauts). The app path skips 129 of 799 dev and 171 of 966 test sentences that Poppy tokenizes or splits differently from the treebank.
   - _Decision_: the `de` floor is 82.0 (maintainer-approved, 2026-12-23). The earlier 85.0 floor was met only on hand-corrected inputs the app never has.
   - _Mitigation_: a permanent caution line under the arcs (§8.4); accuracy, inputs, dataset hashes, seed and reference vector pinned in `pack_meta.syntax`. New languages must be scored with engine inputs before release.

---

## 12. Extended Arabic & Native-Shell Capabilities (v0.5.0)

1. **Language Scope (`de`, `ar`, `fa`)**
   - English (`en`) and Urdu (`ur`) were removed from `morph-core`, `data_pipeline/`, `packs/`, `tests/golden_tests.json` (31 cases: `de: 11, ar: 10, fa: 10`), and native shells.
2. **Tashkeel Kitab Live OpenType Arabic Font (`ieasybooks/tashkeel-kitab`, SIL OFL 1.1)**
   - Bundled as `assets/fonts/TashkeelKitab.ttf` (v2.2) alongside Amiri in macOS and Android.
   - Users toggle between Amiri and Tashkeel Kitab, OpenType feature sets (`ccmp` Full Tashkeel, `ss01` Internal Vowels Only, `ss02` Plain), and `COLR`/`CPAL` palettes (`0..4`).
3. **Bayan Arabic TTS (`Amawawdeh/bayan-arabic-tts`, Apache-2.0)**
   - Pure-Rust preprocessing, consensus voting, MSA grammar/pausal/linking fusion, Tiny-Voca phonemizer, and 24 kHz WAV renderer live in `crates/morph-core/src/bayan.rs` and are exported via `morph-uniffi`.
   - Native shells run the full 4-ONNX ensemble (`catt_eo.onnx`, `catt_ed_encoder.onnx`, `catt_ed_decoder.onnx`, `rawi_ensemble.onnx` + `rawi_vocab.json`, `tiny-voca.onnx`, ~212 MB downloaded on demand with SHA-256 verification) using ONNX Runtime (`libonnxruntime.dylib` on macOS, `onnxruntime-android` on Android).
4. **Neuro-Symbolic Arabic DP Syntactic Ambiguity Resolution (`arXiv:2610.02529`)**
   - Symbolic generative DP candidate generator (`Merge` / `Agree` / Minimalist Feature Sharing) in `crates/morph-core/src/syntax/arabic_dp.rs` detects `ConstructState` (_iḍāfa_), `CoordinatedDp`, and `VpNpAttachment` ambiguities and produces exact WordPiece input tensors (`encode_arabert_dp`).
   - Native shells score candidates with the fine-tuned int8 quantized `aubmindlab/bert-base-arabertv02` ONNX model (`arabert_dp_int8.onnx`, ~130 MB, trained exclusively on commercial-friendly open corpora: Shormani et al. CC BY 4.0, `UD_Arabic-PUD` CC BY-SA 3.0, and Extended Quranic Treebank MIT/CC BY 4.0/GPL — excluding `UD_Arabic-PADT`), with symbolic-prior fallback when the model is not yet downloaded. The result only improves the sentence links; the apps do not list the ambiguities (maintainer choice, 2027-01-01).
5. **Context-Aware Word Meaning — On-Device & BYOK (Shell-Only)**
   - **On-Device (`multilingual-e5-small` int8 ONNX, ~129 MB, MIT):** Bi-encoder word-sense disambiguation (`OnDeviceMeaningService`) embeds the marked sentence (`"query: ..."`) against Poppy's own offline `morph-core` candidate parses/glosses (`"passage: ..."`) using ONNX Runtime, ranking senses with L2-normalized cosine similarity + temperature softmax (`T = 0.05`) across `ar`, `de`, and `fa` with zero hallucination.
   - **BYOK LLM:** Strictly implemented in native shells (`apps/macos/`, `apps/android/`); `morph-core` links zero HTTP clients (`AGENTS.md §4.3`). Supports OpenAI, Anthropic, Google Gemini, and custom OpenAI-compatible endpoints (including local Ollama). API keys are stored exclusively in macOS Keychain / Android Keystore AES-256-GCM.
6. **On-Device Sentence Translation (`ar`, `de`, `fa` → English)**
   - **macOS:** Apple `Translation` framework (`TranslationSession`) for `de`/`ar`, plus quantized `Xenova/opus-mt-mul-en` MarianMT ONNX (Unigram Viterbi tokenizer) for Persian (`fa → en`) and offline fallback.
   - **Android:** Google ML Kit On-Device Translation (`com.google.mlkit:translate`) for `ar`, `de`, and `fa` → `en`.
7. **Dictionary Downloads (macOS)**
   - `crates/morph-core/src/dictionaries/catalogue.json` lists 48 dictionaries with pinned SHA-512 checksums: Lane, Salmoné and FreeDict from their sources, and 44 classical Arabic works built by `data_pipeline/lexica/` and published as files of the GitHub release `dictionaries-1`.
   - Most classical dictionaries are arranged by root, so the lookup falls back from the word to its root. `segment.py` splits their running text into entries. Checked against the headword lists of arabiclexicon.hawramani.com, it finds 99.5 % of the roots in _Asās al-Balāgha_, 98.8 % in _al-Nihāya_, 97.4 % in _Tāj al-ʿArūs_, 96.8 % in _Lisān al-ʿArab_ and 90.5 % in _al-Muḥkam_. Dictionaries of technical terms are less complete (about 80 %).
   - **Choosing** (maintainer request, 2027-01-02): Settings lists the installed dictionaries by language with a tick for each, and All and None. Unticked ones stay installed but are not searched.
   - **Typography** (maintainer choice, 2027-01-02): Arabic in entries is always set in Amiri, also when sentences use Tashkeel Kitab, because these texts bring their own vowels. Arabic paragraphs run from the right and carry no numbers of ours. Long articles open with their first 2,500 letters and "Show the rest".
   - Not offered: Steingass and Platts (Chicago's texts are CC BY-NC-ND; the Alpheios copy of Steingass states no licence), Hans Wehr (in copyright), and Freytag, Kazimirski, Hava, Wahrmund and the French Dozy (no clean digital text found).

## 13. Versions & Releases

Written down on maintainer request, 2027-01-02. It records the practice since 0.1.0 and settles what was open.

### 13.1 What Has a Version

| What                                                | Pattern              | Example          | Changes when                                                                          |
| :-------------------------------------------------- | :------------------- | :--------------- | :------------------------------------------------------------------------------------ |
| Poppy (core, CLI, apps and language packs together) | `MAJOR.MINOR.PATCH`  | `0.5.0`          | each release, by §13.2                                                                |
| Git tag and GitHub release of Poppy                 | `vMAJOR.MINOR.PATCH` | `v0.5.0`         | each release; an annotated tag on `main`                                              |
| Build number (`versionCode`, `CFBundleVersion`)     | whole number         | `7`              | each release, by one; the same on all platforms; never reused                         |
| Pack format (`schema_version`, `pack.rs`)           | `MAJOR.MINOR.PATCH`  | `1.2.0`          | the tables or files of a pack change; `LEGACY_SCHEMA_VERSIONS` lists what still opens |
| Dictionary files                                    | `dictionaries-N`     | `dictionaries-1` | any file changes or is added, by §13.4                                                |

`pack_version` in a pack is not compared by any program. Packs carry the version of the release they come with.

### 13.2 Which Number Goes Up

[Semantic Versioning](https://semver.org/spec/v2.0.0.html), read from the commits since the last tag (`CONTRIBUTING.md`, Conventional Commits). The highest match decides:

| Commits since the last tag                                       | While `0.x`     | From `1.0.0`    |
| :--------------------------------------------------------------- | :-------------- | :-------------- |
| any with `!` or `BREAKING CHANGE:`                               | `0.4.1 → 0.5.0` | `1.4.1 → 2.0.0` |
| any `feat`                                                       | `0.4.1 → 0.5.0` | `1.4.1 → 1.5.0` |
| any `fix` or `perf`                                              | `0.4.1 → 0.4.2` | `1.4.1 → 1.4.2` |
| only `docs`, `style`, `refactor`, `test`, `build`, `ci`, `chore` | no release      | no release      |

Breaking means that something which worked stops working: a removed language or feature, a changed UniFFI signature, CLI option or JSON field, or a pack of the last release that no longer opens. `1.0.0` is declared by the maintainer, not reached by counting.

A test version is `vMAJOR.MINOR.PATCH-rc.N`, marked as a pre-release on GitHub.

### 13.3 Releasing Poppy

1. On a branch, set the version and the build number in `Cargo.toml` (and `Cargo.lock`), `CITATION.cff`, `apps/android/app/build.gradle.kts`, `apps/macos/Resources/Info.plist` and the four `Info.plist` files of `apps/ios/Resources/`.
2. In `CHANGELOG.md`, rename `[Unreleased]` to `[X.Y.Z] - YYYY-MM-DD` and open a new, empty `[Unreleased]`. Write `apps/android/fastlane/metadata/android/en-US/changelogs/<build number>.txt`.
3. Run the checks of `AGENTS.md §5`. Commit as `chore: release X.Y.Z` and merge to `main` when CI is green.
4. Tag that commit and push the tag: `git tag -a vX.Y.Z -m "Poppy X.Y.Z" && git push origin vX.Y.Z`. `release.yml` builds everything and publishes the release.
5. Title the release `Poppy vX.Y.Z: <what is new, in a few words>` and use the changelog section as its text.
6. Update the cask and the formula in the Homebrew tap (`m-sameer/homebrew-poppy`) to the new version and checksums.

The release holds `<lang>.poppypack.zip` for every language, `Poppy-macos-universal.zip`, `Poppy-android-debug.apk` and `SHA256SUMS.txt`. These names never change, because the Android app fetches packs from `releases/latest/download/<name>`.

A published version is final: its tag is not moved and its files are not replaced. A mistake is corrected by the next PATCH.

### 13.4 Releasing Dictionary Files

- The files built by `data_pipeline/lexica/` are published as a GitHub release of their own, `dictionaries-N`, because they change rarely and apart from the code. `catalogue.json` names the release and the SHA-512 sum of each file.
- Publish with `gh release create dictionaries-N --latest=false`. It must never be the latest release, or the Android app finds no packs (§13.3).
- The files of a published release are never replaced or removed: installed versions of Poppy still check them against their own catalogue. A correction is published as `dictionaries-N+1`, and only the entries that changed point to it.
- Publish before the pull request that adds the catalogue entries is merged, so that no version offers a file that is missing.
