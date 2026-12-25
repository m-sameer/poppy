import XCTest
@testable import PoppyBridge
@testable import PoppyMacOSCore

/// Unit tests for the pure arc builder (`SPEC.md §8.4`).
///
/// Fixtures mirror the Android suite (`apps/android/.../DependencyArcsTest.kt`)
/// 1:1; both encode the engine contract from `crates/morph-core`: `head` is a
/// 0-based index within the token's own sentence, root points at itself.
final class DependencyArcsTests: XCTestCase {

    private func token(index: Int, start: Int, syntax: TokenSyntax? = nil) -> TokenAnalysis {
        TokenAnalysis(
            index: UInt32(index),
            surface: "t\(index)",
            normalizedSurface: "t\(index)",
            span: TextSpan(
                byteStart: UInt32(start),
                byteEnd: UInt32(start + 1),
                utf16Start: UInt32(start),
                utf16End: UInt32(start + 1)
            ),
            detectedScript: .latin,
            parses: [],
            syntax: syntax,
            vocalization: nil
        )
    }

    private func syntax(head: Int, relation: String = "dep") -> TokenSyntax {
        TokenSyntax(head: UInt32(head), relation: relation, pos: .unknown, posScore: 1)
    }

    private func sentence(start: Int, end: Int) -> SentenceSplit {
        SentenceSplit(
            text: "s",
            span: TextSpan(
                byteStart: UInt32(start),
                byteEnd: UInt32(end),
                utf16Start: UInt32(start),
                utf16End: UInt32(end)
            )
        )
    }

    /// Pinned golden case `de-sent-01`: "Ich hatte Gelegenheit eines seiner
    /// Seminare zu besuchen" — 8 tokens, one sentence, heads (0-based,
    /// per-sentence) 1,1,1,1,7,7,7,2. The root (hatte, position 1) points at
    /// itself but carries a non-"root" label in the pinned parse — the UI must
    /// treat it as root structurally.
    func testGoldenSentenceArcs() {
        let heads = [1, 1, 1, 1, 7, 7, 7, 2]
        let relations = ["nsubj", "xcomp", "obj", "conj", "obj", "nsubj", "advmod", "acl"]
        let tokens = (0..<8).map { i in
            self.token(index: i, start: i, syntax: self.syntax(head: heads[i], relation: relations[i]))
        }

        let arcs = DependencyArcs.build(tokens: tokens, sentences: [sentence(start: 0, end: 8)])

        XCTAssertEqual(arcs.count, 8)
        for (i, arc) in arcs.enumerated() {
            XCTAssertEqual(arc.dependentIndex, i)
            XCTAssertEqual(arc.headIndex, heads[i])
            XCTAssertEqual(arc.label, relations[i])
        }
        XCTAssertTrue(arcs[1].isRoot, "root token must flag isRoot despite non-'root' label")
        XCTAssertEqual(arcs[1].headIndex, 1)
        XCTAssertEqual(arcs.filter(\.isRoot).count, 1)
    }

    /// Two sentences: heads in the second sentence are per-sentence positions
    /// and must resolve to global indices 4+head.
    /// "Der Mann ist groß. Die Frau ist klein."
    func testMultiSentenceHeadMapping() {
        // Token starts: sentence 1 at 0,4,8,12 (span [0,18)); sentence 2 at
        // 18,22,26,30 (span [18,36)).
        let starts = [0, 4, 8, 12, 18, 22, 26, 30]
        let tokens = starts.enumerated().map { i, s in
            self.token(index: i, start: s, syntax: self.syntax(head: 1))
        }

        let arcs = DependencyArcs.build(
            tokens: tokens,
            sentences: [sentence(start: 0, end: 18), sentence(start: 18, end: 36)]
        )

        XCTAssertEqual(arcs.count, 8)
        XCTAssertEqual(arcs[0].headIndex, 1)
        XCTAssertEqual(arcs[3].headIndex, 1)
        // Second sentence: sentence position 1 -> global index 5.
        XCTAssertEqual(arcs[4].headIndex, 5)
        XCTAssertEqual(arcs[7].headIndex, 5)
        XCTAssertTrue(arcs[1].isRoot)
        XCTAssertTrue(arcs[5].isRoot)
    }

    /// Single-token sentence: the engine attaches no syntax; no arcs.
    func testCautionSaysLinksAreAutomaticAndFallible() {
        XCTAssertTrue(DependencyArcs.caution.contains("automatic"))
        XCTAssertTrue(DependencyArcs.caution.contains("can be wrong"))
    }

    func testSingleTokenSentenceHasNoArcs() {
        let tokens = [token(index: 0, start: 0)]
        let arcs = DependencyArcs.build(tokens: tokens, sentences: [sentence(start: 0, end: 5)])
        XCTAssertTrue(arcs.isEmpty)
    }

    /// A token without syntax contributes no arc; the rest are intact.
    func testTokenWithoutSyntaxSkipped() {
        // Token 0 is the root (head == itself); token 1 has no syntax.
        let tokens = [token(index: 0, start: 0, syntax: syntax(head: 0)), token(index: 1, start: 4)]
        let arcs = DependencyArcs.build(tokens: tokens, sentences: [sentence(start: 0, end: 8)])
        XCTAssertEqual(arcs.count, 1)
        XCTAssertEqual(arcs[0].dependentIndex, 0)
        XCTAssertEqual(arcs[0].headIndex, 0)
        XCTAssertTrue(arcs[0].isRoot)
    }

    /// Defensive: an out-of-range head is skipped, the rest intact.
    func testOutOfRangeHeadSkipped() {
        let tokens = [
            token(index: 0, start: 0, syntax: syntax(head: 7)),
            token(index: 1, start: 4, syntax: syntax(head: 1, relation: "root")),
        ]
        let arcs = DependencyArcs.build(tokens: tokens, sentences: [sentence(start: 0, end: 8)])
        XCTAssertEqual(arcs.count, 1)
        XCTAssertEqual(arcs[0].dependentIndex, 1)
        XCTAssertTrue(arcs[0].isRoot)
    }

    /// Empty inputs: no arcs, no crash.
    func testEmptyInputs() {
        XCTAssertTrue(DependencyArcs.build(tokens: [], sentences: []).isEmpty)
        XCTAssertTrue(
            DependencyArcs.build(tokens: [token(index: 0, start: 0, syntax: syntax(head: 0))], sentences: [])
                .isEmpty
        )
    }

    func testPreselectedTokenIndexMatchesSurfaceOrNormalized() {
        let tokens = [
            token(index: 0, start: 0).replacingSurfaces(surface: "Der", normalized: "der"),
            token(index: 1, start: 4).replacingSurfaces(surface: "Mann", normalized: "mann"),
            token(index: 2, start: 9).replacingSurfaces(surface: "ist", normalized: "ist"),
        ]
        XCTAssertEqual(DependencyArcs.preselectedTokenIndex(tokens: tokens, surface: "ist"), 2)
        XCTAssertEqual(DependencyArcs.preselectedTokenIndex(tokens: tokens, surface: "der"), 0)
        XCTAssertEqual(DependencyArcs.preselectedTokenIndex(tokens: tokens, surface: "unbekannt"), 0)
        XCTAssertEqual(DependencyArcs.preselectedTokenIndex(tokens: [], surface: "x"), 0)
    }

    func testResponseForTokenSwapsParsesAndKeepsSentenceMetadata() {
        let candidates = [LanguageScore(language: .de, score: 0.9)]
        let tokens = [
            token(index: 0, start: 0).replacingSurfaces(surface: "Der", normalized: "Der"),
            token(index: 1, start: 4).replacingSurfaces(surface: "Mann", normalized: "mann"),
        ]
        let response = SentenceAnalysisResponse(
            text: "Der Mann",
            detectedScript: .latin,
            dominantLanguage: .de,
            languageCandidates: candidates,
            sentences: [sentence(start: 0, end: 8)],
            tokens: tokens,
            elapsedUs: 42
        )

        // The swap keeps the original single-word lookup's latency
        // (`baseElapsedUs`), not the sentence call's — mirrors macOS.
        let swapped = DependencyArcs.responseForToken(sentence: response, token: tokens[1], baseElapsedUs: 7)

        XCTAssertEqual(swapped.querySurface, "Mann")
        XCTAssertEqual(swapped.normalizedSurface, "mann")
        XCTAssertEqual(swapped.parses, tokens[1].parses)
        XCTAssertEqual(swapped.languageCandidates, candidates)
        XCTAssertEqual(swapped.elapsedUs, 7)
    }

    /// `attachSentence` stores the arcs and preselects the looked-up token;
    /// `selectToken` swaps in the token's parses, resets the parse index, and
    /// keeps the original single-word lookup's latency.
    func testAttachSentenceAndSelectToken() {
        // "Der Mann ist": all three tokens depend on "ist" (index 2), which
        // is the root (head == itself).
        let tokens = [
            token(index: 0, start: 0, syntax: syntax(head: 2))
                .replacingSurfaces(surface: "Der", normalized: "der"),
            token(index: 1, start: 4, syntax: syntax(head: 2))
                .replacingSurfaces(surface: "Mann", normalized: "mann"),
            token(index: 2, start: 9, syntax: syntax(head: 2))
                .replacingSurfaces(surface: "ist", normalized: "ist"),
        ]
        let sentences = [sentence(start: 0, end: 12)]
        let sentence = SentenceAnalysisResponse(
            text: "Der Mann ist",
            detectedScript: .latin,
            dominantLanguage: .de,
            languageCandidates: [LanguageScore(language: .de, score: 0.9)],
            sentences: sentences,
            tokens: tokens,
            elapsedUs: 42
        )
        let base = AnalysisResponse(
            querySurface: "ist",
            normalizedSurface: "ist",
            detectedScript: .latin,
            languageCandidates: [LanguageScore(language: .de, score: 0.9)],
            parses: [],
            elapsedUs: 17
        )

        let viewModel = PopupViewModel()
        viewModel.present(base)
        viewModel.attachSentence(sentence, selectedSurface: "ist", forced: true)

        XCTAssertEqual(viewModel.selectedTokenIndex, 2)
        XCTAssertEqual(viewModel.sentenceArcs.count, 3)
        XCTAssertEqual(viewModel.sentenceArcs.filter(\.isRoot).count, 1)
        XCTAssertTrue(viewModel.sentenceArcs[2].isRoot)

        viewModel.selectToken(at: 1)

        guard case .loaded(let swapped) = viewModel.status else {
            return XCTFail("expected loaded status after token swap")
        }
        XCTAssertEqual(swapped.querySurface, "Mann")
        XCTAssertEqual(swapped.normalizedSurface, "mann")
        XCTAssertEqual(swapped.parses, tokens[1].parses)
        XCTAssertEqual(swapped.elapsedUs, 17, "original single-word latency carries over to token swaps")
        XCTAssertEqual(viewModel.selectedTokenIndex, 1)
        XCTAssertEqual(viewModel.selectedParseIndex, 0)
    }
}

private extension TokenAnalysis {
    /// Rebuilds a fixture token with explicit surface strings.
    func replacingSurfaces(surface: String, normalized: String) -> TokenAnalysis {
        TokenAnalysis(
            index: index,
            surface: surface,
            normalizedSurface: normalized,
            span: span,
            detectedScript: detectedScript,
            parses: parses,
            syntax: syntax,
            vocalization: nil
        )
    }
}
