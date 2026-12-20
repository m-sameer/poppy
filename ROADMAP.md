# Poppy — Phased Vertical-Slice Roadmap (`ROADMAP.md`)

Every phase below delivers a **runnable, locally verifiable vertical slice**. Do not start Phase `N+1` until all exit criteria for Phase `N` pass locally (see `AGENTS.md §5`).

---

## Phase 1: Python ETL Pipeline + Offline Packs for German (`de`) & Arabic (`ar`)

**Goal:** Prove both morphological extremes early—recursive concatenative compounding with *Fugenlaute* (German) and non-concatenative unvocalized root-and-pattern + stacked clitics (Arabic)—by compiling self-contained, verified offline packs.

### Deliverables
- `data_pipeline/pyproject.toml` and shared utilities:
  - `data_pipeline/common/download.py` (pinned URLs/commits, SHA-256 verification, local cache, license manifest)
  - `data_pipeline/common/schema_sql.py` (canonical `lexicon.db` DDL from `SPEC.md §5.2`)
  - `data_pipeline/common/unimorph_map.py` (canonical UniMorph 4.0 tag normalizer)
  - `data_pipeline/common/fst_compile.py` (BurntSushi `.fst` builder + AT&T → `.rfst` compiler)
  - `data_pipeline/common/verify_pack.py` (enforces `< 40 MB` size cap, SQLite foreign keys, non-empty `pack_meta` licenses, checksum integrity)
- `data_pipeline/langs/de.py`: Ingests **DEMorphy**, **CharSplit**, **UniMorph `deu`**, and **Kaikki `de`** → compiles `packs/de.pack/`.
- `data_pipeline/langs/ar.py`: Ingests **CAMeL Morph MSA** (open CC BY 4.0 / GPL-2.0 DB only—never LDC SAMA), **Apertium `apertium-ara`**, **UniMorph `ara`**, and **Kaikki `ar`** → compiles `packs/ar.pack/` (including `arabic_affixes`, `arabic_stems`, and `AB`/`BC`/`AC` compatibility bitsets).

### Checkpoint Verification
```bash
python -m data_pipeline.build_pack --lang de
python -m data_pipeline.build_pack --lang ar
python -m data_pipeline.common.verify_pack packs/de.pack
python -m data_pipeline.common.verify_pack packs/ar.pack
pytest data_pipeline/tests
```
**Exit Criteria:**
- `packs/de.pack/` and `packs/ar.pack/` both build reproducibly and are each strictly `< 40 MB`.
- `verify_pack.py` passes with valid SHA-256 manifest and complete license attribution.

---

## Phase 2: Headless Rust Core (`morph-core`) + CLI (`morph-cli`) for DE & AR

**Goal:** Implement the shared offline Rust morphological engine and headless CLI, passing all 20 German and Arabic cases in `tests/golden_tests.json` at `< 20 ms` p99 latency.

### Deliverables
- Cargo workspace (`Cargo.toml`, `crates/morph-core/`, `crates/morph-cli/`).
- `morph-core` modules:
  - `schema.rs` (OntoLex-Morph–inspired types + UTF-8/UTF-16 spans)
  - `pack.rs` (read-only mmap SQLite + `memmap2` BurntSushi `fst` + `TransducerBackend`)
  - `script.rs` (Unicode script detection & initial DE/AR routing)
  - `normalize.rs` (German/Arabic normalization)
  - `analyzers/german.rs` (direct inflection lookup, separable verb prefix resolution, recursive CharSplit + *Fugenlaute* compound splitter, derivational peel)
  - `analyzers/arabic.rs` (3-part prefix × stem × suffix segmentation, O(1) `AB`/`BC`/`AC` bitset verification, root/pattern & broken plural extraction)
  - `ranker.rs` (frequency + morphological plausibility + context-window ranker)
- `morph-cli`: Interactive lookup (`morph-cli analyze --packs ./packs "Arbeitsvertragsrecht"`) and golden-test runner (`scripts/run-golden-tests.sh`).
- `crates/morph-core/benches/latency_bench.rs`: Criterion benchmark suite.

### Checkpoint Verification
```bash
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
./scripts/run-golden-tests.sh --langs de,ar
cargo bench -p morph-core
```
**Exit Criteria:**
- 20/20 German & Arabic golden test cases pass (`expected_top_k_lemmas`, `expected_morphemes`, and `expected_unimorph_tags`) with zero hardcoded test-word overrides.
- Release-mode p99 query latency is `< 20 ms` (target `< 5 ms` median).

---

## Phase 3: UniFFI Cross-Platform Bridge & Build Scripts

**Goal:** Expose `morph-core` cleanly to Swift and Kotlin via UniFFI and prove end-to-end native compilation and execution on both macOS and Android toolchains before building full UIs.

### Deliverables
- `crates/morph-uniffi/` implementing the exact `SPEC.md §7` proc-macro API (`MorphEngine`, `AnalysisResponse`, `CandidateParse`, `Morpheme`, `MorphError`).
- `scripts/build-macos.sh`: Compiles `aarch64-apple-darwin` and `x86_64-apple-darwin`, packages `MorphCore.xcframework`, and generates Swift bindings into `apps/macos/Sources/Bridge/Generated/`.
- `scripts/build-android.sh`: Uses `cargo-ndk` to build `arm64-v8a` and `x86_64` `.so` libraries into `apps/android/app/src/main/jniLibs/` and generates Kotlin bindings into `apps/android/app/src/main/kotlin/com/poppy/bridge/generated/`.
- Minimal Swift smoke test (`apps/macos/Tests/SmokeTests.swift`) and Kotlin JVM/Android unit smoke test (`apps/android/app/src/test/kotlin/com/poppy/SmokeTest.kt`) that load `de.pack` and `ar.pack`, analyze `Arbeitsvertragsrecht` and `وبكتابهم`, and assert valid morpheme chips.

### Checkpoint Verification
```bash
./scripts/build-macos.sh
swift test --package-path apps/macos
./scripts/build-android.sh
(cd apps/android && ./gradlew testDebugUnitTest)
```
**Exit Criteria:**
- Both `.xcframework` and Android `.so` artifacts build cleanly from a fresh checkout.
- Swift and Kotlin smoke tests execute `MorphEngine` offline and return structured `AnalysisResponse` records.

---

## Phase 4: macOS Menu-Bar App (`apps/macos/`)

**Goal:** Deliver a polished, system-wide macOS popup dictionary with global hotkey capture, `AXUIElement` + pasteboard fallback, and BiDi-safe floating `NSPanel`.

### Deliverables
- Menu-bar lifecycle (`PoppyApp.swift`, `LSUIElement = true`) with pack status & Accessibility permission onboarding.
- Global hotkey registration (`HotkeyManager.swift`, default `⌘⇧D`).
- `AccessibilityCapture.swift` (`kAXSelectedTextAttribute` + surrounding sentence via `kAXValueAttribute`/`kAXSelectedTextRangeAttribute` + `kAXBoundsForRangeParameterizedAttribute`) with `PasteboardFallback.swift` (save/restore clipboard, skips `kAXSecureTextFieldSubrole`).
- Non-activating floating `FloatingPanel.swift` (`NSPanel`, `.floating`, screen-edge clamping, `Esc`/outside-click dismiss).
- `PopupContentView.swift` & `MorphemeChipBar.swift` implementing `SPEC.md §8.3` BiDi rules (`U+2068`/`U+2069` isolation, RTL flow for Arabic, stacked `Root` + `Pattern` badges, ranked parse switcher).

### Checkpoint Verification
- Build & run macOS app (`xcodebuild build` / `swift build`), run unit/UI snapshot tests for LTR (`Arbeitsvertragsrecht`) and RTL (`وبكتابهم`) chip ordering.
- Manual smoke check: select German and Arabic words in Safari, Notes, and Preview; trigger `⌘⇧D`; verify popup appears without stealing focus, shows ranked parses, and dismisses cleanly.

---

## Phase 5: Android `ACTION_PROCESS_TEXT` Compose App (`apps/android/`)

**Goal:** Deliver a zero-permission Android popup dictionary triggered from the system text-selection menu, with clean architectural hooks for a future `AccessibilityService`.

### Deliverables
- `AndroidManifest.xml` registering `ProcessTextActivity` for `ACTION_PROCESS_TEXT` (`text/plain`) with translucent theme.
- `TextCaptureProvider.kt` abstraction (`ProcessTextCaptureProvider` implemented; `AccessibilityCaptureProvider` interface hook documented and stubbed for future extension).
- `MorphBottomSheet.kt` & `MorphemeChipRow.kt` (Jetpack Compose `ModalBottomSheet` implementing `SPEC.md §8.3` BiDi isolation, RTL/LTR layout direction, Root+Pattern stacked badges, and `Noto Nastaliq Urdu` / Arabic font support).
- Pack asset extraction / storage manager copying bundled or user-imported `.pack` directories into `context.filesDir/packs/` once on first run.

### Checkpoint Verification
```bash
(cd apps/android && ./gradlew assembleDebug testDebugUnitTest)
```
- Manual smoke check on Android emulator/device: select German and Arabic text in Chrome/Notes → tap **Poppy** in the selection toolbar → verify translucent Compose bottom sheet displays ranked parses in `< 50 ms` total perceived latency.

---

## Phase 6: English (`en`), Persian (`fa`), & Urdu (`ur`) Expansion + Full 5-Language Golden Pass

**Goal:** Complete all five target languages, activate full Arabic/Persian/Urdu script disambiguation, and pass all 50 cases in `tests/golden_tests.json`.

### Deliverables
- Python ETL modules:
  - `data_pipeline/langs/en.py` (UniMorph `eng` + Kaikki `en` + derivational affix rules → `packs/en.pack/`)
  - `data_pipeline/langs/fa.py` (Hazm + `apertium-pes` + UniMorph `fas` + Kaikki `fa` → `packs/fa.pack/`)
  - `data_pipeline/langs/ur.py` (`apertium-urd` + UniMorph `urd` + Kaikki `ur` → `packs/ur.pack/` — strictly excluding CLE Urdu)
- Rust analyzers in `crates/morph-core/src/analyzers/`:
  - `english.rs` (irregulars + multi-affix derivational peel with orthographic restoration)
  - `persian.rs` (`ك/ي → ک/ی` normalization, `ZWNJ` tolerance/restoration, clitics, ezafe, light verb MWEs)
  - `urdu.rs` (direct/oblique/vocative case, *ezafe* constructions, compound/light verbs, conservative Nastaliq space-omission splitting)
- Full `script.rs` Arabic/Persian/Urdu disambiguation scorer (`SPEC.md §6.2`) + multi-language fallback ranking.
- Rebuild macOS & Android apps with all 5 packs verified.

### Checkpoint Verification
```bash
for lang in de en ar fa ur; do
  python -m data_pipeline.build_pack --lang "$lang"
  python -m data_pipeline.common.verify_pack "packs/${lang}.pack"
done
cargo test --workspace
./scripts/run-golden-tests.sh --langs de,en,ar,fa,ur
cargo bench -p morph-core
```
**Exit Criteria:**
- All 5 compiled packs pass `verify_pack.py` and are each strictly `< 40 MB`.
- **50/50** cases in `tests/golden_tests.json` pass across German, English, Arabic, Persian, and Urdu.
- p99 latency remains `< 20 ms` across all 5 languages (including multi-language disambiguation on ambiguous Perso-Arabic tokens).
