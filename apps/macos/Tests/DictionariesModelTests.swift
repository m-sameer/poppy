import Foundation
import PoppyBridge
import PoppyMacOSCore
import XCTest

private final class FakeDictionaryStore: DictionaryLibraryStore, @unchecked Sendable {
    var items: [DictionaryInfo] = []
    var inspectPreview: DictPreview = DictPreview(format: .yomitan, title: "NoLang", language: nil, license: nil)
    var importedLanguages: [Language?] = []

    func list() -> [DictionaryInfo] { items }
    func damaged() -> [DamagedDictionary] { [] }
    func setEnabled(id: String, on: Bool) throws {
        if let idx = items.firstIndex(where: { $0.id == id }) {
            items[idx].enabled = on
        }
    }
    func setOrder(ids: [String]) throws {
        items.sort { (ids.firstIndex(of: $0.id) ?? 99) < (ids.firstIndex(of: $1.id) ?? 99) }
    }
    func remove(id: String) throws { items.removeAll { $0.id == id } }
    func inspect(path: URL) throws -> DictPreview { inspectPreview }
    func importFile(path: URL, language: Language?, onProgress: @escaping @Sendable (UInt64) -> Bool) throws -> DictionaryInfo {
        importedLanguages.append(language)
        let info = DictionaryInfo(
            id: "imported-ar",
            meta: DictionaryMeta(title: inspectPreview.title, language: language ?? .ar, edition: nil, author: nil, license: nil, url: nil, format: "yomitan"),
            entryCount: 10,
            sizeBytes: 1024,
            enabled: true
        )
        items.append(info)
        return info
    }
    func importCatalogueItem(itemId: String, downloadedDir: URL, onProgress: @escaping @Sendable (UInt64) -> Bool) throws -> DictionaryInfo {
        let info = DictionaryInfo(
            id: itemId,
            meta: DictionaryMeta(title: "CatDict", language: .ar, edition: nil, author: nil, license: "CC BY-SA", url: nil, format: "tei"),
            entryCount: 5,
            sizeBytes: 2048,
            enabled: true
        )
        items.append(info)
        return info
    }
}

private final class FakeDownloader: DictionaryDownloading, @unchecked Sendable {
    var shouldFail = false
    func download(_ item: CatalogueItem, progress: @escaping @Sendable (Double) -> Void) async throws -> URL {
        if shouldFail {
            throw NSError(domain: "Test", code: 500, userInfo: [NSLocalizedDescriptionKey: "Network error"])
        }
        let dir = FileManager.default.temporaryDirectory.appendingPathComponent("poppy-fake-dl-\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        progress(1.0)
        return dir
    }
}

final class DictionariesModelTests: XCTestCase {
    @MainActor
    func testUnknownLanguageAsksBeforeImportingAndInstalledNotOfferedAgain() async throws {
        let store = FakeDictionaryStore()
        let dl = FakeDownloader()
        let catItem = CatalogueItem(
            id: "lane-ar",
            meta: DictionaryMeta(title: "Lane", language: .ar, edition: "1863", author: nil, license: "CC BY-SA", url: nil, format: "tei"),
            summary: "Classical",
            files: [CatalogueFile(url: "https://example.org/a.xml", sha512: String(repeating: "a", count: 128), sizeBytes: 10)]
        )
        let model = DictionariesModel(store: store, downloader: dl, catalogue: [catItem])

        // 1. Unknown language asks before importing
        model.beginImport(url: URL(fileURLWithPath: "/tmp/unknown.zip"))
        XCTAssertNotNil(model.pendingLanguagePrompt)
        XCTAssertTrue(store.importedLanguages.isEmpty)

        model.confirmPendingImport(language: .ar)
        try await Task.sleep(nanoseconds: 100_000_000)
        XCTAssertEqual(store.importedLanguages, [.ar])

        // 2. Failed download keeps list and names the dictionary
        dl.shouldFail = true
        model.downloadAndImport(catItem)
        try await Task.sleep(nanoseconds: 100_000_000)
        XCTAssertTrue(model.errorMessage?.contains("Lane") == true)
        XCTAssertEqual(model.installed.count, 1)

        // 3. Successful download installs item and removes it from availableCatalogue
        dl.shouldFail = false
        model.downloadAndImport(catItem)
        try await Task.sleep(nanoseconds: 100_000_000)
        XCTAssertTrue(model.availableCatalogue.isEmpty)
    }
}
