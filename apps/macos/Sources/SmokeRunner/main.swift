import AppKit
import Foundation
import PoppyBridge
import PoppyMacOSCore
import SwiftUI

func assertCheck(_ condition: @autoclosure () -> Bool, _ message: String) {
    if !condition() {
        fputs("FAIL: \(message)\n", stderr)
        exit(1)
    }
}

/// Renders a SwiftUI view into an offscreen `NSBitmapImageRep` to verify layout & snapshot integrity.
@MainActor
func renderSnapshot<V: View>(of view: V, width: CGFloat = 480) -> NSBitmapImageRep? {
    let hosting = NSHostingView(rootView: view)
    let fitting = hosting.fittingSize
    let size = NSSize(width: width, height: max(120, fitting.height))
    hosting.frame = NSRect(origin: .zero, size: size)
    hosting.layoutSubtreeIfNeeded()
    guard let rep = hosting.bitmapImageRepForCachingDisplay(in: hosting.bounds) else {
        return nil
    }
    hosting.cacheDisplay(in: hosting.bounds, to: rep)
    return rep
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

@MainActor
func runAllTests() {
    // Initialize AppKit without activating UI so offscreen SwiftUI/NSHostingView snapshots work headlessly.
    _ = NSApplication.shared

    do {
        // 1. UniFFI Bridge & Offline Pack Tests (DE + AR)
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

        // Verify typed MorphError propagation
        var gotPackNotFound = false
        do {
            _ = try MorphEngineBridge(packsDir: "/nonexistent/poppy/packs")
        } catch MorphError.PackNotFound {
            gotPackNotFound = true
        }
        assertCheck(gotPackNotFound, "Expected MorphError.PackNotFound for invalid packsDir")

        // 2. BiDi & LTR/RTL Chip Ordering Tests (SPEC.md §8.3)
        assertCheck(BiDiFormatting.layoutDirection(for: .de) == .leftToRight, "DE must be LTR")
        assertCheck(BiDiFormatting.layoutDirection(for: .en) == .leftToRight, "EN must be LTR")
        assertCheck(BiDiFormatting.layoutDirection(for: .ar) == .rightToLeft, "AR must be RTL")
        assertCheck(BiDiFormatting.layoutDirection(for: .fa) == .rightToLeft, "FA must be RTL")
        assertCheck(BiDiFormatting.layoutDirection(for: .ur) == .rightToLeft, "UR must be RTL")

        // German LTR slot ordering: Arbeit | -s- | vertrag | -s- | recht
        let deSlots = MorphemeChipLayout.buildSlots(from: topDe.morphemes)
        assertCheck(deSlots.count == topDe.morphemes.count, "German compound should have 1 slot per morpheme")
        for morpheme in topDe.morphemes {
            let formatted = MorphemeChipLayout.formattedSurface(for: morpheme)
            assertCheck(
                formatted.contains("\u{2068}") && formatted.contains("\u{2069}"),
                "Every DE chip must be wrapped in U+2068..U+2069, got: \(formatted)"
            )
        }

        // Arabic RTL slot ordering: Proclitic(و) -> Proclitic(ب) -> Stacked(Root ك-ت-ب + Pattern فِعَال) -> Enclitic(هم)
        let arSlots = MorphemeChipLayout.buildSlots(from: topAr.morphemes)
        assertCheck(
            arSlots.count == topAr.morphemes.count - 1,
            "Arabic Root+Pattern should collapse into 1 stacked slot (expected \(topAr.morphemes.count - 1), got \(arSlots.count))"
        )
        guard case .single(let firstAr) = arSlots.first, firstAr.morphemeType == .proclitic else {
            fputs("FAIL: First logical Arabic slot (rightmost in RTL) must be Proclitic\n", stderr)
            exit(1)
        }
        guard case .single(let lastAr) = arSlots.last, lastAr.morphemeType == .enclitic else {
            fputs("FAIL: Last logical Arabic slot (leftmost in RTL) must be Enclitic\n", stderr)
            exit(1)
        }
        let hasStackedRootPattern = arSlots.contains { slot in
            if case .stackedRootPattern(let r, let p) = slot {
                let formattedRoot = MorphemeChipLayout.formattedSurface(for: r)
                let formattedPattern = MorphemeChipLayout.formattedSurface(for: p)
                return r.surface == "ك-ت-ب"
                    && formattedRoot.hasPrefix("√ \u{2068}")
                    && formattedRoot.hasSuffix("\u{2069}")
                    && formattedPattern.hasPrefix("\u{2068}")
                    && formattedPattern.hasSuffix("\u{2069}")
            }
            return false
        }
        assertCheck(hasStackedRootPattern, "Expected stacked Root (√) + Pattern slot with FSI/PDI isolation")

        // 3. Sentence Context Extraction & Coordinate Conversion Tests (SPEC.md §8.1)
        let sampleText = "Erster Satz. Das Arbeitsvertragsrecht regelt die Beziehungen. Dritter Satz."
        let range = (sampleText as NSString).range(of: "Arbeitsvertragsrecht")
        let extracted = AccessibilityCapture.extractSentenceContext(from: sampleText, selectedRange: range)
        assertCheck(extracted != nil, "Expected sentence context extraction to succeed")
        assertCheck(
            extracted?.sentence == "Das Arbeitsvertragsrecht regelt die Beziehungen.",
            "Unexpected extracted sentence: \(extracted?.sentence ?? "nil")"
        )
        assertCheck(extracted?.cursorUtf16Offset == 4, "Expected UTF-16 offset 4, got \(String(describing: extracted?.cursorUtf16Offset))")

        assertCheck(AccessibilityCapture.sanitizeSelectedToken("  «Arbeitsvertragsrecht», ") == "Arbeitsvertragsrecht", "Token sanitization failed")
        assertCheck(AccessibilityCapture.sanitizeSelectedToken("   ...") == nil, "Punctuation-only token should return nil")

        let appKitRect = AccessibilityCapture.axRectToAppKitRect(
            CGRect(x: 100, y: 200, width: 80, height: 20),
            primaryScreenHeight: 900
        )
        assertCheck(appKitRect == CGRect(x: 100, y: 680, width: 80, height: 20), "AX->AppKit coordinate conversion mismatch")

        // 4. FloatingPanel Screen-Edge Clamping Tests
        let visibleFrame = CGRect(x: 0, y: 0, width: 1440, height: 875)
        let panelSize = CGSize(width: 440, height: 220)
        // Near bottom-right corner: must clamp X inside right edge and flip above anchor Y.
        let clampedOrigin = FloatingPanel.clampedOrigin(
            anchorRect: CGRect(x: 1350, y: 40, width: 60, height: 20),
            panelSize: panelSize,
            visibleFrame: visibleFrame
        )
        assertCheck(clampedOrigin.x + panelSize.width <= visibleFrame.maxX, "Panel overflowed right screen edge")
        assertCheck(clampedOrigin.y >= 60, "Panel near bottom edge should flip above anchor")
        assertCheck(clampedOrigin.y + panelSize.height <= visibleFrame.maxY, "Panel overflowed top screen edge")

        // 5. Offscreen SwiftUI Snapshot Tests (DE LTR & AR RTL Popups)
        let deVM = PopupViewModel()
        deVM.present(deResponse)
        let deSnapshot = renderSnapshot(of: PopupContentView(viewModel: deVM))
        assertCheck(deSnapshot != nil && (deSnapshot?.pixelsWide ?? 0) > 0 && (deSnapshot?.pixelsHigh ?? 0) > 0, "Failed to render DE LTR PopupContentView snapshot")

        let arVM = PopupViewModel()
        arVM.present(arResponse)
        let arSnapshot = renderSnapshot(of: PopupContentView(viewModel: arVM))
        assertCheck(arSnapshot != nil && (arSnapshot?.pixelsWide ?? 0) > 0 && (arSnapshot?.pixelsHigh ?? 0) > 0, "Failed to render AR RTL PopupContentView snapshot")

        print(
            "[PASS] Poppy macOS Phase 4 suite: "
                + "DE LTR (\(deSlots.count) slots, \(deResponse.elapsedUs) µs, snapshot \(deSnapshot!.pixelsWide)x\(deSnapshot!.pixelsHigh)), "
                + "AR RTL (\(arSlots.count) slots incl. stacked Root+Pattern, \(arResponse.elapsedUs) µs, snapshot \(arSnapshot!.pixelsWide)x\(arSnapshot!.pixelsHigh)), "
                + "BiDi FSI/PDI, sentence capture, screen clamping & typed MorphError OK"
        )
    } catch {
        fputs("FAIL: Unexpected error: \(error)\n", stderr)
        exit(1)
    }
}

MainActor.assumeIsolated {
    runAllTests()
}
