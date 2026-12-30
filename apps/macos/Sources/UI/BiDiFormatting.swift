import AppKit
import CoreText
import PoppyBridge
import SwiftUI

/// Selectable Arabic reading font (`SPEC.md §8.3`).
public enum ArabicFontChoice: String, CaseIterable, Identifiable, Sendable {
    case amiri = "amiri"
    case tashkeelKitab = "tashkeel-kitab"

    public var id: String { rawValue }
    public var displayName: String {
        switch self {
        case .amiri: return "Amiri"
        case .tashkeelKitab: return "Tashkeel Kitab (Live OpenType)"
        }
    }
}

/// OpenType feature mode for `TashkeelKitab.ttf` (`https://github.com/ieasybooks/tashkeel-kitab`).
public enum TashkeelMode: String, CaseIterable, Identifiable, Sendable {
    /// Default `ccmp`: full live auto-diacritization (5M MSA + 100% 6,236 Quran ayat).
    case full = "full"
    /// `ss01`: internal vowels only (hides word-final case endings; keeps shadda & dagger alif).
    case internalOnly = "ss01"
    /// `ss02`: hides all harakat including dagger alif (preserves hamzas).
    case plain = "ss02"

    public var id: String { rawValue }
    public var displayName: String {
        switch self {
        case .full: return "Full Tashkeel"
        case .internalOnly: return "Internal Vowels (ss01)"
        case .plain: return "Plain (ss02)"
        }
    }
}

/// Built-in `COLR`/`CPAL` palette index in `TashkeelKitab.ttf`.
public enum TashkeelPalette: Int, CaseIterable, Identifiable, Sendable {
    case aidBlue = 0
    case blackInk = 1
    case whiteInk = 2
    case amber = 3
    case emerald = 4

    public var id: Int { rawValue }
    public var displayName: String {
        switch self {
        case .aidBlue: return "Writing-Aid Blue"
        case .blackInk: return "Black Ink"
        case .whiteInk: return "White Ink"
        case .amber: return "Warm Amber"
        case .emerald: return "Emerald"
        }
    }

    public var accentColor: Color {
        switch self {
        case .aidBlue: return Color(red: 0.14, green: 0.39, blue: 0.78)
        case .blackInk: return .primary
        case .whiteInk: return .white
        case .amber: return Color(red: 0.78, green: 0.48, blue: 0.08)
        case .emerald: return Color(red: 0.07, green: 0.54, blue: 0.36)
        }
    }
}

/// Unicode BiDi isolation & script typography helpers (`SPEC.md §8.3`, `AGENTS.md §6.2`).
public enum BiDiFormatting {
    /// Active Arabic font choice (updated live from `PoppySettings`).
    public static var arabicFontChoice: ArabicFontChoice = .amiri
    /// Active `TashkeelKitab` OpenType feature mode (`full` / `ss01` / `ss02`).
    public static var tashkeelMode: TashkeelMode = .full
    /// Active `TashkeelKitab` `COLR`/`CPAL` palette index.
    public static var tashkeelPalette: TashkeelPalette = .aidBlue
    /// Unicode First-Strong Isolate (`U+2068`).
    public static let fsi = "\u{2068}"
    /// Unicode Pop Directional Isolate (`U+2069`).
    public static let pdi = "\u{2069}"

    /// Wraps any morpheme surface or mixed-script token in `U+2068 ... U+2069`.
    public static func isolate(_ text: String) -> String {
        "\(fsi)\(text)\(pdi)"
    }

    /// Returns the required chip-row layout direction for a target language (`SPEC.md §8.3`).
    public static func layoutDirection(for language: Language, surface: String? = nil) -> LayoutDirection {
        switch language {
        case .ar, .fa:
            return .rightToLeft
        case .de:
            return .leftToRight
        }
    }

    public static func isRTL(_ language: Language, surface: String? = nil) -> Bool {
        layoutDirection(for: language, surface: surface) == .rightToLeft
    }

    public static func languageBadgeCode(_ language: Language) -> String {
        switch language {
        case .de: return "DE"
        case .ar: return "AR"
        case .fa: return "FA"
        }
    }

    public static func languageDisplayName(_ language: Language) -> String {
        switch language {
        case .de: return "German"
        case .ar: return "Arabic"
        case .fa: return "Persian"
        }
    }

    /// Line height the script's font is drawn for (`SPEC.md §8.3`); less makes
    /// Nastaliq lines collide.
    public static func lineHeightMultiplier(for language: Language, surface: String? = nil) -> CGFloat {
        switch language {
        case .fa: return 2.4
        case .ar: return 1.76
        case .de: return 1.2
        }
    }

    /// Amiri, Tashkeel Kitab, and IranNastaliq ship with the app (`assets/fonts/`);
    /// the rest are system fonts for tools that run outside the app bundle.
    public static func surfaceFont(
        for language: Language,
        size: CGFloat,
        weight: Font.Weight = .semibold,
        surface: String? = nil
    ) -> Font {
        switch language {
        case .ar:
            if arabicFontChoice == .tashkeelKitab,
               let tkFont = makeTashkeelKitabFont(size: size, mode: tashkeelMode)
            {
                return Font(tkFont)
            }
            for name in ["Amiri", "Geeza Pro"] where NSFont(name: name, size: size) != nil {
                return .custom(name, fixedSize: size)
            }
            return .system(size: size, weight: weight, design: .default)
        case .fa:
            for name in ["IranNastaliq", "Geeza Pro"] where NSFont(name: name, size: size) != nil {
                return .custom(name, fixedSize: size)
            }
            return .system(size: size, weight: weight, design: .default)
        case .de:
            return .system(size: size, weight: weight, design: .default)
        }
    }

    /// Cached CoreText font descriptors for patched `TashkeelKitab` CPAL palettes `1..4`.
    private static var paletteDescriptors: [Int: CTFontDescriptor] = [:]
    private static let paletteLock = NSLock()

    /// Builds a CoreText `NSFont` for `TashkeelKitab-Regular` with OpenType `ss01`/`ss02` feature settings
    /// and the user's selected `COLR`/`CPAL` palette (`0..4`).
    public static func makeTashkeelKitabFont(size: CGFloat, mode: TashkeelMode) -> NSFont? {
        let baseDescriptor: CTFontDescriptor
        if tashkeelPalette.rawValue > 0, let patched = patchedPaletteDescriptor(index: tashkeelPalette.rawValue) {
            baseDescriptor = patched
        } else {
            let baseName = NSFont(name: "TashkeelKitab-Regular", size: size) != nil
                ? "TashkeelKitab-Regular"
                : (NSFont(name: "Tashkeel Kitab", size: size) != nil ? "Tashkeel Kitab" : nil)
            guard let name = baseName else { return nil }
            baseDescriptor = CTFontDescriptorCreateWithNameAndSize(name as CFString, size)
        }

        var featureArray: [[CFString: Any]] = []
        switch mode {
        case .full:
            break
        case .internalOnly:
            featureArray = [[
                kCTFontOpenTypeFeatureTag: "ss01",
                kCTFontOpenTypeFeatureValue: 1,
            ]]
        case .plain:
            featureArray = [[
                kCTFontOpenTypeFeatureTag: "ss02",
                kCTFontOpenTypeFeatureValue: 1,
            ]]
        }

        let finalDesc: CTFontDescriptor
        if !featureArray.isEmpty {
            let attrs = [kCTFontFeatureSettingsAttribute: featureArray] as CFDictionary
            finalDesc = CTFontDescriptorCreateCopyWithAttributes(baseDescriptor, attrs)
        } else {
            finalDesc = baseDescriptor
        }
        return CTFontCreateWithFontDescriptor(finalDesc, size, nil) as NSFont
    }

    private static func patchedPaletteDescriptor(index: Int) -> CTFontDescriptor? {
        paletteLock.lock()
        defer { paletteLock.unlock() }
        if let cached = paletteDescriptors[index] {
            return cached
        }
        let candidates: [URL?] = [
            Bundle.main.url(forResource: "TashkeelKitab", withExtension: "ttf", subdirectory: "fonts"),
            Bundle.main.url(forResource: "TashkeelKitab", withExtension: "ttf"),
            URL(fileURLWithPath: #filePath)
                .deletingLastPathComponent()
                .deletingLastPathComponent()
                .deletingLastPathComponent()
                .deletingLastPathComponent()
                .deletingLastPathComponent()
                .appendingPathComponent("assets/fonts/TashkeelKitab.ttf"),
        ]
        guard let fontURL = candidates.compactMap({ $0 }).first(where: { FileManager.default.fileExists(atPath: $0.path) }),
              var bytes = try? Data(contentsOf: fontURL)
        else { return nil }

        patchCpalPaletteZero(&bytes, targetIndex: index)
        guard let desc = CTFontManagerCreateFontDescriptorFromData(bytes as CFData) else {
            return nil
        }
        paletteDescriptors[index] = desc
        return desc
    }

    /// Copies CPAL palette `targetIndex` BGRA color record into palette 0 so CoreText renders
    /// the selected Tashkeel Kitab palette natively.
    private static func patchCpalPaletteZero(_ data: inout Data, targetIndex: Int) {
        let count = data.count
        guard count >= 12 else { return }
        func readU16(_ off: Int) -> Int {
            (Int(data[off]) << 8) | Int(data[off + 1])
        }
        func readU32(_ off: Int) -> Int {
            (Int(data[off]) << 24) | (Int(data[off + 1]) << 16) | (Int(data[off + 2]) << 8) | Int(data[off + 3])
        }
        let numTables = readU16(4)
        for i in 0..<numTables {
            let dirOff = 12 + i * 16
            guard dirOff + 16 <= count else { break }
            if data[dirOff] == 0x43 && data[dirOff + 1] == 0x50 && data[dirOff + 2] == 0x41 && data[dirOff + 3] == 0x4C {
                let tableOff = readU32(dirOff + 8)
                let tableLen = readU32(dirOff + 12)
                guard tableOff + 12 <= count else { return }
                let numPalettes = readU16(tableOff + 4)
                let recOff = readU32(tableOff + 8)
                guard targetIndex >= 0 && targetIndex < numPalettes else { return }
                let srcIdx = readU16(tableOff + 12 + targetIndex * 2)
                let dstIdx = readU16(tableOff + 12)
                let srcPos = tableOff + recOff + srcIdx * 4
                let dstPos = tableOff + recOff + dstIdx * 4
                guard srcPos + 4 <= count && dstPos + 4 <= count else { return }
                for b in 0..<4 { data[dstPos + b] = data[srcPos + b] }
                var sum: UInt32 = 0
                let paddedLen = (tableLen + 3) & ~3
                var p = 0
                while p < paddedLen && tableOff + p + 4 <= count {
                    let word = UInt32(truncatingIfNeeded: readU32(tableOff + p))
                    sum = sum &+ word
                    p += 4
                }
                data[dirOff + 4] = UInt8((sum >> 24) & 0xFF)
                data[dirOff + 5] = UInt8((sum >> 16) & 0xFF)
                data[dirOff + 6] = UInt8((sum >> 8) & 0xFF)
                data[dirOff + 7] = UInt8(sum & 0xFF)
                return
            }
        }
    }
}

/// Visual slot of a word part. Adjacent non-concatenative `Root` + `Pattern`
/// morphemes are grouped into a single vertical stacked slot (`SPEC.md §8.3.4`).
public enum MorphemeChipSlot: Equatable {
    case single(Morpheme)
    case stackedRootPattern(root: Morpheme, pattern: Morpheme)
}

public enum MorphemeChipLayout {
    /// Groups morphemes into ordered logical visual slots.
    /// In RTL languages (`ar`, `fa`, `ur`), SwiftUI's `.environment(\.layoutDirection, .rightToLeft)`
    /// renders slot index 0 on the right and the last slot on the left.
    public static func buildSlots(from morphemes: [Morpheme]) -> [MorphemeChipSlot] {
        var slots: [MorphemeChipSlot] = []
        var idx = 0
        while idx < morphemes.count {
            let current = morphemes[idx]
            if idx + 1 < morphemes.count {
                let next = morphemes[idx + 1]
                if current.morphemeType == .root && next.morphemeType == .pattern {
                    slots.append(.stackedRootPattern(root: current, pattern: next))
                    idx += 2
                    continue
                } else if current.morphemeType == .pattern && next.morphemeType == .root {
                    slots.append(.stackedRootPattern(root: next, pattern: current))
                    idx += 2
                    continue
                }
            }
            slots.append(.single(current))
            idx += 1
        }
        return slots
    }

    /// Formats the chip's primary surface string with mandatory `U+2068`/`U+2069` BiDi isolation.
    public static func formattedSurface(for morpheme: Morpheme) -> String {
        switch morpheme.morphemeType {
        case .root:
            return BiDiFormatting.isolate(morpheme.surface)
        case .linkingElement:
            return BiDiFormatting.isolate("-\(morpheme.surface)-")
        case .zeroMorpheme:
            return BiDiFormatting.isolate("∅")
        default:
            return BiDiFormatting.isolate(morpheme.surface)
        }
    }
}
