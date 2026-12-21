import Foundation
import SwiftUI
import WidgetKit
import PoppyCore
import PoppyBridge

/// Observable state driving the analysis UI (`SPEC.md §8.3`). Contains **no** morphological logic —
/// it only shells out to the UniFFI bridge and maps typed `MorphError` variants to readable text.
public final class AnalysisViewModel: ObservableObject {
    public enum Status: Equatable {
        case idle
        case loading(surface: String)
        case loaded(AnalysisResponse)
        case error(title: String, detail: String)
    }

    @Published public var status: Status = .idle
    @Published public var selectedParseIndex: Int = 0

    /// Holds the coordinator (not a captured bridge) so the view model always uses the engine the
    /// coordinator currently has open — the engine may be re-opened from the Packs tab.
    private let coordinator: AppCoordinator
    private let queue = DispatchQueue(label: "org.poppy.ios.analysis", qos: .userInitiated)
    /// Shared recent-lookups history (app-group suite; also read by the
    /// future Share extension and Today widget).
    private let recentLookups = RecentLookupStore()

    init(coordinator: AppCoordinator) {
        self.coordinator = coordinator
    }

    public func present(_ response: AnalysisResponse) {
        self.selectedParseIndex = 0
        self.status = .loaded(response)
        if let top = response.parses.first {
            recentLookups.record(
                surface: response.querySurface,
                language: top.language,
                lemma: top.lemma
            )
            // Keep the Today widget's recent-lookups timeline fresh.
            WidgetCenter.shared.reloadAllTimelines()
        }
    }

    /// Analyzes `surface` on a background queue and publishes the result on the main actor.
    /// Typed `MorphError` variants are surfaced as readable errors (`AGENTS.md §6.3`).
    public func analyze(surface: String, contextSentence: String? = nil, languageHint: Language? = nil, maxParses: UInt8 = 5) {
        guard let bridge = coordinator.engineBridge else {
            self.status = .error(title: "Packs Not Loaded", detail: "No language packs are loaded. Open a packs folder from the Packs tab.")
            return
        }
        let hint = languageHint
        let context = contextSentence
        let max = maxParses
        self.status = .loading(surface: surface)

        queue.async {
            let result: Result<AnalysisResponse, Error>
            do {
                if let context, !context.isEmpty {
                    result = .success(try bridge.analyzeWithContext(
                        surface: surface,
                        contextSentence: context,
                        cursorUtf16Offset: nil,
                        languageHint: hint,
                        maxParses: max
                    ))
                } else {
                    result = .success(try bridge.analyze(
                        surface: surface,
                        languageHint: hint,
                        maxParses: max
                    ))
                }
            } catch {
                result = .failure(error)
            }

            Task { @MainActor [weak self] in
                switch result {
                case .success(let response):
                    self?.present(response)
                case .failure(let error):
                    self?.status = .error(title: "Analysis Error", detail: Self.describe(error))
                }
            }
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
            case let .Internal(detail):
                return "Internal engine error: \(detail)"
            }
        }
        // Any unexpected (non-engine) error should still surface — never swallowed.
        return error.localizedDescription
    }
}

/// Shared sample queries (one representative per language) plus a few golden-test lemma expectations,
/// surfaced as quick-tap chips so users can explore all 12 scripts without typing.
public enum QuickSamples {
    public struct Sample {
        public let language: Language
        public let surface: String
        public let context: String?
    }

    /// One representative query per supported language, taken from `tests/golden_tests.json`.
    public static let all: [Sample] = [
        Self.sample(.de, "Arbeitsvertragsrecht", "Das Arbeitsvertragsrecht regelt die Beziehungen zwischen Arbeitgeber und Arbeitnehmer."),
        Self.sample(.en, "unbelievably", "The view from the summit was unbelievably clear."),
        Self.sample(.ar, "أفإستسقيناكموها", "أفإستسقيناكموها من قبل؟"),
        Self.sample(.fa, "میروم", "فردا صبح به دانشگاه میروم."),
        Self.sample(.ur, "لڑکوں", "لڑکوں نے کتاب پڑھی۔"),
        Self.sample(.he, "הספר", "הספר נמצא על השולחן."),
        Self.sample(.sd, "ڪتاب", "مان ڪتاب پڙهي رهيو آهيان."),
        Self.sample(.hi, "राम", "राम एक प्रसिद्द पात्र है।"),
        Self.sample(.bn, "মানুষ", "মানুষ বুদ্ধিমান জীব।"),
        Self.sample(.pa, "ਰੰਗ", "ਰੰਗ ਇੱਕ ਵੇਧਨਯੋਗ ਵਸਤੂ ਹੈ।"),
        Self.sample(.tr, "okudum", "Dün bir kitabı okudum."),
        Self.sample(.az, "ev", "Ev büyük."),
    ]

    private static func sample(_ language: Language, _ surface: String, _ context: String?) -> Sample {
        Sample(language: language, surface: surface, context: context)
    }
}
