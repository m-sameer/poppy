import Foundation
import PoppyBridge

/// One entry in the recent-lookups history shared between the app,
/// the (future) Share/Action extensions, and the Today widget via the
/// `group.org.poppy.shared` app-group container (`Phase 12`).
public struct RecentLookup: Codable, Equatable, Identifiable {
    public var id: UUID
    public var surface: String
    /// Lowercased language code ("de", "ar", …) — mirrors pack directory names.
    public var languageCode: String
    public var lemma: String
    public var timestamp: Date

    public init(
        id: UUID = UUID(),
        surface: String,
        languageCode: String,
        lemma: String,
        timestamp: Date
    ) {
        self.id = id
        self.surface = surface
        self.languageCode = languageCode
        self.lemma = lemma
        self.timestamp = timestamp
    }
}

/// JSON-backed recent-lookups store persisted in an app-group
/// `UserDefaults` suite so extensions and widgets read the same history
/// the app writes. Pure Foundation logic — unit-testable on the host
/// with an isolated suite name; falls back to `.standard` when the
/// app-group suite is unavailable (e.g. unsigned host tooling).
public struct RecentLookupStore {
    public static let appGroupIdentifier = "group.org.poppy.shared"
    public static let storageKey = "org.poppy.recentLookups"
    public static let maxEntries = 20

    private let defaults: UserDefaults

    public init(suiteName: String = RecentLookupStore.appGroupIdentifier) {
        self.defaults = UserDefaults(suiteName: suiteName) ?? .standard
    }

    /// Records a lookup most-recent-first, de-duplicating by
    /// (trimmed, case-insensitive surface, language): re-analyzing the
    /// same word moves it to the front with the fresh lemma/timestamp.
    /// Blank surfaces are ignored. History is capped at `maxEntries`.
    public func record(surface: String, language: Language, lemma: String, timestamp: Date = Date()) {
        let trimmedSurface = surface.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmedSurface.isEmpty else { return }
        let code = BiDiFormatting.languageBadgeCode(language).lowercased()

        var entries = recent()
        entries.removeAll {
            $0.languageCode == code
                && $0.surface.caseInsensitiveCompare(trimmedSurface) == .orderedSame
        }
        entries.insert(
            RecentLookup(
                surface: trimmedSurface,
                languageCode: code,
                lemma: lemma,
                timestamp: timestamp
            ),
            at: 0
        )
        save(Array(entries.prefix(Self.maxEntries)))
    }

    /// Most-recent-first history. Corrupt/missing data yields an empty
    /// list (never a crash) — the store is a convenience, not integrity-critical.
    public func recent() -> [RecentLookup] {
        guard let data = defaults.data(forKey: Self.storageKey),
              let entries = try? JSONDecoder().decode([RecentLookup].self, from: data)
        else { return [] }
        return entries
    }

    public func clear() {
        defaults.removeObject(forKey: Self.storageKey)
    }

    private func save(_ entries: [RecentLookup]) {
        guard let data = try? JSONEncoder().encode(entries) else { return }
        defaults.set(data, forKey: Self.storageKey)
    }
}
