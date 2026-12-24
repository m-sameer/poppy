import XCTest
@testable import PoppyBridge
@testable import PoppyMacOSCore

/// Mirrors Android's `ReadingStateTest.kt`.
final class ReadingModelTests: XCTestCase {
    private func engine() throws -> MorphEngineBridge {
        let packs = ProcessInfo.processInfo.environment["POPPY_PACKS_DIR"]
            ?? URL(fileURLWithPath: #filePath)
                .deletingLastPathComponent().deletingLastPathComponent()
                .deletingLastPathComponent().deletingLastPathComponent()
                .appendingPathComponent("packs").path
        return try MorphEngineBridge(packsDir: packs)
    }

    private func arc(_ word: Int, _ head: Int) -> DependencyArc {
        DependencyArc(dependentIndex: word, headIndex: head, label: "dep", isRoot: word == head)
    }

    func testOutlinePutsEveryWordUnderItsHeadOnce() {
        let rows = ReadingRules.outline(tokenCount: 4, arcs: [arc(0, 1), arc(1, 2), arc(2, 2), arc(3, 2)])
        XCTAssertEqual(rows.map(\.tokenIndex), [2, 1, 0, 3])
        XCTAssertEqual(rows.map(\.depth), [0, 1, 2, 1])
    }

    func testOutlineKeepsWordsWithoutLinksAndSurvivesLoops() {
        XCTAssertEqual(ReadingRules.outline(tokenCount: 3, arcs: []).map(\.depth), [0, 0, 0])
        let loop = ReadingRules.outline(tokenCount: 2, arcs: [arc(0, 1), arc(1, 0)])
        XCTAssertEqual(Set(loop.map(\.tokenIndex)), [0, 1])
        XCTAssertEqual(loop.count, 2)
    }

    func testArabicRootAndPatternAreOnePartWithTheWrittenLetters() throws {
        let response = try engine().analyze(surface: "وبكتابهم", languageHint: .ar)
        let parse = try XCTUnwrap(response.parses.first)
        let parts = ReadingRules.parts(of: parse, written: response.normalizedSurface)
        XCTAssertEqual(parts.map(\.kind), [.affix, .affix, .core, .affix])
        XCTAssertEqual(parts[2].text, BiDiFormatting.isolate("كتاب"))
    }

    func testOtherReadingsNeverRepeatWhatIsOnScreen() throws {
        let parses = try engine().analyze(surface: "کتابیں", languageHint: .ur).parses
        let lines = ReadingRules.others(in: parses, shown: 0).map {
            [ReadingRules.headword($0.parse), $0.parse.gloss, $0.detail]
        }
        XCTAssertEqual(Set(lines).count, lines.count)
        XCTAssertTrue(ReadingRules.others(in: [], shown: 0).isEmpty)
    }

    func testWordIsShownAsReadInItsSentence() throws {
        let engine = try engine()
        let text = "Die Methode ist neu und die Kunst ist alt."
        let sentence = try engine.analyzeSentence(text: text, languageHint: nil, maxParsesPerToken: 5)
        let model = PopupViewModel()
        model.present(try engine.analyze(surface: "Die"))
        model.attachSentence(sentence, selectedSurface: "Die")
        guard case .loaded(let shown) = model.status else { return XCTFail("expected a reading") }
        XCTAssertEqual(shown.parses.first?.language, .de)
        XCTAssertEqual(shown.parses.first?.pos, .det)
    }

    func testCursorTellsRepeatedWordsApart() throws {
        let sentence = try engine().analyzeSentence(
            text: "Er ist alt und sie ist neu.", languageHint: .de, maxParsesPerToken: 3
        )
        let index = DependencyArcs.tokenIndex(tokens: sentence.tokens, surface: "ist", cursorUtf16Offset: 19)
        XCTAssertEqual(index, 5)
        XCTAssertNil(DependencyArcs.tokenIndex(tokens: sentence.tokens, surface: "fehlt"))
    }
}
