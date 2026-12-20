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
            name: "PoppyBridge",
            dependencies: ["MorphCoreFFI"],
            path: "Sources/Bridge"
        ),
        .executableTarget(
            name: "PoppySmokeRunner",
            dependencies: ["PoppyBridge"],
            path: "Sources/SmokeRunner"
        ),
        .testTarget(
            name: "PoppySmokeTests",
            dependencies: ["PoppyBridge"],
            path: "Tests"
        ),
    ]
)
