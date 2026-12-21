import XCTest
@testable import PoppyCore
import PoppyBridge

/// Pure-logic unit tests for the ported `PoppyCore` layer. They run on the macOS host and exercise
/// **no** morphological analysis — only the rendering/BiDi/chip-layout rules. They import the
/// `PoppyBridge` value types (`Morpheme`, `MorphemeType`) needed to construct inputs for
/// `MorphemeChipLayout`, but never touch the native engine.
final class PoppyCoreTests: XCTestCase {

    // MARK: - Line-height hard mapping (AGENTS.md §6.2)

    func testLineHeightUrduIs16() {
        XCTAssertEqual(BiDiFormatting.lineHeightMultiplier(for: .ur), 1.6)
    }

    func testLineHeightArabicFaSdHiBnPaIs135() {
        for lang in [Language.ar, .fa, .sd, .hi, .bn, .pa] {
            XCTAssertEqual(BiDiFormatting.lineHeightMultiplier(for: lang), 1.35, "line-height for \(lang)")
        }
    }

    func testLineHeightRestIs115() {
        for lang in [Language.de, .en, .he, .tr, .az] {
            XCTAssertEqual(BiDiFormatting.lineHeightMultiplier(for: lang), 1.15, "line-height for \(lang)")
        }
    }

    // MARK: - BiDi layout direction (SPEC.md §8.3)

    func testRTLLanguages() {
        for lang in [Language.ar, .fa, .ur, .he, .sd] {
            XCTAssertEqual(BiDiFormatting.layoutDirection(for: lang), .rightToLeft, "\(lang) must be RTL")
            XCTAssertTrue(BiDiFormatting.isRTL(lang), "\(lang) isRTL must be true")
        }
    }

    func testLTRLanguages() {
        for lang in [Language.de, .en, .hi, .bn, .tr, .az] {
            XCTAssertEqual(BiDiFormatting.layoutDirection(for: lang), .leftToRight, "\(lang) must be LTR")
            XCTAssertFalse(BiDiFormatting.isRTL(lang), "\(lang) isRTL must be false")
        }
    }

    func testPunjabiSurfaceAware() {
        // Gurmukhi surface (LTR / Latin-ish).
        XCTAssertFalse(BiDiFormatting.isRTL(.pa, surface: "ਰੰਗ"))
        // Perso-Arabic (Naskh) surface (RTL).
        XCTAssertTrue(BiDiFormatting.isRTL(.pa, surface: "رنگ"))
    }

    func testContainsPersoArabic() {
        XCTAssertTrue(BiDiFormatting.containsPersoArabic("کتاب"))
        XCTAssertTrue(BiDiFormatting.containsPersoArabic("رنگ"))
        XCTAssertFalse(BiDiFormatting.containsPersoArabic("Arbeit"))
        XCTAssertFalse(BiDiFormatting.containsPersoArabic(nil))
        XCTAssertFalse(BiDiFormatting.containsPersoArabic(""))
    }

    // MARK: - FSI/PDI isolation

    func testIsolateWrapsWithFSIAndPDI() {
        let isolated = BiDiFormatting.isolate("Arbeit")
        XCTAssertEqual(isolated, "\u{2068}Arbeit\u{2069}")
        XCTAssertTrue(isolated.hasPrefix("\u{2068}"))
        XCTAssertTrue(isolated.hasSuffix("\u{2069}"))
    }

    func testAllChipSurfacesCarryIsolation() {
        let morphemes = [
            Morpheme(morphemeType: .proclitic, surface: "و", citation: nil, gloss: "and", span: nil, isNonConcatenative: false, features: []),
            Morpheme(morphemeType: .root, surface: "ك-ت-ب", citation: nil, gloss: "book", span: nil, isNonConcatenative: true, features: []),
            Morpheme(morphemeType: .linkingElement, surface: "s", citation: nil, gloss: "", span: nil, isNonConcatenative: false, features: []),
            Morpheme(morphemeType: .zeroMorpheme, surface: "", citation: nil, gloss: "", span: nil, isNonConcatenative: false, features: []),
        ]
        for m in morphemes {
            let formatted = MorphemeChipLayout.formattedSurface(for: m)
            XCTAssertTrue(formatted.contains("\u{2068}"), "surface \(m.surface) missing FSI")
            XCTAssertTrue(formatted.contains("\u{2069}"), "surface \(m.surface) missing PDI")
        }
    }

    // MARK: - Slot grouping (non-concatenative Root + Pattern stacking)

    func testLTRCompoundHasOneSlotPerMorpheme() {
        // Arbeit | -s- | vertrag | -s- | recht : no Root+Pattern adjacency.
        let morphemes = [
            Morpheme(morphemeType: .stem, surface: "Arbeit", citation: nil, gloss: "work", span: nil, isNonConcatenative: false, features: []),
            Morpheme(morphemeType: .linkingElement, surface: "s", citation: nil, gloss: "", span: nil, isNonConcatenative: false, features: []),
            Morpheme(morphemeType: .stem, surface: "vertrag", citation: nil, gloss: "contract", span: nil, isNonConcatenative: false, features: []),
            Morpheme(morphemeType: .linkingElement, surface: "s", citation: nil, gloss: "", span: nil, isNonConcatenative: false, features: []),
            Morpheme(morphemeType: .stem, surface: "recht", citation: nil, gloss: "law", span: nil, isNonConcatenative: false, features: []),
        ]
        let slots = MorphemeChipLayout.buildSlots(from: morphemes)
        XCTAssertEqual(slots.count, morphemes.count)
    }

    func testArabicRootPatternCollapsesToOneSlot() {
        // Proclitic(و) | Proclitic(ب) | Stacked(Root+Pattern) | Enclitic(هم)
        let morphemes = [
            Morpheme(morphemeType: .proclitic, surface: "و", citation: nil, gloss: "and", span: nil, isNonConcatenative: false, features: []),
            Morpheme(morphemeType: .proclitic, surface: "ب", citation: nil, gloss: "with", span: nil, isNonConcatenative: false, features: []),
            Morpheme(morphemeType: .root, surface: "ك-ت-ب", citation: nil, gloss: "book", span: nil, isNonConcatenative: true, features: []),
            Morpheme(morphemeType: .pattern, surface: "فِعَال", citation: nil, gloss: "form", span: nil, isNonConcatenative: true, features: []),
            Morpheme(morphemeType: .enclitic, surface: "هم", citation: nil, gloss: "them", span: nil, isNonConcatenative: false, features: []),
        ]
        let slots = MorphemeChipLayout.buildSlots(from: morphemes)
        XCTAssertEqual(slots.count, morphemes.count - 1, "Root+Pattern should collapse to one stacked slot")
        guard case .single(let first) = slots.first, first.morphemeType == .proclitic else {
            return XCTFail("first slot must be the proclitic")
        }
        guard case .single(let last) = slots.last, last.morphemeType == .enclitic else {
            return XCTFail("last slot must be the enclitic")
        }
        XCTAssertTrue(slots.contains {
            if case .stackedRootPattern(let r, let p) = $0 {
                return r.surface == "ك-ت-ب" && p.surface == "فِعَال"
            }
            return false
        })
    }

    func testPatternBeforeRootReordersToRootPattern() {
        let morphemes = [
            Morpheme(morphemeType: .pattern, surface: "فِعَال", citation: nil, gloss: "form", span: nil, isNonConcatenative: true, features: []),
            Morpheme(morphemeType: .root, surface: "ك-ت-ب", citation: nil, gloss: "book", span: nil, isNonConcatenative: true, features: []),
        ]
        let slots = MorphemeChipLayout.buildSlots(from: morphemes)
        XCTAssertEqual(slots.count, 1)
        guard case .stackedRootPattern(let root, let pattern) = slots.first else {
            return XCTFail("expected stacked Root+Pattern slot")
        }
        XCTAssertEqual(root.surface, "ك-ت-ب")
        XCTAssertEqual(pattern.surface, "فِعَال")
    }

    // MARK: - Color palette roles

    func testPaletteRoles() {
        XCTAssertEqual(MorphemeChipPalette.palette(for: .root).roleLabel, "ROOT")
        XCTAssertEqual(MorphemeChipPalette.palette(for: .pattern).roleLabel, "PAT")
        XCTAssertEqual(MorphemeChipPalette.palette(for: .proclitic).roleLabel, "PROCL")
        XCTAssertEqual(MorphemeChipPalette.palette(for: .linkingElement).roleLabel, "LNK")
    }

    // MARK: - Language names / badges

    func testLanguageBadgesAndNames() {
        XCTAssertEqual(BiDiFormatting.languageBadgeCode(.ar), "AR")
        XCTAssertEqual(BiDiFormatting.languageBadgeCode(.ur), "UR")
        XCTAssertEqual(BiDiFormatting.languageBadgeCode(.sd), "SD")
        XCTAssertEqual(BiDiFormatting.languageDisplayName(.de), "German")
        XCTAssertEqual(BiDiFormatting.languageDisplayName(.ar), "Arabic")
        XCTAssertEqual(BiDiFormatting.languageDisplayName(.sd), "Sindhi")
    }

    // MARK: - Pack validation

    func testValidManifestSchema110() throws {
        let json = """
        {"lang":"ar","pack_version":"0.2.0","schema_version":"1.1.0","built_at":"2026-01-01T00:00:00Z","total_bytes":1234,"licenses_summary":"MIT"}
        """.data(using: .utf8)!
        let manifest = try PackValidator.validateManifestJSON(json)
        XCTAssertEqual(manifest.lang, "ar")
        XCTAssertEqual(manifest.schemaVersion, "1.1.0")
    }

    func testValidManifestSchema100() throws {
        let json = """
        {"lang":"de","schema_version":"1.0.0"}
        """.data(using: .utf8)!
        let manifest = try PackValidator.validateManifestJSON(json)
        XCTAssertEqual(manifest.schemaVersion, "1.0.0")
    }

    func testUnsupportedSchemaVersionThrows() {
        let json = "{\"lang\":\"ar\",\"schema_version\":\"9.9.9\"}".data(using: .utf8)!
        XCTAssertThrowsError(try PackValidator.validateManifestJSON(json)) { error in
            guard case PackValidationError.unsupportedSchemaVersion = error else {
                return XCTFail("Expected unsupportedSchemaVersion, got \(error)")
            }
        }
    }

    func testInvalidManifestJSONThrows() {
        let json = "not json".data(using: .utf8)!
        XCTAssertThrowsError(try PackValidator.validateManifestJSON(json)) { error in
            guard case PackValidationError.invalidManifestJSON = error else {
                return XCTFail("Expected invalidManifestJSON, got \(error)")
            }
        }
    }

    func testPackDirectoryNameSanitization() {
        XCTAssertEqual(PackValidator.packDirectoryName(for: "ar"), "ar.pack")
        XCTAssertEqual(PackValidator.packDirectoryName(for: "EN"), "en.pack")
        XCTAssertEqual(PackValidator.packDirectoryName(for: "de"), "de.pack")
        XCTAssertEqual(PackValidator.packDirectoryName(for: "!!"), "unknown.pack")
    }

    // MARK: - Recent lookups store (app-group shared history)

    private func isolatedRecentStore() -> RecentLookupStore {
        let suite = "org.poppy.tests.\(UUID().uuidString)"
        UserDefaults(suiteName: suite)?.removePersistentDomain(forName: suite)
        return RecentLookupStore(suiteName: suite)
    }

    func testRecentLookupsMostRecentFirstAndDedupes() {
        let store = isolatedRecentStore()
        let t0 = Date(timeIntervalSince1970: 1_700_000_000)
        store.record(surface: "Arbeit", language: .de, lemma: "Arbeit", timestamp: t0)
        store.record(surface: "وبكتابهم", language: .ar, lemma: "كاتب", timestamp: t0.addingTimeInterval(10))
        // Same surface+language (different case/whitespace) moves to front, no duplicate.
        store.record(surface: "  arbeit ", language: .de, lemma: "Arbeit-neu", timestamp: t0.addingTimeInterval(20))

        let recent = store.recent()
        XCTAssertEqual(recent.count, 2)
        XCTAssertEqual(recent.first?.surface, "arbeit", "latest trimmed surface form wins on dedupe")
        XCTAssertEqual(recent.first?.lemma, "Arbeit-neu")
        XCTAssertEqual(recent.first?.languageCode, "de")
        XCTAssertEqual(recent.last?.languageCode, "ar")
    }

    func testRecentLookupsCapAndPersistenceAndClear() {
        let suite = "org.poppy.tests.\(UUID().uuidString)"
        UserDefaults(suiteName: suite)?.removePersistentDomain(forName: suite)
        let store = RecentLookupStore(suiteName: suite)
        for i in 0..<25 {
            store.record(surface: "word\(i)", language: .en, lemma: "lemma\(i)")
        }
        XCTAssertEqual(store.recent().count, RecentLookupStore.maxEntries)
        XCTAssertEqual(store.recent().first?.surface, "word24")

        // A fresh store over the same suite sees the persisted history.
        let reopened = RecentLookupStore(suiteName: suite)
        XCTAssertEqual(reopened.recent().count, RecentLookupStore.maxEntries)

        reopened.clear()
        XCTAssertTrue(reopened.recent().isEmpty)
    }

    func testRecentLookupsIgnoreBlankAndTolerateCorruptData() {
        let suite = "org.poppy.tests.\(UUID().uuidString)"
        let defaults = UserDefaults(suiteName: suite)!
        defaults.removePersistentDomain(forName: suite)
        let store = RecentLookupStore(suiteName: suite)

        store.record(surface: "   ", language: .de, lemma: "x")
        XCTAssertTrue(store.recent().isEmpty)

        defaults.set(Data([0x00, 0xFF, 0x42]), forKey: RecentLookupStore.storageKey)
        XCTAssertTrue(store.recent().isEmpty, "corrupt data must decode as empty history, not crash")
    }
}
