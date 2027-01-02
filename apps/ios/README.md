# Poppy for iOS / iPadOS

A **native, offline-first** morphological popup dictionary for iOS and iPadOS, built with SwiftUI and
backed by the same pure-Rust `morph-core` engine used on macOS and Android.

Pick any word in any app (via system **Share → Poppy**, or the in-app lookup) and see its full
morphological breakdown — morphemes, lemmas, English glosses, **UniMorph 4.0** tags, and Semitic
roots & patterns — with **zero network calls**.

Supported languages (5): `de`, `en`, `ar`, `fa`, `ur`.

---

## Architecture

The package is split into strict layers following [`AGENTS.md` §2](../../AGENTS.md#2-strict-layer-decoupling).
**No Swift code performs any morphological analysis** — every parse goes through the native engine over
UniFFI, and language packs are loaded from disk at runtime and are **never bundled**.

```
┌──────────────────────────────────────────────────────────────────┐
│  Poppy  (SwiftUI app: AppCoordinator, LookupView, PacksManager)   │
│   └─ depends on  PoppyCore + PoppyBridge                          │
├──────────────────────────────────────────────────────────────────┤
│  PoppyCore  (pure logic + UI building blocks:                     │
│               BiDi/typography, pack validation, morpheme chips)   │
│   └─ depends on  PoppyBridge                                      │
├──────────────────────────────────────────────────────────────────┤
│  PoppyBridge  (thin UniFFI wrapper: MorphEngineBridge over the    │
│               generated MorphCore.swift bindings)                 │
│   └─ links  MorphCoreFFI                                          │
├──────────────────────────────────────────────────────────────────┤
│  MorphCoreFFI  (binaryTarget → Frameworks/MorphCore.xcframework)  │
│       • macos-arm64_x86_64       → host smoke runner & unit tests │
│       • ios-arm64-simulator      → the `Poppy` iOS app            │
│       • ios-arm64                → the `Poppy` app on a device    │
│       (all under the single module name `MorphCoreFFI`)            │
└──────────────────────────────────────────────────────────────────┘
        │
        ▼
  libmorph_uniffi.a  ←  `cargo build -p morph-uniffi` (Rust, 4 targets)
        │
        ▼
  morph-core  (morphology) ·  lexicon.db / *.fst packs  (loaded from disk)
```

### Layer responsibilities

| Layer            | Path                               | Responsibility                                                                                                                                            |
| :--------------- | :--------------------------------- | :-------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **Poppy**        | `Sources/Poppy`                    | SwiftUI views, app lifecycle, pack discovery, text capture. No analysis logic.                                                                            |
| **PoppyCore**    | `Sources/PoppyCore`                | Platform-neutral rendering rules: BiDi layout, script typography, line-height, `FSI/PDI` isolation, pack validation. **Zero native calls, zero parsing.** |
| **PoppyBridge**  | `Sources/Bridge`                   | Thin `MorphEngineBridge` delegating to the UniFFI-generated `MorphCore.swift` bindings. No linguistic rules.                                              |
| **MorphCoreFFI** | `Frameworks/MorphCore.xcframework` | Dual/tri-slice static library wrapping `libmorph_uniffi.a` + the embedded C header (`MorphCoreFFI.h`).                                                    |

---

## Supported languages & typography

Per [`AGENTS.md`](../../AGENTS.md#engineering-rules-for-coding-agents), every chip, surface, and
lemma string is wrapped in a Unicode **First-Strong Isolate … Pop Directional Isolate**
(`U+2068` … `U+2069`) so mixed-script text never reorders. [`BiDiFormatting.swift`](Sources/PoppyCore/BiDiFormatting.swift)
is the single source of truth:

| Group                  | Languages  | Layout        | Line-height |
| :--------------------- | :--------- | :------------ | :---------- |
| Arabic (Amiri)         | `ar`       | right-to-left | `1.76`      |
| Persian (IranNastaliq) | `fa`       | right-to-left | `2.4`       |
| Urdu (Gulzar)          | `ur`       | right-to-left | `2.7`       |
| Latin-family (LTR)     | `de`, `en` | left-to-right | `1.2`       |

The three fonts are bundled from [`assets/fonts/`](../../assets/fonts/) into the app and its Share and Action extensions.

---

## Language packs (never bundled)

Following [`AGENTS.md` §3](../../AGENTS.md#dataset--licensing-hygiene) and the licensing
data–code separation rule, packs are loaded from disk at runtime and are **never embedded** in the
app or the xcframework. The engine resolves the packs root in this order:

1. `POPPY_PACKS_DIR` environment variable (if the directory exists)
2. a `--packs <dir>` command-line argument (if the directory exists)
3. the saved `UserDefaults` value (`org.poppy.ios.packsDir`, if it exists)
4. the shared app-group `packs` directory (`group.org.poppy.shared`, if it
   contains any `.pack` — where extensions import packs for shared use)
5. the on-disk `Application Support/Poppy/packs` directory (a development-checkout fallback)

Use **Manage Packs** inside the app to pick the folder containing your compiled `<lang>.pack`
directories, or set `POPPY_PACKS_DIR` when running the smoke runner / tests.

---

## Building & testing

### Prerequisites

- macOS 14+ with **Xcode 15+** (Swift 6 toolchain).
- A rustup toolchain with the four targets installed: `aarch64-apple-darwin`, `x86_64-apple-darwin`,
  `aarch64-apple-ios`, `aarch64-apple-ios-sim`.
- Compiled language packs under `packs/` at the repo root (see below for generating them).

The Rust engine is built and packaged into the xcframework by the build script. Run it to (re)generate
the Swift/UniFFI bindings and assemble the three-slice `MorphCore.xcframework`:

```bash
./scripts/build-ios.sh
```

This will:

1. Install any missing rustup targets.
2. Build `morph-uniffi` (release) for the two macOS slices and both iOS targets.
3. Generate the UniFFI Swift + C headers.
4. Assemble `apps/ios/Frameworks/MorphCore.xcframework` (`macos-arm64_x86_64`, `ios-arm64-simulator`, `ios-arm64`).
5. Build the host tooling, then the `Poppy` app plus the Share/Action/Widget
   appexes for the iOS simulator.
6. Assemble the installable simulator bundle at `apps/ios/build/Poppy.app`
   (Info.plist + compiled `LaunchScreen.storyboard` + `PlugIns/*.appex`,
   ad-hoc signed with `Resources/Poppy.entitlements`). The launch screen is
   **required**: without `UILaunchStoryboardName`, iOS 27 runs the app in a
   letterboxed compatibility window instead of edge-to-edge fullscreen.

> **Note on cross-compilation.** SwiftPM strips the `-target` flag from `-Xswiftc`, so `swift build
--destination` does _not_ cross-compile to the iOS simulator on this toolchain. The app's simulator
> build is instead driven by the native `--swift-sdk` mechanism (see `build-ios.sh`), which resolves
> the `iPhoneSimulator` SDK via `xcrun`.

### Host tooling (smoke runner + unit tests)

The host smoke runner opens the repo's `packs/` and verifies every language offline against the golden
oracle; the unit tests cover the pure-logic layers only.

```bash
# Build everything for the host.
swift build --package-path apps/ios

# Run the offline smoke suite (5 languages, oracle-driven).
swift run --package-path apps/ios PoppyIOSSmokeRunner

# Run the pure-logic unit tests.
swift test  --package-path apps/ios
```

### Building the iOS app

```bash
# Build the `Poppy` app for the iOS simulator (arm64-apple-ios17.0-simulator slice).
swift build --package-path apps/ios \
  --swift-sdk arm64-apple-ios17.0-simulator \
  --product Poppy
```

The resulting simulator binary links `SwiftUI` / `UIKit` / `Foundation` and the `ios-arm64-simulator`
slice of `MorphCoreFFI`. `./scripts/build-ios.sh` additionally assembles the installable
`apps/ios/build/Poppy.app` bundle (see above); install and launch it with:

```bash
xcrun simctl install booted apps/ios/build/Poppy.app
xcrun simctl launch booted org.poppy.ios
```

### Extensions & shared container (Phase 12)

The bundle embeds three appexes under `PlugIns/`, built as SPM executable
targets and assembled by `build-ios.sh` (SPM has no extension shim, so the
Share/Action binaries enter through `NSExtensionMain`, bound via
`@_silgen_name` — the iOS 27 SDK exports the symbol from Foundation but
ships no header declaration):

| Extension              | Point                           | Bundle ID              | Behavior                                            |
| :--------------------- | :------------------------------ | :--------------------- | :-------------------------------------------------- |
| `PoppyShareExtension`  | `com.apple.share-services`      | `org.poppy.ios.share`  | Analyzes shared plain text, shows top parse + chips |
| `PoppyActionExtension` | `com.apple.ui-services`         | `org.poppy.ios.action` | Same lookup UI from the selection/action menu       |
| `PoppyWidgetExtension` | `com.apple.widgetkit-extension` | `org.poppy.ios.widget` | Today widget: 3 most recent lookups                 |

All three share `PoppyExtensionCore` (`LookupExtensionViewController`) for
Share/Action and read/write history through `RecentLookupStore` in the
`group.org.poppy.shared` app-group suite (`Resources/Poppy.entitlements`);
the app records every successful lookup there and reloads widget timelines.
Verify registration headlessly with
`xcrun simctl spawn booted pluginkit -m | grep poppy` — all three bundle IDs
must appear. Visual share-sheet/widget-gallery interaction still requires a
manual simulator pass.

Remaining Phase 12 work: Handoff (`NSUserActivity` iOS↔macOS), iCloud sync
of history/packs, full Dynamic Type audit, and App Store signing (no
certificates on this host; simulator builds are ad-hoc signed).

### Generating language packs

Language packs are produced by the Python ETL pipeline (`data_pipeline/`) and validated against the
size/latency/licensing gates in [`SPEC.md` §9](../../SPEC.md#9-dataset-and-licensing-rules):

```bash
python -m data_pipeline.build_pack --lang ar      # per language
python -m data_pipeline.common.verify_pack packs/ar.pack
```

Place the compiled pack directories under `packs/` (or point `POPPY_PACKS_DIR` at them) before building
the smoke runner or launching the app.

---

## Safety rules enforced here

- **No silent failures.** `MorphEngineBridge` is `throws` and surfaces typed
  [`MorphError`](../../crates/morph-uniffi/src/lib.rs) variants (`PackNotFound`, `InvalidPack`,
  `SchemaMismatch`, `Internal`) — never swallowed.
- **No analysis in Swift.** `PoppyCore` and `PoppyBridge` contain only rendering/delegation logic; all
  morphology runs in `morph-core`.
- **Packs never bundled.** The xcframework ships only the static library and its C header.
- **Immutable oracle.** `tests/golden_tests.json` is never modified to make tests pass.
