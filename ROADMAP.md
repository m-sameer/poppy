# Poppy — Phased Vertical-Slice Roadmap (`ROADMAP.md`)

Every phase below delivers a **runnable, locally verifiable vertical slice**. Do not start Phase `N+1` until all exit criteria for Phase `N` pass locally (see `AGENTS.md §5`).

---

## Phase 1: Python ETL Pipeline + Offline Packs for German (`de`) & Arabic (`ar`)

**Goal:** Prove both morphological extremes early—recursive concatenative compounding with _Fugenlaute_ (German) and non-concatenative unvocalized root-and-pattern + stacked clitics (Arabic)—by compiling self-contained, verified offline packs.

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
  - `analyzers/german.rs` (direct inflection lookup, separable verb prefix resolution, recursive CharSplit + _Fugenlaute_ compound splitter, derivational peel)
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

## Phase 5.1: Native-Grade Android Popup UX — Fluid, Edge-to-Edge Bottom Sheet

**Goal:** Tighten the integration of the swipe-up popup/menu with the app so it feels native, fluid, and edge-to-edge: the sheet lives naturally in the app hierarchy with proper drag states, tracks the finger 1:1 with clean fling snapping, extends seamlessly behind system bars, and honors Android 14+ predictive back.

**Dependencies / Ordering:**

- Builds on Phase 5 (`MorphBottomSheet.kt`, translucent `ProcessTextActivity`); do not start before Phase 5 exit criteria pass.
- Bump Material 3 to ≥ 1.3 **first** (predictive back + improved `ModalBottomSheet`) — before gesture/inset work.
- Enable edge-to-edge **before** tuning `WindowInsets` (inset padding is meaningless until the layout actually draws behind the system bars).
- Wire predictive back **last**, once sheet state (peek/expanded/half) is stable.

### Deliverables

- **Popup container & architecture** — `MorphBottomSheet.kt` on a native bottom-sheet pattern (Material 3 `ModalBottomSheet`, or custom `AnchoredDraggable` in Compose / `BottomSheetBehavior` + `BottomSheetDialogFragment` in XML Views) with a proper drag handle and peek/expanded states, so the popup lives naturally in the app hierarchy.
- **Smooth gesture tracking & nested scrolling** — 1:1 finger tracking for the vertical swipe-up gesture; nested-scroll coordination so an upward swipe expands the sheet before scrolling inner content, and a downward swipe from the top of the list collapses the sheet in one continuous gesture; fling velocity passed to spring/tween animations so quick flicks snap cleanly open or closed.
- **Edge-to-edge & system insets** — `enableEdgeToEdge()` with correct `WindowInsets` handling: the sheet background extends seamlessly behind the bottom navigation/gesture bar while interactive content remains padded above it; scrim styling and system-bar icon appearance (`isAppearanceLightNavigationBars`) synced with the active theme.
- **Predictive back integration (Android 14+)** — edge-swipe back shrinks/previews and dismisses the popup cleanly (automatic on Material 3 `ModalBottomSheet` 1.3+, or `OnBackPressedCallback` with `handleOnBackProgressed` for custom sheets / Views).

### Checkpoint Verification

```bash
(cd apps/android && ./gradlew assembleDebug testDebugUnitTest)
```

- Compose UI / gesture instrumentation tests for sheet state transitions (peek ↔ expanded), to the extent feasible.
- On-device acceptance checks (below) on a real device with a gesture navigation bar.

**Exit Criteria:**

- **Velocity & continuity:** a fast upward flick snaps the sheet open smoothly — no stalling, no flickering.
- **Nested-scroll handoff:** a continuous pull-down from a scrolled inner list reaches the list top and collapses the sheet in a single gesture.
- **System bars:** the sheet background extends cleanly behind the gesture pill — no blank strip, no overlapping controls.
- Phase 5 smoke checks (text-selection toolbar → popup in `< 50 ms`) remain unregressed.

---

## Phase 5.2: Dependency Ribbon UI — S1 Arcs in the Sentence Ribbon (macOS & Android)

**Status:** Complete (2026-12-23). The arc band was replaced on 2026-12-24 by the sentence outline (`SPEC.md §8.3`–`§8.4`, `docs/superpowers/specs/2026-12-24-reading-sheet-design.md`).

**Goal:** Visualize the shipped S1 dependency parse in both native apps: the sentence ribbon draws a dependency arc band (head + UD relation per token), with the selected token's arc highlighted and labeled. Closes the Android ribbon parity gap (the Android ribbon previously had no call sites).

### Deliverables

- **Arc model (both platforms)** — pure app-side `DependencyArcs.build(tokens, sentences)` mapping the engine's `SentenceAnalysisResponse` to drawable edges; resolves per-sentence 0-based `head` to global token indices via sentence UTF-16 spans; root detected structurally (`head ==` in-sentence position), never off the label string (`SPEC.md §8.4`).
- **Android** — `MorphEngineBridge.analyzeSentence` delegation; two-phase attach in `ProcessTextActivity` (single-word result first, `analyzeSentence(context)` on `Dispatchers.Default` for multi-word selections, `isFinishing` guard, typed `MorphException` → ribbon-slot caption); `Loaded` state gains `sentence`/`arcs`/`selectedTokenIndex`/`sentenceError`; `SentenceTokenRibbon.kt` revived with a 52 dp arc band (measured chip centers, quadratic Béziers, relation label pill on the selected arc, root tick, head-chip border).
- **macOS** — `SentenceTokenRibbon.swift` wraps the existing `FlowLayout` in a 48 pt arc band (`Canvas` + `onGeometryChange`-measured chip frames, wrapped-row control-point lift); `PopupViewModel.attachSentence` stores `sentenceArcs` (reset in `present`/`presentError`); token swap reuses the existing `selectToken` pattern.
- **Docs** — `SPEC.md §8.2` (Android two-phase attach) + new `SPEC.md §8.4` (Dependency Ribbon Rendering).

### Checkpoint Verification

```bash
(cd apps/android && ./gradlew testDebugUnitTest)   # DependencyArcsTest (8 fixtures incl. de-sent-01 golden)
(cd apps/macos && swift test)                      # DependencyArcsTests — mirrored fixtures 1:1
./scripts/build-android.sh && ./scripts/build-macos.sh
```

**Exit Criteria:**

- Pinned golden sentence `de-sent-01` (8 tokens, root with non-`"root"` label) produces 8 arcs with the structurally detected root — asserted in both test suites.
- Multi-sentence head mapping (2nd-sentence heads → global indices) verified in both suites.
- Zero Rust/UniFFI/pack/golden changes: engine contract (`TokenSyntax.head` semantics) untouched; `tests/golden_tests.json` unmodified.

---

## Phase 6: English (`en`), Persian (`fa`), & Urdu (`ur`) Expansion + Full 5-Language Golden Pass

**Goal:** Complete all five target languages, activate full Arabic/Persian/Urdu script disambiguation, and pass all 51 cases in `tests/golden_tests.json`.

> **Scope change (2026-12-23, user-directed):** the seven languages `he`, `hi`, `bn`, `pa`, `sd`, `tr`, `az` were removed from Poppy; the target set is now exactly `de`, `en`, `ar`, `fa`, `ur`. Their 70 golden cases were deleted from the oracle (now 51 cases: de 11, en/ar/fa/ur 10 each). No remaining case was edited.

### Deliverables

- Python ETL modules:
  - `data_pipeline/langs/en.py` (UniMorph `eng` + Kaikki `en` + derivational affix rules → `packs/en.pack/`)
  - `data_pipeline/langs/fa.py` (Hazm + `apertium-pes` + UniMorph `fas` + Kaikki `fa` → `packs/fa.pack/`)
  - `data_pipeline/langs/ur.py` (`apertium-urd` + UniMorph `urd` + Kaikki `ur` → `packs/ur.pack/` — strictly excluding CLE Urdu)
- Rust analyzers in `crates/morph-core/src/analyzers/`:
  - `english.rs` (irregulars + multi-affix derivational peel with orthographic restoration)
  - `persian.rs` (`ك/ي → ک/ی` normalization, `ZWNJ` tolerance/restoration, clitics, ezafe, light verb MWEs)
  - `urdu.rs` (direct/oblique/vocative case, _ezafe_ constructions, compound/light verbs, conservative Nastaliq space-omission splitting)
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
- **51/51** cases in `tests/golden_tests.json` pass across German, English, Arabic, Persian, and Urdu.
- p99 latency remains `< 20 ms` across all 5 languages (including multi-language disambiguation on ambiguous Perso-Arabic tokens).

---

## Phase 7: Trustworthy Readings (all five languages)

**Goal:** A linguist or advanced learner can see why a reading was offered, how sure it is, and where it comes from.

### Deliverables

1. Pack schema 1.2.0: per-row sources, vocalization and romanization, separate `fa`/`ur` homographs, compact morphemes ([SPEC §5.2](SPEC.md#52-canonical-sqlite-schema-lexicondb)).
2. Evidence labels and sources on every reading, in the CLI and all three apps ([SPEC §3.3](SPEC.md#33-evidence-and-sources)).
3. Typed vowels, hamza and ezafe used in ranking ([SPEC §4.4](SPEC.md#44-typed-vowel-marks-vowelsrs)).
4. `tests/scholar_tests.json`, run by `cargo test -p morph-core --test scholar_readings`.

### Checkpoint Verification

- The full check list in `AGENTS.md §5`, with `tests/golden_tests.json` untouched.
- The maintainer reviews the scholar test suite. Its `review_status` stays `awaiting maintainer review` until then.
