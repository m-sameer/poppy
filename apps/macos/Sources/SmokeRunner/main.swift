import Foundation
import PoppyBridge

func assertCheck(_ condition: @autoclosure () -> Bool, _ message: String) {
    if !condition() {
        fputs("FAIL: \(message)\n", stderr)
        exit(1)
    }
}

let packsDir: String = {
    if CommandLine.arguments.count > 1 {
        return CommandLine.arguments[1]
    }
    let fileURL = URL(fileURLWithPath: #filePath)
    return fileURL
        .deletingLastPathComponent() // SmokeRunner
        .deletingLastPathComponent() // Sources
        .deletingLastPathComponent() // macos
        .deletingLastPathComponent() // apps
        .deletingLastPathComponent() // repo root
        .appendingPathComponent("packs")
        .path
}()

do {
    let bridge = try MorphEngineBridge(packsDir: packsDir)
    let packs = bridge.loadedPacks()
    let languages = Set(packs.map(\.language))
    assertCheck(languages.contains(.de), "Expected de.pack to be loaded")
    assertCheck(languages.contains(.ar), "Expected ar.pack to be loaded")

    let deResponse = try bridge.analyzeWithContext(
        surface: "Arbeitsvertragsrecht",
        contextSentence: "Das Arbeitsvertragsrecht regelt die Beziehungen zwischen Arbeitgeber und Arbeitnehmer.",
        cursorUtf16Offset: 4,
        languageHint: .de,
        maxParses: 5
    )
    assertCheck(deResponse.detectedScript == .latin, "Expected Latin script for German")
    guard let topDe = deResponse.parses.first else {
        fputs("FAIL: Expected German parses\n", stderr)
        exit(1)
    }
    assertCheck(topDe.language == .de, "Expected .de language")
    assertCheck(topDe.lemma == "Arbeitsvertragsrecht", "Expected lemma Arbeitsvertragsrecht, got \(topDe.lemma)")
    assertCheck(
        topDe.morphemes.contains(where: { $0.morphemeType == .linkingElement && $0.surface == "s" }),
        "Expected -s- Fugenlaut chip"
    )
    assertCheck(topDe.morphemes.count >= 5, "Expected >= 5 morphemes for Arbeitsvertragsrecht")

    let arResponse = try bridge.analyzeWithContext(
        surface: "وبكتابهم",
        contextSentence: "قرأ الطلاب وبكتابهم الجديد.",
        cursorUtf16Offset: nil,
        languageHint: .ar,
        maxParses: 5
    )
    assertCheck(arResponse.detectedScript == .arabic, "Expected Arabic script")
    guard let topAr = arResponse.parses.first else {
        fputs("FAIL: Expected Arabic parses\n", stderr)
        exit(1)
    }
    assertCheck(topAr.language == .ar, "Expected .ar language")
    assertCheck(topAr.root == "ك-ت-ب", "Expected root ك-ت-ب, got \(String(describing: topAr.root))")
    assertCheck(
        topAr.morphemes.contains(where: { $0.morphemeType == .proclitic }),
        "Expected Arabic proclitic chips"
    )
    assertCheck(
        topAr.morphemes.contains(where: { $0.morphemeType == .root && $0.isNonConcatenative }),
        "Expected non-concatenative Root chip"
    )
    assertCheck(
        topAr.morphemes.contains(where: { $0.morphemeType == .pattern && $0.isNonConcatenative }),
        "Expected non-concatenative Pattern chip"
    )
    assertCheck(
        topAr.morphemes.contains(where: { $0.morphemeType == .enclitic }),
        "Expected Arabic enclitic chip"
    )

    // Verify typed MorphError propagation
    var gotPackNotFound = false
    do {
        _ = try MorphEngineBridge(packsDir: "/nonexistent/poppy/packs")
    } catch MorphError.PackNotFound {
        gotPackNotFound = true
    }
    assertCheck(gotPackNotFound, "Expected MorphError.PackNotFound for invalid packsDir")

    print("[PASS] Swift UniFFI smoke test: DE (\(topDe.morphemes.count) morphemes, \(deResponse.elapsedUs) µs), AR (\(topAr.morphemes.count) morphemes, root=\(topAr.root ?? "nil"), \(arResponse.elapsedUs) µs), typed MorphError OK")
} catch {
    fputs("FAIL: Unexpected error: \(error)\n", stderr)
    exit(1)
}
