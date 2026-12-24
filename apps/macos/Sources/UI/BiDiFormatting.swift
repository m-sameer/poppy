import AppKit
import PoppyBridge
import SwiftUI

/// Unicode BiDi isolation & script typography helpers (`SPEC.md §8.3`, `AGENTS.md §6.2`).
public enum BiDiFormatting {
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
        case .ar, .fa, .ur:
            return .rightToLeft
        case .de, .en:
            return .leftToRight
        }
    }

    public static func isRTL(_ language: Language, surface: String? = nil) -> Bool {
        layoutDirection(for: language, surface: surface) == .rightToLeft
    }

    public static func languageBadgeCode(_ language: Language) -> String {
        switch language {
        case .de: return "DE"
        case .en: return "EN"
        case .ar: return "AR"
        case .fa: return "FA"
        case .ur: return "UR"
        }
    }

    public static func languageDisplayName(_ language: Language) -> String {
        switch language {
        case .de: return "German"
        case .en: return "English"
        case .ar: return "Arabic"
        case .fa: return "Persian"
        case .ur: return "Urdu"
        }
    }

    /// Line height the script's font is drawn for (`SPEC.md §8.3`); less makes
    /// Nastaliq lines collide.
    public static func lineHeightMultiplier(for language: Language, surface: String? = nil) -> CGFloat {
        switch language {
        case .ur: return 2.7
        case .fa: return 2.4
        case .ar: return 1.76
        case .de, .en: return 1.2
        }
    }

    /// Amiri, IranNastaliq and Gulzar ship with the app (`assets/fonts/`); the
    /// rest are system fonts for tools that run outside the app bundle.
    public static func surfaceFont(
        for language: Language,
        size: CGFloat,
        weight: Font.Weight = .semibold,
        surface: String? = nil
    ) -> Font {
        let candidates: [String]
        switch language {
        case .ur:
            candidates = ["Gulzar", "Noto Nastaliq Urdu", "Geeza Pro"]
        case .ar:
            candidates = ["Amiri", "Geeza Pro"]
        case .fa:
            candidates = ["IranNastaliq", "Geeza Pro"]
        case .de, .en:
            return .system(size: size, weight: weight, design: .default)
        }

        for name in candidates {
            if NSFont(name: name, size: size) != nil {
                return .custom(name, fixedSize: size)
            }
        }
        return .system(size: size, weight: weight, design: .default)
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
