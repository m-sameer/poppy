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
