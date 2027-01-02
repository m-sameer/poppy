import Foundation
import PoppyBridge
import PoppyMacOSCore
import XCTest

final class DictionarySectionTests: XCTestCase {
    private func sampleParse(lemma: String, lang: Language = .ar) -> CandidateParse {
        CandidateParse(
            rank: 1,
            language: lang,
            score: 1.0,
            lemma: lemma,
            lemmaUnvocalized: lemma,
            pos: .noun,
            gloss: "book",
            root: nil,
            pattern: nil,
            morphemes: [],
            unimorphTags: [],
            notes: nil,
            etymology: nil,
            literaryExamples: [],
            evidence: .attested,
            sources: [],
            vocalized: lemma,
            translit: nil,
            entryId: nil
        )
    }

    private func sampleResult(title: String, headword: String) -> DictionaryResult {
        DictionaryResult(
            dictionary: DictionaryInfo(
                id: title.lowercased(),
                meta: DictionaryMeta(
                    title: title,
                    language: .ar,
                    edition: "1.0",
                    author: nil,
                    license: "CC0",
                    url: nil,
                    format: "test"
                ),
                entryCount: 1,
                sizeBytes: 100,
                enabled: true
            ),
            preview: "book",
            entries: [
                DictionaryEntry(
                    headword: headword,
                    wordClass: "n",
                    sourceId: nil,
                    blocks: [DictBlock(kind: .sense, number: "1", runs: [DictRun(text: "book", style: .plain, studied: false)])]
                ),
            ]
        )
    }

    func testStudiedRunsAreIsolated() {
        let studied = DictRun(text: "ذَالٌ", style: .plain, studied: true)
        let isolated = DictionarySection.isolatedRunText(studied)
        XCTAssertTrue(isolated.hasPrefix("\u{2068}"))
        XCTAssertTrue(isolated.hasSuffix("\u{2069}"))

        let plain = DictRun(text: "book", style: .plain, studied: false)
        XCTAssertEqual(DictionarySection.isolatedRunText(plain), "book")
    }

    private func run(_ text: String, studied: Bool = false) -> DictRun {
        DictRun(text: text, style: .plain, studied: studied)
    }

    func testArabicInsideEnglishIsCutOutAndIsolated() {
        let found = DictionaryText.pieces([run("the word كِتَابٌ كَبِيرٌ, a book")])
        XCTAssertEqual(found.map(\.text), ["the word ", "\u{2068}كِتَابٌ كَبِيرٌ\u{2069}", ", a book"])
        XCTAssertEqual(found.map(\.arabic), [false, true, false])
    }

    func testArabicParagraphIsOneRightToLeftUnit() {
        let text = "الحقّة: [في الانكليزية] camel وهي الناقة (١)."
        XCTAssertTrue(DictionaryText.isArabic([run(text)]))
        XCTAssertFalse(DictionaryText.isArabic([run("Asked pardon, غَفَرَ")]))
        let joined = DictionaryText.pieces([run(text)]).map(\.text).joined()
        XCTAssertEqual(joined, "\u{2068}\u{200F}\(text)\u{2069}")
    }

    func testLongArticlesOpenWithTheirBeginning() {
        func blocks(_ count: Int) -> [DictBlock] {
            (0..<count).map { _ in DictBlock(kind: .sense, number: nil, runs: [run(String(repeating: "ك", count: 500))]) }
        }
        XCTAssertEqual(DictionarySection.openingBlocks(blocks(40)), 6)
        XCTAssertEqual(DictionarySection.openingBlocks(blocks(8)), 8)
        XCTAssertEqual(DictionarySection.openingBlocks([]), 0)
    }

    @MainActor
    func testHidingAllOfOneLanguageLeavesTheOthers() {
        let store = SelectionStore(items: [info("lisan", .ar), info("taj", .ar), info("freedict", .de)])
        let model = DictionariesModel(store: store, catalogue: [])
        var changes = 0
        model.onSelectionChange = { changes += 1 }
        model.setAll(.ar, on: false)
        XCTAssertEqual(model.installed.filter(\.enabled).map(\.id), ["freedict"])
        model.toggleEnabled(model.installed[1], on: true)
        XCTAssertEqual(model.installed.filter(\.enabled).map(\.id), ["taj", "freedict"])
        XCTAssertEqual(changes, 2)
    }

    private func info(_ id: String, _ language: Language) -> DictionaryInfo {
        let meta = DictionaryMeta(title: id, language: language, edition: nil, author: nil, license: nil, url: nil, format: "test")
        return DictionaryInfo(id: id, meta: meta, entryCount: 1, sizeBytes: 1, enabled: true)
    }

    @MainActor
    func testLateAnswerForAnEarlierWordIsDroppedAndChangingReadingLooksUpAgain() async throws {
        let vm = PopupViewModel()
        let p1 = sampleParse(lemma: "كتاب")
        let p2 = sampleParse(lemma: "كتب")
        let resp = AnalysisResponse(
            querySurface: "كتب",
            normalizedSurface: "كتب",
            detectedScript: .arabic,
            languageCandidates: [],
            parses: [p1, p2],
            elapsedUs: 100
        )

        var lookupCount = 0
        vm.lookUpDictionaries = { parse, _ in
            lookupCount += 1
            if parse.lemma == "كتاب" {
                try await Task.sleep(nanoseconds: 120_000_000)
                return [self.sampleResult(title: "SlowOld", headword: "كتاب")]
            }
            return [self.sampleResult(title: "FastNew", headword: "كتب")]
        }

        vm.status = .loaded(resp)
        vm.selectParse(at: 0) // kicks off slow lookup for كتاب
        vm.selectParse(at: 1) // supersedes with fast lookup for كتب

        try await Task.sleep(nanoseconds: 200_000_000)
        XCTAssertEqual(lookupCount, 2)
        XCTAssertEqual(vm.dictionaryResults.count, 1)
        XCTAssertEqual(vm.dictionaryResults[0].dictionary.meta.title, "FastNew")
    }
}

private final class SelectionStore: DictionaryLibraryStore, @unchecked Sendable {
    private var items: [DictionaryInfo]
    init(items: [DictionaryInfo]) { self.items = items }
    func list() -> [DictionaryInfo] { items }
    func damaged() -> [DamagedDictionary] { [] }
    func setEnabled(id: String, on: Bool) throws {
        items = items.map { item in
            var item = item
            if item.id == id { item.enabled = on }
            return item
        }
    }

    func setOrder(ids: [String]) throws {}
    func remove(id: String) throws {}
    func inspect(path: URL) throws -> DictPreview { throw CancellationError() }
    func importFile(path: URL, language: Language?, onProgress: @escaping @Sendable (UInt64) -> Bool) throws -> DictionaryInfo {
        throw CancellationError()
    }

    func importCatalogueItem(itemId: String, downloadedDir: URL, onProgress: @escaping @Sendable (UInt64) -> Bool) throws -> DictionaryInfo {
        throw CancellationError()
    }
}
