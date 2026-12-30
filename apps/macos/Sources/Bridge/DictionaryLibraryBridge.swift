import Foundation

/// Thin Swift wrapper over the Rust `DictionaryLibrary` UniFFI object.
/// Stores `.poppydict` SQLite files in `~/Library/Application Support/Poppy/Dictionaries/`.
public final class DictionaryLibraryBridge: @unchecked Sendable {
    public static let defaultDirectory: URL = {
        let base = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask).first
            ?? URL(fileURLWithPath: NSTemporaryDirectory())
        return base.appendingPathComponent("Poppy/Dictionaries", isDirectory: true)
    }()

    private let inner: DictionaryLibrary

    public init(directory: URL = DictionaryLibraryBridge.defaultDirectory) throws {
        try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
        self.inner = try DictionaryLibrary.open(dir: directory.path)
    }

    public func list() -> [DictionaryInfo] {
        inner.list()
    }

    public func damaged() -> [DamagedDictionary] {
        inner.damaged()
    }

    public func setEnabled(id: String, on: Bool) throws {
        try inner.setEnabled(id: id, on: on)
    }

    public func setOrder(ids: [String]) throws {
        try inner.setOrder(ids: ids)
    }

    public func remove(id: String) throws {
        try inner.remove(id: id)
    }

    public func inspect(path: URL) throws -> DictPreview {
        try inner.inspect(path: path.path)
    }

    public func importFile(
        path: URL,
        language: Language?,
        onProgress: @escaping @Sendable (UInt64) -> Bool
    ) throws -> DictionaryInfo {
        let cb = ClosureProgress(handler: onProgress)
        return try inner.importFile(path: path.path, language: language, progress: cb)
    }

    public func importCatalogueItem(
        itemId: String,
        downloadedDir: URL,
        onProgress: @escaping @Sendable (UInt64) -> Bool
    ) throws -> DictionaryInfo {
        let cb = ClosureProgress(handler: onProgress)
        return try inner.importCatalogueItem(itemId: itemId, downloadedDir: downloadedDir.path, progress: cb)
    }

    public func lookup(parse: CandidateParse, surface: String) throws -> [DictionaryResult] {
        try inner.lookup(parse: parse, surface: surface)
    }

    public static func catalogue() throws -> [CatalogueItem] {
        try dictionaryCatalogue()
    }

    public static func citation(info: DictionaryInfo, entry: DictionaryEntry, accessed: String? = nil) -> String {
        let dateStr: String
        if let accessed {
            dateStr = accessed
        } else {
            let fmt = DateFormatter()
            fmt.dateFormat = "yyyy-MM-dd"
            fmt.locale = Locale(identifier: "en_US_POSIX")
            dateStr = fmt.string(from: Date())
        }
        return dictionaryCitation(info: info, entry: entry, accessed: dateStr)
    }
}

private final class ClosureProgress: ImportProgress, @unchecked Sendable {
    let handler: @Sendable (UInt64) -> Bool
    init(handler: @escaping @Sendable (UInt64) -> Bool) {
        self.handler = handler
    }
    func update(entriesDone: UInt64) -> Bool {
        handler(entriesDone)
    }
}
