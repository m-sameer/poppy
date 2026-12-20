import Foundation
import XCTest
@testable import PoppyBridge

final class SmokeTests: XCTestCase {
    private func packsDirectoryURL() -> URL {
        // Resolve <repo>/packs from apps/macos/Tests/SmokeTests.swift
        let fileURL = URL(fileURLWithPath: #filePath)
        return fileURL
            .deletingLastPathComponent() // Tests
            .deletingLastPathComponent() // macos
            .deletingLastPathComponent() // apps
            .deletingLastPathComponent() // repo root
            .appendingPathComponent("packs")
    }

    func testLoadsGermanAndArabicPacksAndAnalyzesOffline() throws {
        let packsDir = packsDirectoryURL().path
        let bridge = try MorphEngineBridge(packsDir: packsDir)

        let packs = bridge.loadedPacks()
        let languages = Set(packs.map(\.language))
        XCTAssertTrue(languages.contains(.de), "Expected de.pack to be loaded")
        XCTAssertTrue(languages.contains(.ar), "Expected ar.pack to be loaded")

        // German recursive compound with Fugenlaute
        let deResponse = try bridge.analyzeWithContext(
            surface: "Arbeitsvertragsrecht",
            contextSentence: "Das Arbeitsvertragsrecht regelt die Beziehungen zwischen Arbeitgeber und Arbeitnehmer.",
            cursorUtf16Offset: 4,
            languageHint: .de,
            maxParses: 5
        )
        XCTAssertEqual(deResponse.detectedScript, .latin)
        let topDe = try XCTUnwrap(deResponse.parses.first)
        XCTAssertEqual(topDe.language, .de)
        XCTAssertEqual(topDe.lemma, "Arbeitsvertragsrecht")
        XCTAssertTrue(
            topDe.morphemes.contains(where: { $0.morphemeType == .linkingElement && $0.surface == "s" }),
            "Expected -s- Fugenlaut chip in German compound"
        )
        XCTAssertGreaterThanOrEqual(topDe.morphemes.count, 5)

        // Arabic stacked proclitics + non-concatenative root & pattern + enclitic
        let arResponse = try bridge.analyzeWithContext(
            surface: "وبكتابهم",
            contextSentence: "قرأ الطلاب وبكتابهم الجديد.",
            cursorUtf16Offset: nil,
            languageHint: .ar,
            maxParses: 5
        )
        XCTAssertEqual(arResponse.detectedScript, .arabic)
        let topAr = try XCTUnwrap(arResponse.parses.first)
        XCTAssertEqual(topAr.language, .ar)
        XCTAssertEqual(topAr.root, "ك-ت-ب")
        XCTAssertTrue(
            topAr.morphemes.contains(where: { $0.morphemeType == .proclitic }),
            "Expected Arabic proclitic chips"
        )
        XCTAssertTrue(
            topAr.morphemes.contains(where: { $0.morphemeType == .root && $0.isNonConcatenative }),
            "Expected non-concatenative Root chip"
        )
        XCTAssertTrue(
            topAr.morphemes.contains(where: { $0.morphemeType == .pattern && $0.isNonConcatenative }),
            "Expected non-concatenative Pattern chip"
        )
        XCTAssertTrue(
            topAr.morphemes.contains(where: { $0.morphemeType == .enclitic }),
            "Expected Arabic enclitic chip"
        )
    }

    func testInvalidPacksDirectoryThrowsTypedMorphError() {
        XCTAssertThrowsError(try MorphEngineBridge(packsDir: "/nonexistent/poppy/packs")) { error in
            guard case MorphError.PackNotFound = error else {
                XCTFail("Expected MorphError.PackNotFound, got \(error)")
                return
            }
        }
    }
}
