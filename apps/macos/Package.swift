// swift-tools-version: 5.9
import PackageDescription

let package = Package(
    name: "PoppyMacOS",
    platforms: [
        .macOS(.v13),
    ],
    products: [
        .library(
            name: "PoppyBridge",
            targets: ["PoppyBridge"]
        ),
        .library(
            name: "PoppyMacOSCore",
            targets: ["PoppyMacOSCore"]
        ),
        .executable(
            name: "Poppy",
            targets: ["Poppy"]
        ),
        .executable(
            name: "PoppySmokeRunner",
            targets: ["PoppySmokeRunner"]
        ),
    ],
    targets: [
        .binaryTarget(
            name: "MorphCoreFFI",
            path: "Frameworks/MorphCore.xcframework"
        ),
        .target(
            name: "COnnxRuntime",
            path: "Sources/COnnxRuntime",
            publicHeadersPath: "include"
        ),
        .target(
            name: "PoppyBridge",
            dependencies: ["MorphCoreFFI"],
            path: "Sources/Bridge"
        ),
        .target(
            name: "PoppyMacOSCore",
            dependencies: ["PoppyBridge", "COnnxRuntime"],
            path: "Sources",
            exclude: ["Bridge", "COnnxRuntime", "Launcher", "SmokeRunner"],
            sources: ["Capture", "Dictionaries", "Services", "UI", "PoppyApp.swift"],
            linkerSettings: [
                .linkedFramework("AppKit"),
                .linkedFramework("SwiftUI"),
                .linkedFramework("Carbon"),
                .linkedFramework("ApplicationServices"),
                .linkedFramework("AVFoundation"),
                .linkedFramework("CoreText"),
                .linkedFramework("Security"),
            ]
        ),
        .executableTarget(
            name: "Poppy",
            dependencies: ["PoppyMacOSCore", "PoppyBridge"],
            path: "Sources/Launcher"
        ),
        .executableTarget(
            name: "PoppySmokeRunner",
            dependencies: ["PoppyMacOSCore", "PoppyBridge"],
            path: "Sources/SmokeRunner"
        ),
        .testTarget(
            name: "PoppySmokeTests",
            dependencies: ["PoppyMacOSCore", "PoppyBridge"],
            path: "Tests"
        ),
    ]
)
