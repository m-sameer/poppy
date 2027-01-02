import Foundation
@preconcurrency import PoppyBridge

/// Protocol abstraction for `DictionaryLibraryBridge` so `DictionariesModel` is fully unit-testable.
public protocol DictionaryLibraryStore: Sendable {
    func list() -> [DictionaryInfo]
    func damaged() -> [DamagedDictionary]
    func setEnabled(id: String, on: Bool) throws
    func setOrder(ids: [String]) throws
    func remove(id: String) throws
    func inspect(path: URL) throws -> DictPreview
    func importFile(path: URL, language: Language?, onProgress: @escaping @Sendable (UInt64) -> Bool) throws -> DictionaryInfo
    func importCatalogueItem(itemId: String, downloadedDir: URL, onProgress: @escaping @Sendable (UInt64) -> Bool) throws -> DictionaryInfo
}

extension DictionaryLibraryBridge: DictionaryLibraryStore {}

public protocol DictionaryDownloading: Sendable {
    func download(_ item: CatalogueItem, progress: @escaping @Sendable (Double) -> Void) async throws -> URL
}

extension DictionaryDownloader: DictionaryDownloading {}

@MainActor
public final class DictionariesModel: ObservableObject {
    @Published public var installed: [DictionaryInfo] = []
    @Published public var damaged: [DamagedDictionary] = []
    @Published public var catalogue: [CatalogueItem] = []
    @Published public var activeTaskTitle: String?
    @Published public var activeProgress: Double = 0
    @Published public var activeEntriesDone: UInt64 = 0
    @Published public var errorMessage: String?
    @Published public var pendingLanguagePrompt: (url: URL, preview: DictPreview)?

    /// Called when other dictionaries are to be shown than before.
    public var onSelectionChange: (() -> Void)?

    private let store: any DictionaryLibraryStore
    private let downloader: any DictionaryDownloading
    private var currentTask: Task<Void, Never>?
    private let cancelledFlag = CancelledBox()

    public init(
        store: any DictionaryLibraryStore,
        downloader: any DictionaryDownloading = DictionaryDownloader.shared,
        catalogue: [CatalogueItem]? = nil
    ) {
        self.store = store
        self.downloader = downloader
        self.catalogue = catalogue ?? ((try? DictionaryLibraryBridge.catalogue()) ?? [])
        refresh()
    }

    public func refresh() {
        installed = store.list()
        damaged = store.damaged()
    }

    /// Catalogue items not yet installed, grouped cleanly for the "Get more" section.
    public var availableCatalogue: [CatalogueItem] {
        let installedIds = Set(installed.map(\.id))
        let installedTitles = Set(installed.map { "\($0.meta.title.lowercased())|\($0.meta.language)" })
        return catalogue.filter { item in
            !installedIds.contains(item.id)
                && !installedTitles.contains("\(item.meta.title.lowercased())|\(item.meta.language)")
        }
    }

    public func toggleEnabled(_ dict: DictionaryInfo, on: Bool) {
        do {
            try store.setEnabled(id: dict.id, on: on)
        } catch {
            errorMessage = "\(dict.meta.title): \(error.localizedDescription)"
        }
        refresh()
        onSelectionChange?()
    }

    /// Shows or hides every installed dictionary of one language.
    public func setAll(_ language: Language, on: Bool) {
        for dict in installed where dict.meta.language == language && dict.enabled != on {
            do {
                try store.setEnabled(id: dict.id, on: on)
            } catch {
                errorMessage = "\(dict.meta.title): \(error.localizedDescription)"
                break
            }
        }
        refresh()
        onSelectionChange?()
    }

    public func move(from source: IndexSet, to destination: Int) {
        var ids = installed.map(\.id)
        ids.move(fromOffsets: source, toOffset: destination)
        do {
            try store.setOrder(ids: ids)
            refresh()
        } catch {
            errorMessage = "Could not reorder dictionaries: \(error.localizedDescription)"
        }
    }

    public func remove(_ dict: DictionaryInfo) {
        do {
            try store.remove(id: dict.id)
            refresh()
        } catch {
            errorMessage = "Could not remove \(dict.meta.title): \(error.localizedDescription)"
        }
    }

    public func cancelCurrent() {
        cancelledFlag.cancel()
        currentTask?.cancel()
        currentTask = nil
        activeTaskTitle = nil
    }

    public func beginImport(url: URL) {
        errorMessage = nil
        do {
            let preview = try store.inspect(path: url)
            if let lang = preview.language {
                runImport(url: url, title: preview.title, language: lang)
            } else {
                pendingLanguagePrompt = (url, preview)
            }
        } catch {
            errorMessage = "\(url.lastPathComponent): \(error.localizedDescription)"
        }
    }

    public func confirmPendingImport(language: Language) {
        guard let pending = pendingLanguagePrompt else { return }
        pendingLanguagePrompt = nil
        runImport(url: pending.url, title: pending.preview.title, language: language)
    }

    private func runImport(url: URL, title: String, language: Language) {
        cancelledFlag.reset()
        activeTaskTitle = "Importing \(title)…"
        activeProgress = 0
        activeEntriesDone = 0
        let storeRef = store
        let flag = cancelledFlag
        let reportEntries: @Sendable (UInt64) -> Void = { [weak self] done in
            Task { @MainActor in
                self?.activeEntriesDone = done
            }
        }

        currentTask = Task { [weak self] in
            let result: Result<DictionaryInfo, Error> = await Task.detached(priority: .userInitiated) {
                Result {
                    try storeRef.importFile(path: url, language: language) { done in
                        reportEntries(done)
                        return !flag.isCancelled
                    }
                }
            }.value
            guard let self else { return }
            self.activeTaskTitle = nil
            switch result {
            case .success:
                self.refresh()
            case .failure(let err):
                if !(err is CancellationError) {
                    self.errorMessage = "\(title): \(err.localizedDescription)"
                }
            }
        }
    }

    public func downloadAndImport(_ item: CatalogueItem) {
        errorMessage = nil
        cancelledFlag.reset()
        activeTaskTitle = "Downloading \(item.meta.title)…"
        activeProgress = 0
        activeEntriesDone = 0
        let storeRef = store
        let dlRef = downloader
        let flag = cancelledFlag
        let reportProgress: @Sendable (Double) -> Void = { [weak self] frac in
            Task { @MainActor in
                self?.activeProgress = frac
            }
        }
        let reportEntries: @Sendable (UInt64) -> Void = { [weak self] done in
            Task { @MainActor in
                self?.activeEntriesDone = done
            }
        }

        currentTask = Task { [weak self] in
            var downloadedDir: URL?
            defer {
                if let dir = downloadedDir {
                    try? FileManager.default.removeItem(at: dir)
                }
            }
            do {
                let dir = try await dlRef.download(item) { frac in
                    reportProgress(frac)
                }
                downloadedDir = dir
                try Task.checkCancellation()
                self?.activeTaskTitle = "Importing \(item.meta.title)…"
                let info = try await Task.detached(priority: .userInitiated) {
                    try storeRef.importCatalogueItem(itemId: item.id, downloadedDir: dir) { done in
                        reportEntries(done)
                        return !flag.isCancelled
                    }
                }.value
                _ = info
                self?.activeTaskTitle = nil
                self?.refresh()
            } catch {
                self?.activeTaskTitle = nil
                if !(error is CancellationError) && !flag.isCancelled {
                    self?.errorMessage = "\(item.meta.title): \(error.localizedDescription)"
                }
            }
        }
    }
}

private final class CancelledBox: @unchecked Sendable {
    private let lock = NSLock()
    private var flag = false
    func reset() { lock.lock(); flag = false; lock.unlock() }
    func cancel() { lock.lock(); flag = true; lock.unlock() }
    var isCancelled: Bool { lock.lock(); defer { lock.unlock() }; return flag }
}
