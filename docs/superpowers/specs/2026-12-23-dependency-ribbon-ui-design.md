# Dependency Ribbon UI — S1 Syntax Visualization (Android + macOS)

Date: 2026-12-23
Status: Approved (user, 2026-12-23)
Follows: `2026-12-21-syntactic-analysis-design.md` (S1). That spec's UI section — "ribbon
role labels + popup Syntax section; tree view deferred" — was never implemented; this spec
is its concrete realization, scoped to the sentence ribbon with drawn dependency arcs.

## 1. Problem

S1 shipped the _engine_ side of dependency parsing: `TokenAnalysis.syntax`
(`TokenSyntax { head, relation, pos, pos_score }`), the `analyze_sentence` UniFFI API, and
the pinned sentence golden case (`de-sent-01`). But no UI on either platform renders the
syntax:

- **macOS** calls `analyzeSentence` and shows a word ribbon — chips only, no arcs, no
  relation labels, no root indication.
- **Android** never calls `analyzeSentence` at all: `MorphEngineBridge.kt` doesn't expose
  it, `SentenceTokenRibbon.kt` is dead code (zero call sites), and the bottom sheet only
  shows single-word parses.

The `sein` pack fix (`f7aa1a5`) is already live on both devices (verified on the Pixel:
installed `files/packs/de.pack/lexicon.db` resolves `ist` → `sein` `V;IND;SG;3;PRS`), so
morphology already works — the dependency structure is computed but invisible.

**Goal:** make the S1 parse visible in both apps: a sentence ribbon whose dependency arcs
(head + UD relation per token) are drawn above the word chips, with the selected token's
arc highlighted and labeled.

## 2. Approved scope decisions

| Question              | Decision                                                                                                                                                                                       |
| --------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Syntax display        | Ribbon + **drawn arcs** (full S1 visualization)                                                                                                                                                |
| Single-word selection | **No ribbon** — Android capture has no surrounding context for single-word selections; unchanged behavior. (Context expansion via the stubbed `AccessibilityCaptureProvider` is a later pass.) |
| Platforms             | **Both** — Android (primary ask) and macOS parity in the same pass                                                                                                                             |
| Arc computation       | **App-side pure builder** (approach A below) — no engine/schema change                                                                                                                         |

## 3. Engine data contract (fixed, from `morph-core`)

- `SentenceAnalysisResponse { text, sentences: [SentenceSplit(span)], tokens: [TokenAnalysis] }`
- `TokenAnalysis.index` — **global** token index within the whole analyzed text.
- `TokenAnalysis.span.utf16_start` — token's UTF-16 offset in the text.
- `TokenSyntax.head` — **0-based index within the token's own sentence** (sentence
  position, not global). Root tokens point at themselves (`head == sentence position`).
  (`crates/morph-core/src/schema.rs:329`, `lib.rs` `attach_syntax`, golden note on
  `de-sent-01`.)
- `TokenSyntax.relation` — UD relation label (`nsubj`, `obj`, `acl`, …; the root token's
  label is whatever the model emitted — the UI treats `isRoot` structurally, not by label).
- Syntax is attached per sentence; sentences need ≥ 2 tokens; sentences longer than
  `seq_len_cap` are parsed for their first `seq_len_cap` tokens (later tokens:
  `syntax == None`). Packs without a syntax component: every token `syntax == None`.

## 4. Approach: app-side pure arc builder

**Chosen (A).** One small pure function per platform, mirrored implementations, mirrored
fixtures:

```
data class DependencyArc(
    val dependentIndex: Int,   // global token index
    val headIndex: Int,        // global token index (== dependentIndex for root)
    val label: String,         // UD relation string
    val isRoot: Boolean,
)
```

```
buildArcs(tokens, sentences) -> [DependencyArc]:
    arcs = []
    for sent in sentences:
        idxs = [i for i in 0..<tokens.size, in token order,
                where tokens[i].span.utf16_start in [sent.span.utf16_start, sent.span.utf16_end)]
        if idxs.size < 2: continue
        for k in 0..<idxs.size:
            s = tokens[idxs[k]].syntax ?: continue
            if s.head !in 0..<idxs.size: continue        // defensive; engine guarantees validity
            arcs += DependencyArc(idxs[k], idxs[s.head], s.relation, isRoot = (s.head == k))
    return arcs
```

Rules:

- The sentence-membership test mirrors the engine's own overlap test in `attach_syntax`
  (token start offset within the sentence span), so the UI's sentence positions always
  match the positions the parser used.
- Pure index arithmetic — **zero morphological logic** (layer rule).
- No Rust, UniFFI, pack, schema, or golden-oracle changes of any kind.

**Rejected alternatives:** engine-side precomputed global head (schema change → golden
re-pin + pack schema + full Rust verification for a presentational need); geometry-only
view heuristic (cannot map heads across sentences).

## 5. Rendering model (both platforms)

The ribbon is a row (Android: horizontally scrollable `Row`; macOS: existing wrapping
`FlowLayout` — no layout behavior changes) of the existing BiDi-isolated word chips, with
an **arc band** (Android 52 dp / macOS 48 pt) reserved above the chips **only when at
least one arc exists**. Zero arcs → ribbon renders exactly as today.

Per arc (drawn as a quadratic Bézier from dependent chip top-center to head chip top-center):

- All arcs: 1.2 dp/pt stroke, `outline` color at 40% opacity.
- **Selected token's arc** (the token currently swapped into the parse panel): 2 dp/pt,
  theme primary/accent, **relation label at the Bézier midpoint** (monospace 10–11
  sp/pt on a small pill background for legibility).
- **Root:** no curve. A short tick at the chip top-center; the "root" label shows only
  when the root token is the selected one.
- The head chip of the selected arc gets a 1.5 dp/pt primary border.
- Arc height scales with horizontal span (clamped to the band). macOS wrapped rows:
  control point lifts above the higher endpoint, plus a fixed increment per row of
  vertical separation.
- Chip centers are measured, not assumed: Android via `onGloballyPositioned`
  (`positionIn(canvasCoordinates)`), macOS via `onGeometryChange`. Writes are guarded
  (no state update when the change is < 0.5 px) to avoid scroll thrash.
- RTL: chips flow RTL for RTL languages (existing `LocalLayoutDirection` /
  `layoutDirection` handling). Arc geometry is physical-coordinate based, so it is
  direction-agnostic. Relation labels are ASCII → drawn LTR, no isolates needed. Chip
  surfaces keep their existing `FSI`/`PDI` isolation (SPEC §8.3).

**Interaction:** tapping/clicking a chip swaps the parse panel to that token's parses
(existing macOS `PopupViewModel.selectToken` pattern; same shape on Android) and highlights
that token's arc. No hover state (kept identical on both platforms).

**Degradation:** non-syntax pack, single-token sentence, tokens beyond `seq_len_cap`, or
any `syntax == None` token → simply no arc for that token. If no token has syntax, the
ribbon is chips-only (today's look). Nothing ever renders an arc to an unmapped head
(defensive skip, unit-tested).

## 6. Android changes (`apps/android/app/src/main/kotlin/com/poppy/`)

1. **`bridge/MorphEngineBridge.kt`** — add thin delegation (no logic, per layer rule):
   ```kotlin
   fun analyzeSentence(text: String, languageHint: Language? = null,
                       maxParses: UByte = 5u): SentenceAnalysisResponse
   ```
2. **`ui/DependencyArcs.kt` (new)** — `DependencyArc` + `buildArcs` (Kotlin) exactly per §4.
3. **`ui/MorphBottomSheet.kt`** — `MorphLookupUiState.Loaded` gains:
   - `sentence: SentenceAnalysisResponse? = null` (tokens + spans + candidates + latency)
   - `arcs: List<DependencyArc> = emptyList()` (precomputed at attach, §6.5)
   - `selectedTokenIndex: Int = 0`
   - `sentenceError: String? = null`
     `LoadedAnalysisBody` renders the ribbon (when `sentence != null`) after the header row
     and divider, **before** the parse switcher (same order as the macOS popup). A
     non-null `sentenceError` renders as a small secondary caption in the ribbon's slot
     (typed error surfaced, never swallowed — AGENTS §6.3).
4. **`ui/SentenceTokenRibbon.kt`** — revived from dead code. Signature gains
   `arcs: List<DependencyArc>`; body becomes `Box { Canvas(arc band); Row(scrollable) chips }`
   per §5. Chips themselves unchanged (isolation, RTL, selection styling).
5. **`ProcessTextActivity.kt`** — two-phase analysis (mirrors macOS `attachSentence`):
   - Phase 1 (existing): `analyzeWithContext`/`analyze` → `Loaded(response)` — sheet is
     immediately useful for single words.
   - Phase 2: when `captured.context != null` (≥ 2 words selected), launch
     `engine.analyzeSentence(context, hint, settings.maxParses)` on
     `Dispatchers.Default`; on success set
     `sentence = response`, `selectedTokenIndex` = first token whose
     `surface`/`normalizedSurface` equals the captured surface (else 0),
     `arcs` precomputed via `buildArcs`. On `MorphException` set `sentenceError`
     (typed message). Guard state writes with `isFinishing`.
   - `onSelectToken(idx)` → swap the visible response to the token's
     `AnalysisResponse` (constructed from `token.surface/normalizedSurface/detectedScript`
     - `sentence.languageCandidates` + `token.parses` + original `elapsedUs` — the same
       construction macOS does) and update `selectedTokenIndex`.

## 7. macOS changes (`apps/macos/Sources/`)

1. **`UI/DependencyArcs.swift` (new)** — mirrored `DependencyArc` + `buildArcs` per §4.
2. **`UI/SentenceTokenRibbon.swift`** — wrap the existing `FlowLayout` in a `ZStack`:
   a `Canvas` draws the arc band using measured chip frames
   (`onGeometryChange(for: CGRect.self)` into a `[Int: CGRect]` state), per §5. Top inset
   (48 pt) added only when `arcs` is non-empty. Signature gains `arcs: [DependencyArc]`.
3. **`UI/PopupContentView.swift` / `PopupViewModel`** — `attachSentence` additionally
   stores `sentenceArcs = DependencyArcs.build(sentence.tokens, sentence.sentences)`
   (`@Published`), passed into the ribbon. No other view-model changes
   (`selectToken` already swaps parses from the token).
4. Popup height: the ribbon's `onResize` already refits the panel; the arc band is part
   of the ribbon's measured size, so no extra plumbing.

## 8. Testing

**Shared fixtures (mirrored in both suites):**

1. Golden sentence `Ich hatte Gelegenheit eines seiner Seminare zu besuchen` (8 tokens,
   1 sentence) → 8 arcs, root at sentence position 1 (golden `de-sent-01` heads).
2. Multi-sentence `Der Mann ist groß. Die Frau ist klein.` → second-sentence heads map to
   global indices 7–10; 8 arcs total.
3. Root: `isRoot == true`, `headIndex == dependentIndex`, label as emitted by model.
4. `Hallo.` (1 token) → `syntax == None` → no arcs, no crash.
5. Defensive: a hand-built token with `head` out of range → arc skipped, rest intact.

**Suites:** `apps/android/app/src/test/kotlin/com/poppy/ui/DependencyArcsTest.kt`
(JUnit 4 — existing convention, no Robolectric) and `apps/macos/Tests/DependencyArcsTests.swift`
(XCTest alongside `SmokeTests`). State-level tests for the Android select-token swap in
`DependencyArcsTest.kt` or a companion file (pure logic, no Android framework).

**No changes to** `tests/golden_tests.json`, any pack, or any Rust code.

## 9. Documentation

- **`SPEC.md §8.2`** — Android entry updated: multi-word selections additionally run
  `analyze_sentence` and show the dependency ribbon in the bottom sheet; single-word
  selection behavior unchanged.
- **`SPEC.md` new `§8.4 Dependency Ribbon Rendering (macOS & Android)`** — the §4 arc
  model and mapping rule (single source of truth), §5 geometry/interaction/degradation
  rules, BiDi notes.
- **`ROADMAP.md`** — check off "Android ribbon parity (syntax arcs in Android ribbon)";
  the macOS arc parity item (if present) as well.

## 10. Non-goals (explicit)

- Single-word context expansion on Android (needs the AccessibilityService capture —
  stub exists, separate pass).
- iOS track.
- Any engine, pack, schema, or golden-oracle change.
- Hover-to-preview on macOS (click/tap only, parity with Android).
- Tree/graph view of the full dependency tree (deferred per S1 spec).

## 11. Verification (AGENTS.md §5 — app changes only)

- Android: `./scripts/build-android.sh` + `./gradlew testDebugUnitTest` (new JUnit green).
- macOS: `./scripts/build-macos.sh` + Swift smoke tests (`swift test`).
- No Rust/pack changes → no cargo gate, no `verify_pack`, no README regeneration, no
  golden re-run.
- Live smoke (Pixel 9a): install new debug APK; open Poppy's in-app German literary demo
  (`Die Zeit ist kurz, die Kunst ist lang.`) → screencap showing ribbon + arcs; then a
  manual `ACTION_PROCESS_TEXT` selection of a sentence containing `ist`/`sind`/`war`
  confirming the root + attachment labels (e.g. `Der Mann ist groß.` → `ist` root,
  `Mann` nsubj, `groß` predattr/attr).
- Live smoke (macOS): relaunch app, select a German sentence, screenshot the popup.

## 12. Risks & mitigations

| Risk                                                                        | Mitigation                                                                                                           |
| --------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------- |
| `onGloballyPositioned` fires every scroll frame → state thrash              | compare before writing (≥ 0.5 px delta only)                                                                         |
| Compose Canvas label drawing                                                | `rememberTextMeasurer()`, pill background, measured width                                                            |
| macOS wrapped ribbon: chip and head in different rows                       | control point above higher endpoint + per-row increment; eyeballed in smoke                                          |
| Phase-2 write after sheet dismissed                                         | `isFinishing` guard                                                                                                  |
| Generated Kotlin `AnalysisResponse` constructor availability for token-swap | verify in generated code at implementation time; fallback: store the token's parse list + metadata directly in state |
| Model emits non-`root` labels on the root token (see `de-sent-01` note)     | UI keys off `isRoot` structurally, never off the label string                                                        |
