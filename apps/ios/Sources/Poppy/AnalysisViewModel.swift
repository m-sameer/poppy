import Foundation
import SwiftUI
import WidgetKit
import PoppyCore
import PoppyBridge

/// Observable state driving the reading screen (`SPEC.md §8.3`). Contains **no** morphological logic —
/// it only shells out to the UniFFI bridge and maps typed `MorphError` variants to readable text.
public final class AnalysisViewModel: ObservableObject {
    public enum Status: Equatable {
        case idle
        case loading(surface: String)
        case loaded(Reading)
        case error(title: String, detail: String)
    }

    @Published public var status: Status = .idle
    @Published public var tab: ReadingTab = .word
    @Published public var showSources = false
    @Published public var openArticle: String?

    /// Holds the coordinator (not a captured bridge) so the view model always uses the engine the
    /// coordinator currently has open — the engine may be re-opened from the Languages tab.
    private let coordinator: AppCoordinator
    private let queue = DispatchQueue(label: "org.poppy.ios.analysis", qos: .userInitiated)
    /// Changes with every lookup, so a slow one never replaces a later one.
    private var lookupID = UUID()
    /// Shared recent-lookups history (app-group suite; also read by the
    /// Share extension and Today widget).
    private let recentLookups = RecentLookupStore()

    init(coordinator: AppCoordinator) {
        self.coordinator = coordinator
    }

    public func lookUp(_ text: String, languageHint: Language?) {
        guard let bridge = coordinator.engineBridge else {
            status = .error(title: "No languages installed", detail: "Choose Languages to add one.")
            return
        }
        let lookup = UUID()
        lookupID = lookup
        tab = .word
        showSources = false
        openArticle = nil
        status = .loading(surface: text)
        queue.async {
            let result = Result { try Reading.lookUp(text, in: bridge, languageHint: languageHint) }
            Task { @MainActor [weak self] in
                guard let self, self.lookupID == lookup else { return }
                switch result {
                case .success(let reading): self.present(reading)
                case .failure(let error):
                    self.status = .error(title: "The lookup failed", detail: Self.describe(error))
                }
            }
        }
    }

    public func classicalArticles(root: String) throws -> [ClassicalArticle] {
        try coordinator.engineBridge?.classicalArticles(root: root) ?? []
    }

    public func sarf(of parse: CandidateParse) throws -> Sarf? {
        try coordinator.engineBridge?.sarf(of: parse)
    }

    public func selectParse(_ index: Int) {
        guard case .loaded(var reading) = status else { return }
        reading.selectedParseIndex = index
        status = .loaded(reading)
    }

    public func selectToken(_ index: Int) {
        guard case .loaded(var reading) = status else { return }
        reading.selectToken(index)
        status = .loaded(reading)
    }

    private func present(_ reading: Reading) {
        status = .loaded(reading)
        if let top = reading.active {
            recentLookups.record(
                surface: reading.response.querySurface,
                language: top.language,
                lemma: top.lemma
            )
            // Keep the Today widget's recent-lookups timeline fresh.
            WidgetCenter.shared.reloadAllTimelines()
        }
    }

    /// Maps a typed `MorphError` (or any thrown error) to a user-readable string.
    public static func describe(_ error: Error) -> String {
        if let morphError = error as? MorphError {
            switch morphError {
            case let .PackNotFound(path):
                return "Pack directory not found: \(path)"
            case let .InvalidPack(lang, reason):
                return "Invalid pack (\(lang)): \(reason)"
            case let .SchemaMismatch(expected, found):
                return "Incompatible pack schema: expected \(expected), found \(found)"
            case let .DictionaryFormat(file, reason):
                return "Can’t read dictionary \(file): \(reason)"
            case .Cancelled:
                return "Cancelled"
            case let .Internal(detail):
                return "Internal engine error: \(detail)"
            }
        }
        // Any unexpected (non-engine) error should still surface — never swallowed.
        return error.localizedDescription
    }
}
