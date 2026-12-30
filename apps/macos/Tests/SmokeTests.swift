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
        XCTAssertEqual(BiDiFormatting.layoutDirection(for: .ar), .rightToLeft)
        XCTAssertEqual(BiDiFormatting.layoutDirection(for: .fa), .rightToLeft)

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

    func testMultiWordSelectionBecomesFirstWordLookupWithContext() {
        let rect = CGRect(x: 0, y: 0, width: 10, height: 10)

        // Single word passes through unchanged.
        let single = CapturedSelection(
            surface: "Arbeitsvertragsrecht",
            contextSentence: "Das Arbeitsvertragsrecht regelt die Beziehungen.",
            cursorUtf16Offset: 4,
            anchorRect: rect,
            source: .accessibility
        )
        let singleTarget = AccessibilityCapture.lookupTarget(from: single)
        XCTAssertFalse(singleTarget.multiWordSelection)
        XCTAssertEqual(singleTarget.surface, "Arbeitsvertragsrecht")
        XCTAssertEqual(singleTarget.contextSentence, single.contextSentence)
        XCTAssertEqual(singleTarget.cursorUtf16Offset, 4)

        // Multi-word with extracted context: first word is looked up, the
        // surrounding sentence stays the context, offset preserved.
        let phrase = CapturedSelection(
            surface: "Arbeitsvertragsrecht regelt",
            contextSentence: "Das Arbeitsvertragsrecht regelt die Beziehungen.",
            cursorUtf16Offset: 4,
            anchorRect: rect,
            source: .accessibility
        )
        let phraseTarget = AccessibilityCapture.lookupTarget(from: phrase)
        XCTAssertTrue(phraseTarget.multiWordSelection)
        XCTAssertEqual(phraseTarget.surface, "Arbeitsvertragsrecht")
        XCTAssertEqual(phraseTarget.contextSentence, "Das Arbeitsvertragsrecht regelt die Beziehungen.")
        XCTAssertEqual(phraseTarget.cursorUtf16Offset, 4)

        // Multi-word without context (pasteboard fallback): the selection
        // itself becomes the context, anchored at offset 0.
        let bare = CapturedSelection(
            surface: "quick brown fox",
            contextSentence: nil,
            cursorUtf16Offset: nil,
            anchorRect: rect,
            source: .pasteboardFallback
        )
        let bareTarget = AccessibilityCapture.lookupTarget(from: bare)
        XCTAssertTrue(bareTarget.multiWordSelection)
        XCTAssertEqual(bareTarget.surface, "quick")
        XCTAssertEqual(bareTarget.contextSentence, "quick brown fox")
        XCTAssertEqual(bareTarget.cursorUtf16Offset, 0)

        // RTL multi-word: same rule, first (rightmost) word is the lookup.
        let rtl = CapturedSelection(
            surface: "وبكتابهم الجديد",
            contextSentence: nil,
            cursorUtf16Offset: nil,
            anchorRect: rect,
            source: .accessibility
        )
        let rtlTarget = AccessibilityCapture.lookupTarget(from: rtl)
        XCTAssertTrue(rtlTarget.multiWordSelection)
        XCTAssertEqual(rtlTarget.surface, "وبكتابهم")
        XCTAssertEqual(rtlTarget.contextSentence, "وبكتابهم الجديد")
    }

    func testMultiWordSelectionEndToEndRibbonListsAllWords() throws {
        let bridge = try MorphEngineBridge(packsDir: packsDirectoryURL().path)
        let selection = CapturedSelection(
            surface: "Arbeitsvertragsrecht regelt",
            contextSentence: "Das Arbeitsvertragsrecht regelt die Beziehungen.",
            cursorUtf16Offset: 4,
            anchorRect: CGRect.zero,
            source: .accessibility
        )
        let target = AccessibilityCapture.lookupTarget(from: selection)
        XCTAssertTrue(target.multiWordSelection)
        XCTAssertEqual(target.surface, "Arbeitsvertragsrecht")

        // The first word resolves against the shared context.
        let first = try bridge.analyzeWithContext(
            surface: target.surface,
            contextSentence: target.contextSentence!,
            cursorUtf16Offset: target.cursorUtf16Offset,
            languageHint: .de,
            maxParses: 5
        )
        XCTAssertFalse(first.parses.isEmpty, "First word must parse against the selection context")

        // The ribbon response lists every selected word individually.
        let sentence = try bridge.analyzeSentence(
            text: target.contextSentence!,
            languageHint: .de,
            maxParsesPerToken: 5
        )
        for word in ["Arbeitsvertragsrecht", "regelt"] {
            XCTAssertTrue(
                sentence.tokens.contains { $0.surface == word },
                "Expected \(word) listed individually in the ribbon"
            )
        }

        let viewModel = PopupViewModel()
        viewModel.present(first)
        viewModel.attachSentence(sentence, selectedSurface: target.surface)
        XCTAssertEqual(
            viewModel.sentenceTokens[viewModel.selectedTokenIndex].surface,
            "Arbeitsvertragsrecht",
            "First selected word must be preselected in the ribbon"
        )
    }

    func testRibbonSurvivesOutOfVocabularyToken() throws {
        let bridge = try MorphEngineBridge(packsDir: packsDirectoryURL().path)
        let sentence = try bridge.analyzeSentence(
            text: "Das Arbeitsvertragsrecht regelt Xyzzy.",
            languageHint: .de,
            maxParsesPerToken: 5
        )
        let oovIndex = try XCTUnwrap(
            sentence.tokens.firstIndex(where: { $0.parses.isEmpty }),
            "Expected an out-of-vocabulary token with no parses"
        )

        let viewModel = PopupViewModel()
        let response = try bridge.analyze(surface: "Arbeitsvertragsrecht", languageHint: .de, maxParses: 5)
        viewModel.present(response)
        viewModel.attachSentence(sentence, selectedSurface: "Arbeitsvertragsrecht")
        XCTAssertFalse(viewModel.sentenceTokens.isEmpty)

        // Selecting the OOV token swaps in an empty-parses response but the
        // word list must stay visible so the other words remain reachable.
        viewModel.selectToken(at: oovIndex)
        guard case .loaded(let swapped) = viewModel.status else {
            return XCTFail("Expected loaded status after selecting the OOV token")
        }
        XCTAssertTrue(swapped.parses.isEmpty, "OOV token must have no parses")
        XCTAssertEqual(viewModel.sentenceTokens.count, sentence.tokens.count)
        XCTAssertEqual(viewModel.selectedTokenIndex, oovIndex)

        // Cycling back to a known word restores its parses with the ribbon intact.
        viewModel.selectToken(at: 0)
        guard case .loaded(let restored) = viewModel.status else {
            return XCTFail("Expected loaded status after re-selecting a known word")
        }
        XCTAssertFalse(restored.parses.isEmpty)
        XCTAssertEqual(viewModel.sentenceTokens.count, sentence.tokens.count)
    }

    func testForcedRibbonFlagLifecycle() throws {
        let bridge = try MorphEngineBridge(packsDir: packsDirectoryURL().path)
        let sentence = try bridge.analyzeSentence(
            text: "Das Arbeitsvertragsrecht regelt die Beziehungen.",
            languageHint: .de,
            maxParsesPerToken: 5
        )
        let response = try bridge.analyze(surface: "Arbeitsvertragsrecht", languageHint: .de, maxParses: 5)

        let viewModel = PopupViewModel()
        viewModel.present(response)
        XCTAssertFalse(viewModel.ribbonForced)

        // A multi-word selection forces the ribbon on.
        viewModel.attachSentence(sentence, selectedSurface: "Arbeitsvertragsrecht", forced: true)
        XCTAssertTrue(viewModel.ribbonForced)

        // An ordinary contextual lookup does not.
        viewModel.attachSentence(sentence, selectedSurface: "Arbeitsvertragsrecht")
        XCTAssertFalse(viewModel.ribbonForced)

        // A fresh lookup clears the flag (a later forced attach re-sets it).
        viewModel.present(response)
        XCTAssertFalse(viewModel.ribbonForced)
        XCTAssertTrue(viewModel.sentenceTokens.isEmpty)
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

    func testArabicDpAmbiguityAndOnnxResolution() throws {
        let packsURL = packsDirectoryURL()
        let bridge = try MorphEngineBridge(packsDir: packsURL.path)
        let sentence = try bridge.analyzeSentence(
            text: "اعتمدت على كتاب الطالب الكبير",
            languageHint: .ar,
            maxParsesPerToken: 5
        )
        XCTAssertFalse(
            sentence.ambiguityCandidates.isEmpty,
            "Expected ConstructState ambiguity candidate for كتاب الطالب الكبير"
        )
        let repoRoot = packsURL.deletingLastPathComponent()
        let modelURL = repoRoot.appendingPathComponent("dist/models/arabert-dp/arabert_dp_int8.onnx")
        let vocabURL = repoRoot.appendingPathComponent("dist/models/arabert-dp/arabert_vocab.txt")
        let resolved: [ArabertDpResolution] = ArabertDpService.shared.resolve(
            sentence: sentence.text,
            candidates: sentence.ambiguityCandidates,
            modelPath: modelURL,
            vocabPath: vocabURL
        )
        XCTAssertEqual(resolved.count, sentence.ambiguityCandidates.count)
        let first = try XCTUnwrap(resolved.first)
        XCTAssertEqual(first.probN1 + first.probN2, 1.0, accuracy: 1e-4)
        if FileManager.default.fileExists(atPath: modelURL.path) {
            XCTAssertTrue(first.modelBacked, "Expected live int8 AraBERTv02 ONNX inference on macOS")
        }

        // Verify DP resolution directly updates the syntactic tree without cycles.
        let baseArcs = DependencyArcs.build(tokens: sentence.tokens, sentences: sentence.sentences)
        let (updatedTokens, updatedArcs, appliedCount) = ArabertDpService.applyToSyntax(
            tokens: sentence.tokens,
            sentences: sentence.sentences,
            arcs: baseArcs,
            resolutions: resolved
        )
        XCTAssertGreaterThan(appliedCount, 0)
        let dep = Int(first.candidate.modifierTokenIndex)
        let expectedHead = Int(first.prefersN1 ? first.candidate.headN1Index : first.candidate.complementN2Index)
        let updatedArc = try XCTUnwrap(updatedArcs.first(where: { $0.dependentIndex == dep }))
        XCTAssertEqual(updatedArc.headIndex, expectedHead)
        XCTAssertTrue(updatedTokens[dep].syntax?.source.contains("arXiv:2610.02529") == true)

        // Verify Chu-Liu/Edmonds MST breaks a 2-cycle optimally.
        // Nodes: 0=ROOT, 1, 2. Cycle 1<->2 with weights 10, 10; 1<-0 has weight 5, 2<-0 has weight 2.
        // Optimal MST breaks 1->2 so 1 attaches to 0 (5) and 2 attaches to 1 (10) = total 15.
        let scores: [Float] = [
            -1e9, -1e9, -1e9,
             5.0, -1e9, 10.0,
             2.0, 10.0, -1e9,
        ]
        let mst = ArabicNeuroSymbolicPipeline.shared.decodeChuLiuEdmonds(scores: scores, n: 3)
        XCTAssertEqual(mst, [0, 0, 1])

        // End-to-end integrated pipeline test (Symboliser + CAMeLBERT-Mix + AraBERTv02 DP + MST)
        let modelsRoot = repoRoot.appendingPathComponent("dist/models")
        let pipelineOut = ArabicNeuroSymbolicPipeline.shared.run(
            sentenceText: sentence.text,
            tokens: sentence.tokens,
            sentences: sentence.sentences,
            baseArcs: baseArcs,
            ambiguityCandidates: sentence.ambiguityCandidates,
            overrideResolutions: nil,
            modelsRoot: modelsRoot
        )
        XCTAssertEqual(pipelineOut.arcs.count, sentence.tokens.count)
        if FileManager.default.fileExists(atPath: modelsRoot.appendingPathComponent("camelbert-syntax/camelbert_syntax_int8.onnx").path) {
            XCTAssertTrue(pipelineOut.usedCamelBert, "Expected live CAMeLBERT-Mix Biaffine int8 ONNX inference")
            XCTAssertTrue(pipelineOut.usedNeuralIrab, "Expected live multi-task CAMeLBERT-Mix iʿrāb head output")
            // Verify tree-guided i'rab + tanwin legality: كتاب (mudaf after على), الطالب (definite poss), الكبير (definite adj)
            for idx in [2, 3, 4] where idx < pipelineOut.tokens.count {
                let voc = try XCTUnwrap(pipelineOut.tokens[idx].vocalization?.text)
                XCTAssertFalse(
                    voc.contains("\u{064B}") || voc.contains("\u{064C}") || voc.contains("\u{064D}"),
                    "Definite or construct-state noun \(voc) must not take tanwīn"
                )
            }
        }

        // Verify semantic homograph feedback promotes matching parse & preserves final case ending
        let targetTok = pipelineOut.tokens[2] // كتاب
        if let firstLemma = targetTok.parses.last?.lemma {
            let (semUpdated, matchedIdx) = ArabicNeuroSymbolicPipeline.applyRecommendedReading(
                reading: firstLemma,
                to: targetTok
            )
            XCTAssertNotNil(matchedIdx)
            XCTAssertNotNil(semUpdated.vocalization?.text)
        }
    }

    func testBayanUniFFIPipelineAndWavRendering() throws {
        let expanded = bayanExpandNumbers(text: "في عام 2025")
        XCTAssertTrue(expanded.contains("ألفان") || expanded.contains("عشرون"))
        let packet = try bayanPhonemizePhrase(vowelledSentence: "اَلْكِتَابُ كَبِيرٌ", voice: "pm2")
        XCTAssertFalse(packet.tokensNoCues.isEmpty)
        XCTAssertEqual(packet.tokensNoCues.count, packet.stressNoCues.count)
        let wav = try bayanRenderWav(phraseWaveforms: [[0.0, 0.25, -0.25, 0.1]])
        XCTAssertEqual(String(data: wav.prefix(4), encoding: .ascii), "RIFF")
    }

    func testGermanParityParadigmTreeReconciliationAndSemanticFeedback() throws {
        let bridge = try MorphEngineBridge(packsDir: packsDirectoryURL().path)
        // 1. German verb paradigm (gehen -> principal parts + 6 persons)
        let verbResp = try bridge.analyze(surface: "gingen", languageHint: .de, maxParses: 5)
        let gehenParse = try XCTUnwrap(verbResp.parses.first(where: { $0.lemma == "gehen" }))
        let verbParadigm = try XCTUnwrap(try bridge.sarf(of: gehenParse))
        XCTAssertFalse(verbParadigm.facts.isEmpty, "Expected principal parts for German verb gehen")
        XCTAssertGreaterThanOrEqual(verbParadigm.persons.count, 4, "Expected person conjugation rows for gehen")

        // 2. German noun paradigm (Häuser -> gender + declension forms)
        let nounResp = try bridge.analyze(surface: "Häuser", languageHint: .de, maxParses: 5)
        let hausParse = try XCTUnwrap(nounResp.parses.first(where: { $0.lemma == "Haus" }))
        let nounParadigm = try XCTUnwrap(try bridge.sarf(of: hausParse))
        XCTAssertFalse(nounParadigm.forms.isEmpty, "Expected declension forms for German noun Haus")

        // 3. German tree-guided reconciliation & semantic homograph feedback
        let sent = try bridge.analyzeSentence(text: "Der Mann sieht den Hund", languageHint: .de, maxParsesPerToken: 5)
        let arcs = DependencyArcs.build(tokens: sent.tokens, sentences: sent.sentences)
        let reconciled = ArabicNeuroSymbolicPipeline.reconcileGermanParsesWithTree(tokens: sent.tokens, arcs: arcs)
        XCTAssertEqual(reconciled.count, sent.tokens.count)

        let (updatedTok, matchedIdx) = ArabicNeuroSymbolicPipeline.applyRecommendedReading(
            reading: "Mann",
            to: reconciled[1]
        )
        XCTAssertNotNil(matchedIdx, "Expected Latin/German semantic reading promotion to match 'Mann'")
        XCTAssertEqual(updatedTok.surface, reconciled[1].surface)
    }

    func testTashkeelKitabSettingsPersistence() {
        let suite = "org.poppy.tests.\(UUID().uuidString)"
        let defaults = UserDefaults(suiteName: suite)!
        defaults.removePersistentDomain(forName: suite)
        defer { defaults.removePersistentDomain(forName: suite) }

        let settings = PoppySettings(defaults: defaults)
        XCTAssertEqual(settings.arabicFontChoice, .amiri)
        settings.arabicFontChoice = .tashkeelKitab
        settings.tashkeelMode = .internalOnly
        settings.tashkeelPalette = .emerald

        let reloaded = PoppySettings(defaults: defaults)
        XCTAssertEqual(reloaded.arabicFontChoice, .tashkeelKitab)
        XCTAssertEqual(reloaded.tashkeelMode, .internalOnly)
        XCTAssertEqual(reloaded.tashkeelPalette, .emerald)
    }
}
