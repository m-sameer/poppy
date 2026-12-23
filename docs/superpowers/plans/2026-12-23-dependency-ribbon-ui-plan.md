# Implementation Plan — Dependency Ribbon UI (S1 arcs, Android + macOS)

Date: 2026-12-23
Spec: `docs/superpowers/specs/2026-12-23-dependency-ribbon-ui-design.md` (approved, committed `5aa8934`)

Order chosen so each step is independently verifiable; pure-logic steps first.

## Steps

1. **Android pure arc builder** — `ui/DependencyArcs.kt` (`DependencyArc` + `buildArcs`
   per spec §4) + `test/kotlin/com/poppy/ui/DependencyArcsTest.kt` (5 fixtures per spec §8,
   incl. golden `de-sent-01` sentence and two-sentence mapping).
   Gate: `./gradlew :app:testDebugUnitTest`.
2. **Android bridge method** — `MorphEngineBridge.analyzeSentence(...)` thin delegation.
   Gate: compiles in step 3's build.
3. **Android state + two-phase flow** — `MorphLookupUiState.Loaded` gains
   `sentence/arcs/selectedTokenIndex/sentenceError`; `ProcessTextActivity` phase-2
   `analyzeSentence` attach (preselect matching token, `isFinishing` guard, typed
   `sentenceError`), `onSelectToken` swap to token's `AnalysisResponse`.
   Gate: `./gradlew :app:testDebugUnitTest` (state-swap logic test).
4. **Android ribbon + arcs UI** — `SentenceTokenRibbon.kt` rewritten: Box { Canvas arc
   band (52 dp, measured chip centers via `onGloballyPositioned`, TextMeasurer labels);
   Row scrollable chips } — wired into `LoadedAnalysisBody`; `sentenceError` caption.
   Gate: `./scripts/build-android.sh` + unit tests.
5. **macOS pure arc builder** — `UI/DependencyArcs.swift` + `Tests/DependencyArcsTests.swift`
   (mirrored fixtures). Gate: `swift test` (package test target).
6. **macOS ribbon arcs** — `SentenceTokenRibbon.swift` ZStack + Canvas over `FlowLayout`
   (`onGeometryChange` chip frames, 48 pt inset when arcs exist); `PopupViewModel`
   `sentenceArcs` from `attachSentence`; `PopupContentView` passes arcs.
   Gate: `./scripts/build-macos.sh` + `swift test`.
7. **Docs** — `SPEC.md §8.2` update + new `§8.4 Dependency Ribbon Rendering`;
   `ROADMAP.md` backlog check-off.
8. **Live smoke** — install new debug APK on Pixel 9a; in-app DE literary demo →
   screencap of arcs; macOS relaunch → select German sentence → screenshot.
9. **Commits** — logical per-area commits (android-logic / android-ui / macos / docs),
   push; CI runs the macOS job + golden oracle (unchanged expectations → must stay green).

## Verification commands (AGENTS.md §5, app-only changes)

- `./scripts/build-android.sh`
- `./gradlew :app:testDebugUnitTest` (from `apps/android`)
- `./scripts/build-macos.sh`
- `swift test` (macOS package smoke tests)
- No Rust/pack/golden/README changes expected.
