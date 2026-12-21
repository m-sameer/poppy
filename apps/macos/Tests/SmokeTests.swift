import AppKit
import Foundation
import SwiftUI
import XCTest
@testable import PoppyBridge
@testable import PoppyMacOSCore

final class SmokeTests: XCTestCase {
    private func packsDirectoryURL() -> URL {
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
        XCTAssertTrue(topAr.morphemes.contains(where: { $0.morphemeType == .proclitic }))
        XCTAssertTrue(topAr.morphemes.contains(where: { $0.morphemeType == .root && $0.isNonConcatenative }))
        XCTAssertTrue(topAr.morphemes.contains(where: { $0.morphemeType == .pattern && $0.isNonConcatenative }))
        XCTAssertTrue(topAr.morphemes.contains(where: { $0.morphemeType == .enclitic }))
    }

    func testBiDiIsolationAndLTRRTLChipOrdering() throws {
        let bridge = try MorphEngineBridge(packsDir: packsDirectoryURL().path)

        XCTAssertEqual(BiDiFormatting.layoutDirection(for: .de), .leftToRight)
        XCTAssertEqual(BiDiFormatting.layoutDirection(for: .en), .leftToRight)
        XCTAssertEqual(BiDiFormatting.layoutDirection(for: .ar), .rightToLeft)
        XCTAssertEqual(BiDiFormatting.layoutDirection(for: .fa), .rightToLeft)
        XCTAssertEqual(BiDiFormatting.layoutDirection(for: .ur), .rightToLeft)

        let deTop = try XCTUnwrap(
            bridge.analyze(surface: "Arbeitsvertragsrecht", languageHint: .de, maxParses: 5).parses.first
        )
        for m in deTop.morphemes {
            let formatted = MorphemeChipLayout.formattedSurface(for: m)
            XCTAssertTrue(formatted.contains("\u{2068}") && formatted.contains("\u{2069}"))
        }

        let arTop = try XCTUnwrap(
            bridge.analyze(surface: "وبكتابهم", languageHint: .ar, maxParses: 5).parses.first
        )
        let arSlots = MorphemeChipLayout.buildSlots(from: arTop.morphemes)
        XCTAssertEqual(arSlots.count, arTop.morphemes.count - 1)
        if case .single(let first) = arSlots.first {
            XCTAssertEqual(first.morphemeType, .proclitic)
        } else {
            XCTFail("Expected first Arabic logical slot to be Proclitic")
        }
        if case .single(let last) = arSlots.last {
            XCTAssertEqual(last.morphemeType, .enclitic)
        } else {
            XCTFail("Expected last Arabic logical slot to be Enclitic")
        }
        XCTAssertTrue(arSlots.contains { slot in
            if case .stackedRootPattern(let root, _) = slot {
                return root.surface == "ك-ت-ب"
            }
            return false
        })
    }

    func testSentenceExtractionAndPanelClamping() {
        let text = "Erster Satz. Das Arbeitsvertragsrecht regelt die Beziehungen. Dritter Satz."
        let range = (text as NSString).range(of: "Arbeitsvertragsrecht")
        let extracted = AccessibilityCapture.extractSentenceContext(from: text, selectedRange: range)
        XCTAssertEqual(extracted?.sentence, "Das Arbeitsvertragsrecht regelt die Beziehungen.")
        XCTAssertEqual(extracted?.cursorUtf16Offset, 4)

        let visible = CGRect(x: 0, y: 0, width: 1440, height: 875)
        let size = CGSize(width: 440, height: 220)
        let origin = FloatingPanel.clampedOrigin(
            anchorRect: CGRect(x: 1350, y: 40, width: 60, height: 20),
            panelSize: size,
            visibleFrame: visible
        )
        XCTAssertLessThanOrEqual(origin.x + size.width, visible.maxX)
        XCTAssertGreaterThanOrEqual(origin.y, 60)
    }

    func testPopupParseCyclingWrapsAndClamps() throws {
        let bridge = try MorphEngineBridge(packsDir: packsDirectoryURL().path)
        let response = try bridge.analyze(surface: "وبكتابهم", languageHint: .ar, maxParses: 5)
        XCTAssertGreaterThan(response.parses.count, 1, "Expected multiple Arabic parses to cycle through")

        let viewModel = PopupViewModel()
        // Cycling with nothing loaded is a no-op staying at index 0.
        viewModel.selectNextParse()
        XCTAssertEqual(viewModel.selectedParseIndex, 0)

        viewModel.present(response)
        XCTAssertEqual(viewModel.selectedParseIndex, 0)
        viewModel.selectNextParse()
        XCTAssertEqual(viewModel.selectedParseIndex, 1)
        viewModel.selectPreviousParse()
        XCTAssertEqual(viewModel.selectedParseIndex, 0)
        // Wraps from first back to last.
        viewModel.selectPreviousParse()
        XCTAssertEqual(viewModel.selectedParseIndex, response.parses.count - 1)
        // Direct selection clamps into range.
        viewModel.selectParse(at: 999)
        XCTAssertEqual(viewModel.selectedParseIndex, response.parses.count - 1)
        viewModel.selectParse(at: -5)
        XCTAssertEqual(viewModel.selectedParseIndex, 0)
    }

    func testPopupSentenceRibbonSelection() throws {
        let bridge = try MorphEngineBridge(packsDir: packsDirectoryURL().path)
        let sentence = try bridge.analyzeSentence(
            text: "Das Arbeitsvertragsrecht regelt die Beziehungen.",
            languageHint: .de,
            maxParsesPerToken: 5
        )
        XCTAssertGreaterThan(sentence.tokens.count, 1, "Expected multiple sentence tokens")
        XCTAssertTrue(
            sentence.tokens.contains { $0.surface == "Arbeitsvertragsrecht" },
            "Expected the compound token in the ribbon"
        )

        let viewModel = PopupViewModel()
        let response = try bridge.analyze(surface: "Arbeitsvertragsrecht", languageHint: .de, maxParses: 5)
        viewModel.present(response)
        XCTAssertTrue(viewModel.sentenceTokens.isEmpty, "No ribbon before attach")

        viewModel.attachSentence(sentence, selectedSurface: "Arbeitsvertragsrecht")
        XCTAssertEqual(viewModel.sentenceTokens.count, sentence.tokens.count)
        XCTAssertEqual(
            viewModel.sentenceTokens[viewModel.selectedTokenIndex].surface,
            "Arbeitsvertragsrecht",
            "Originally looked-up token must be preselected"
        )

        // Tapping another token swaps the displayed response to it.
        viewModel.selectToken(at: 0)
        guard case .loaded(let first) = viewModel.status else {
            return XCTFail("Expected loaded status after token selection")
        }
        XCTAssertEqual(first.querySurface, viewModel.sentenceTokens[0].surface)
        XCTAssertEqual(viewModel.selectedTokenIndex, 0)

        // Out-of-range selection is a no-op.
        viewModel.selectToken(at: 999)
        XCTAssertEqual(viewModel.selectedTokenIndex, 0)

        // A fresh present() clears the ribbon state.
        viewModel.present(response)
        XCTAssertTrue(viewModel.sentenceTokens.isEmpty)
        XCTAssertEqual(viewModel.selectedTokenIndex, 0)
    }

    func testPanelClampedSizeFloorAndCaps() {
        let visible = CGRect(x: 0, y: 0, width: 1440, height: 900)
        // Short fitting content gets the 300pt floor (never a squeeze strip).
        XCTAssertEqual(FloatingPanel.clampedSize(for: NSSize(width: 480, height: 120), in: visible).height, 300)
        // Tall content caps at 640 (or visible height - 40 on small screens).
        XCTAssertEqual(FloatingPanel.clampedSize(for: NSSize(width: 480, height: 2000), in: visible).height, 640)
        let smallVisible = CGRect(x: 0, y: 0, width: 800, height: 600)
        XCTAssertEqual(FloatingPanel.clampedSize(for: NSSize(width: 480, height: 2000), in: smallVisible).height, 560)
        // Width stays clamped to the 480pt content width on wide screens.
        XCTAssertEqual(FloatingPanel.clampedSize(for: NSSize(width: 480, height: 400), in: visible).width, 480)
    }

    func testDebugModeDefaultsOffAndMigratesLegacyLatencyPreference() {
        let suite = "org.poppy.tests.\(UUID().uuidString)"
        let defaults = UserDefaults(suiteName: suite)!
        defaults.removePersistentDomain(forName: suite)
        defer { defaults.removePersistentDomain(forName: suite) }

        // Fresh installs: diagnostic numbers hidden by default.
        XCTAssertFalse(PoppySettings(defaults: defaults).debugMode)

        // An explicitly stored legacy "Show Lookup Speed" choice migrates.
        defaults.set(true, forKey: "org.poppy.showLatency")
        XCTAssertTrue(PoppySettings(defaults: defaults).debugMode)

        // Explicitly turning Debug Mode off persists over the legacy value.
        let settings = PoppySettings(defaults: defaults)
        settings.debugMode = false
        XCTAssertFalse(PoppySettings(defaults: defaults).debugMode)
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
