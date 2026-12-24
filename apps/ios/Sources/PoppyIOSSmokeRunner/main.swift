import Foundation
import PoppyCore
import PoppyBridge

// MARK: - Repository discovery (mirrors apps/macos/Sources/SmokeRunner/main.swift)

func assertCheck(_ condition: @autoclosure () -> Bool, _ message: String) {
    if !condition() {
        fputs("FAIL: \(message)\n", stderr)
        exit(1)
    }
}

/// Walks up 5 path components from this source file to reach the repo root, then returns the given
/// subpath (default `packs`). Works whether the package is built as a SwiftPM product or via
/// `xcodebuild`, because `#filePath` always yields the checked-in source location.
func repoRoot() -> URL {
    let fileURL = URL(fileURLWithPath: #filePath)
    return fileURL
        .deletingLastPathComponent() // PoppyIOSSmokeRunner
        .deletingLastPathComponent() // Sources
        .deletingLastPathComponent() // ios
        .deletingLastPathComponent() // apps
        .deletingLastPathComponent() // repo root
}

let packsDir: String = {
    if CommandLine.arguments.count > 1 {
        return CommandLine.arguments[1]
    }
    return repoRoot().appendingPathComponent("packs").path
}()

/// Loads the first representative case per language from the golden oracle (`tests/golden_tests.json`),
/// so the exact RTL/Perso-Arabic surface bytes and expected lemmas are never hand-retyped here.
func representativeCases() -> [(language: Language, surface: String, context: String?, expectedLemma: String?)] {
    let goldenURL = repoRoot().appendingPathComponent("tests").appendingPathComponent("golden_tests.json")
    let data: Data
    do {
        data = try Data(contentsOf: goldenURL)
    } catch {
        fputs("FAIL: Could not read \(goldenURL.path): \(error)\n", stderr)
        exit(1)
    }
    struct Case: Codable {
        let language: String
        let surface: String
        let context: String?
        let expectedTopKLemmas: [String]?
    }
    struct Wrapper: Codable { let cases: [Case] }
    let wrapper: Wrapper
    do {
        wrapper = try JSONDecoder().decode(Wrapper.self, from: data)
    } catch {
        fputs("FAIL: Could not parse golden oracle: \(error)\n", stderr)
        exit(1)
    }

    var seen = Set<String>()
    var out: [(language: Language, surface: String, context: String?, expectedLemma: String?)] = []
    for c in wrapper.cases {
        guard let lang = LanguageMapper.fromCode(c.language) else { continue }
        if seen.contains(c.language) { continue }
        seen.insert(c.language)
        out.append((lang, c.surface, c.context, c.expectedTopKLemmas?.first))
    }
    return out
}

// MARK: - Smoke test

func runAllTests() throws {
    // 1. Engine loads all 5 packs and every representative query resolves to its oracle lemma.
    let bridge = try MorphEngineBridge(packsDir: packsDir)
    let packs = bridge.loadedPacks()
    let loadedLanguages = Set(packs.map(\.language))
    let expectedLanguages: Set<Language> = [.de, .en, .ar, .fa, .ur]
    assertCheck(loadedLanguages == expectedLanguages,
                "Expected engine to load all 5 packs; loaded \(loadedLanguages.map(LanguageMapper.code).sorted().joined(separator: ", "))")

    let reps = representativeCases()
    let repLangs = Set(reps.map(\.language))
    assertCheck(repLangs == expectedLanguages,
                "Golden oracle must cover all 5 languages; missing \(expectedLanguages.subtracting(repLangs).map(LanguageMapper.code).sorted().joined(separator: ", "))")

    var perLang: [String: (surface: String, context: String?, expectedLemma: String?)] = [:]
    for r in reps {
        perLang[LanguageMapper.code(for: r.language)] = (r.surface, r.context, r.expectedLemma)
    }

    var analyzed = 0
    for code in LanguageMapper.allCodes {
        guard let lang = LanguageMapper.fromCode(code),
              let r = perLang[code] else { continue }
        do {
            let response: AnalysisResponse
            if let ctx = r.context {
                response = try bridge.analyzeWithContext(
                    surface: r.surface,
                    contextSentence: ctx,
                    cursorUtf16Offset: nil,
                    languageHint: lang,
                    maxParses: 5
                )
            } else {
                response = try bridge.analyze(surface: r.surface, languageHint: lang, maxParses: 5)
            }
            guard let top = response.parses.first else {
                fputs("FAIL: Expected at least one parse for \(code): \(r.surface)\n", stderr)
                exit(1)
            }
            assertCheck(top.language == lang,
                        "Expected \(code) parse for \(r.surface), got \(LanguageMapper.code(for: top.language))")
            if let expectedLemma = r.expectedLemma {
                assertCheck(top.lemma == expectedLemma,
                            "Expected top lemma \(expectedLemma) for \(code)/\(r.surface), got \(top.lemma)")
            } else {
                assertCheck(!top.lemma.isEmpty, "Expected a non-empty lemma for \(code)/\(r.surface)")
            }
            analyzed += 1
        } catch {
            fputs("FAIL: \(code) analyze failed: \(error)\n", stderr)
            exit(1)
        }
    }
    assertCheck(analyzed == 5, "Expected to analyze 5 languages, analyzed \(analyzed)")

    // 2. Typed MorphError.PackNotFound surfaces for an invalid packs directory (AGENTS.md §6.3).
    var gotPackNotFound = false
    do {
        _ = try MorphEngineBridge(packsDir: "/nonexistent/poppy/packs")
    } catch {
        // MorphEngineBridge.init is `throws` (any Error); surface the typed variant we care about.
        if case MorphError.PackNotFound = error {
            gotPackNotFound = true
        }
    }
    assertCheck(gotPackNotFound, "Expected MorphError.PackNotFound for invalid packsDir")

    // 3. Hard-rule line-height mapping (SPEC.md §8.3): ur 2.7; fa 2.4; ar 1.76; rest 1.2.
    assertCheck(BiDiFormatting.lineHeightMultiplier(for: .ur) == 2.7, "ur line-height must be 2.7")
    assertCheck(BiDiFormatting.lineHeightMultiplier(for: .fa) == 2.4, "fa line-height must be 2.4")
    assertCheck(BiDiFormatting.lineHeightMultiplier(for: .ar) == 1.76, "ar line-height must be 1.76")
    for restLang in [Language.de, .en] {
        assertCheck(BiDiFormatting.lineHeightMultiplier(for: restLang) == 1.2, "\(LanguageMapper.code(for: restLang)) line-height must be 1.2")
    }

    // 4. Layout direction + mandatory U+2068..U+2069 isolation on every chip surface.
    assertCheck(BiDiFormatting.layoutDirection(for: .de) == .leftToRight, "de must be LTR")
    assertCheck(BiDiFormatting.layoutDirection(for: .ar) == .rightToLeft, "ar must be RTL")
    assertCheck(BiDiFormatting.layoutDirection(for: .ur) == .rightToLeft, "ur must be RTL")
    assertCheck(!BiDiFormatting.isRTL(.de), "de must be LTR (isRTL)")
    assertCheck(BiDiFormatting.isRTL(.fa), "fa must be RTL (isRTL)")

    // Run a real parse and confirm every resulting chip carries FSI/PDI isolation.
    guard let deSurface = perLang["de"]?.surface,
          let deResponse = try? bridge.analyze(surface: deSurface, languageHint: .de, maxParses: 5),
          let topDe = deResponse.parses.first else {
        fputs("FAIL: Could not analyse German compound for FSI/PDI check\n", stderr)
        exit(1)
    }
    assertCheck(topDe.morphemes.count >= 5, "Expected >= 5 morphemes for German compound")
    for morpheme in topDe.morphemes {
        let formatted = MorphemeChipLayout.formattedSurface(for: morpheme)
        assertCheck(formatted.contains("\u{2068}") && formatted.contains("\u{2069}"),
                    "Every DE chip must be wrapped in U+2068..U+2069, got: \(formatted)")
    }

    print("[PASS] Poppy iOS smoke suite: 5/5 languages analyzed offline (lemmas matched oracle), "
        + "typed MorphError.PackNotFound, line-height 2.7/2.4/1.76/1.2, LTR/RTL, "
        + "FSI/PDI isolation OK")
}

try runAllTests()
