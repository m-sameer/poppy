// swift-tools-version: 5.9
import PackageDescription

// Poppy iOS / iPadOS native app package (Phase 12 Run E).
//
// Layout mirrors apps/macos/Package.swift. A single xcframework ships two platform slices so the
// package can be built both for host tooling and for the iOS simulator from one module name:
//
//   * MorphCoreFFI -> Frameworks/MorphCore.xcframework
//       - macos-arm64_x86_64 slice  : linked by the host smoke runner & unit tests.
//       - ios-arm64-simulator slice : linked by the `Poppy` iOS app target.
//
//   * PoppyCore    -> pure logic + SwiftUI UI building blocks (BiDi, typography, pack validation,
//                     morpheme chips). References the UniFFI domain types only through the bridge.
//   * PoppyBridge  -> thin UniFFI wrapper (`MorphEngineBridge`) over the generated bindings.
//
// `PoppyCore` contains zero morphological analysis: every parse goes through morph-core over UniFFI.
// Language packs are loaded from disk at runtime and are never bundled (`AGENTS.md` §1.2 / §3).
let package = Package(
    name: "PoppyIOS",
    platforms: [
        // iOS 16 is the lowest deployment target that cleanly supports the ported UI
        // (FileImporter, `.regularMaterial`, Dynamic Type). No feature requires iOS 17.
        .macOS(.v13),
        .iOS(.v16),
    ],
    products: [
        .library(name: "PoppyCore", targets: ["PoppyCore"]),
        .library(name: "PoppyBridge", targets: ["PoppyBridge"]),
        .executable(name: "Poppy", targets: ["Poppy"]),
        .executable(name: "PoppyIOSSmokeRunner", targets: ["PoppyIOSSmokeRunner"]),
    ],
    targets: [
        // --- Native Rust engine (static lib bundled inside the dual-slice xcframework) ---
        .binaryTarget(
            name: "MorphCoreFFI",
            path: "Frameworks/MorphCore.xcframework"
        ),

        // --- Thin UniFFI wrapper (no business logic; thin API delegation only, AGENTS.md §2) ---
        .target(
            name: "PoppyBridge",
            dependencies: ["MorphCoreFFI"],
            path: "Sources/Bridge"
        ),

        // --- Pure logic + UI building blocks (no native runtime logic) ---
        .target(
            name: "PoppyCore",
            dependencies: ["PoppyBridge"],
            path: "Sources/PoppyCore"
        ),

        // --- The iOS/iPadOS app (SwiftUI). It links the `ios-arm64-simulator` xcframework
        //     slice at build time; build the simulator product via:
        //     swift build --package-path apps/ios --swift-sdk arm64-apple-ios17.0-simulator --product Poppy
        .executableTarget(
            name: "Poppy",
            dependencies: ["PoppyCore", "PoppyBridge"],
            path: "Sources/Poppy"
        ),

        // --- Host smoke runner: opens the repo's packs/ and runs 12-language checks. ---
        .executableTarget(
            name: "PoppyIOSSmokeRunner",
            dependencies: ["PoppyCore", "PoppyBridge"],
            path: "Sources/PoppyIOSSmokeRunner"
        ),

        // --- Host unit tests (pure logic; link the host xcframework slice for the module). ---
        .testTarget(
            name: "PoppyIOSTests",
            dependencies: ["PoppyCore", "PoppyBridge"],
            path: "Tests/PoppyIOSTests"
        ),
    ]
)
