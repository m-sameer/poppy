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

    /// Returns true if `surface` contains Perso-Arabic script codepoints.
    public static func containsPersoArabic(_ surface: String?) -> Bool {
        guard let surface, !surface.isEmpty else { return false }
        return surface.unicodeScalars.contains { scalar in
            let v = scalar.value
            return (0x0600...0x06FF).contains(v)
                || (0x0750...0x077F).contains(v)
                || (0x08A0...0x08FF).contains(v)
                || (0xFB50...0xFDFF).contains(v)
                || (0xFE70...0xFEFF).contains(v)
        }
    }

    /// Returns the required chip-row layout direction for a target language and optional surface (`SPEC.md §8.3`).
    public static func layoutDirection(for language: Language, surface: String? = nil) -> LayoutDirection {
        switch language {
        case .ar, .fa, .ur, .he, .sd:
            return .rightToLeft
        case .pa:
            return containsPersoArabic(surface) ? .rightToLeft : .leftToRight
        case .de, .en, .hi, .bn, .tr, .az:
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
        case .he: return "HE"
        case .hi: return "HI"
        case .bn: return "BN"
        case .pa: return "PA"
        case .sd: return "SD"
        case .tr: return "TR"
        case .az: return "AZ"
        }
    }

    public static func languageDisplayName(_ language: Language) -> String {
        switch language {
        case .de: return "German"
        case .en: return "English"
        case .ar: return "Arabic"
        case .fa: return "Persian"
        case .ur: return "Urdu"
        case .he: return "Hebrew"
        case .hi: return "Hindi"
        case .bn: return "Bengali"
        case .pa: return "Punjabi"
        case .sd: return "Sindhi"
        case .tr: return "Turkish"
        case .az: return "Azerbaijani"
        }
    }

    /// Line-height multiplier per `SPEC.md §8.3.5` (prevents Nastaliq/Arabic/niqqud/matras clipping).
    public static func lineHeightMultiplier(for language: Language, surface: String? = nil) -> CGFloat {
        switch language {
        case .ur: return 1.6
        case .pa: return containsPersoArabic(surface) ? 1.6 : 1.4
        case .ar, .fa, .sd: return 1.4
        case .he: return 1.3
        case .hi, .bn: return 1.4
        case .de, .en, .tr, .az: return 1.2
        }
    }

    /// Resolves the best available font for the language and script (`SPEC.md §8.3.5`).
    public static func surfaceFont(
        for language: Language,
        size: CGFloat,
        weight: Font.Weight = .semibold,
        surface: String? = nil
    ) -> Font {
        let candidates: [String]
        switch language {
        case .ur:
            candidates = ["Mehr Nastaliq Web", "Mehr Nastaliq", "Noto Nastaliq Urdu", "Geeza Pro"]
        case .pa:
            candidates = containsPersoArabic(surface)
                ? ["Noto Nastaliq Urdu", "Geeza Pro"]
                : ["Mukta Mahee", "Kohinoor Gurmukhi"]
        case .ar:
            candidates = ["Amiri", "Geeza Pro", "Noto Naskh Arabic", "Vazirmatn"]
        case .fa:
            candidates = ["IranNastaliq", "Geeza Pro", "Noto Naskh Arabic", "Vazirmatn"]
        case .sd:
            candidates = ["Geeza Pro", "Noto Naskh Arabic", "Vazirmatn"]
        case .he:
            candidates = ["Arial Hebrew"]
        case .hi:
            candidates = ["Kohinoor Devanagari"]
        case .bn:
            candidates = ["Kohinoor Bangla"]
        case .de, .en, .tr, .az:
            return .system(size: size, weight: weight, design: .default)
        }

        for name in candidates {
            if NSFont(name: name, size: size) != nil {
                return .custom(name, size: size)
            }
        }
        return .system(size: size, weight: weight, design: .default)
    }
}

/// Visual slot inside `MorphemeChipBar`. Adjacent non-concatenative `Root` + `Pattern`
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

/// Color palette for morpheme roles (`SPEC.md §8.3.3`) with accessible contrast.
public struct MorphemeChipPalette {
    public let background: Color
    public let border: Color
    public let foreground: Color
    public let roleLabel: String

    public static func palette(for type: MorphemeType) -> MorphemeChipPalette {
        switch type {
        case .proclitic:
            return MorphemeChipPalette(
                background: Color.blue.opacity(0.14),
                border: Color.blue.opacity(0.45),
                foreground: Color(nsColor: .systemBlue),
                roleLabel: "PROCL"
            )
        case .prefix:
            return MorphemeChipPalette(
                background: Color.blue.opacity(0.12),
                border: Color.blue.opacity(0.40),
                foreground: Color(nsColor: .systemBlue),
                roleLabel: "PREF"
            )
        case .stem:
            return MorphemeChipPalette(
                background: Color.primary.opacity(0.08),
                border: Color.primary.opacity(0.28),
                foreground: Color.primary,
                roleLabel: "STEM"
            )
        case .root:
            return MorphemeChipPalette(
                background: Color.orange.opacity(0.16),
                border: Color.orange.opacity(0.55),
                foreground: Color(nsColor: .systemOrange),
                roleLabel: "ROOT"
            )
        case .pattern:
            return MorphemeChipPalette(
                background: Color.purple.opacity(0.15),
                border: Color.purple.opacity(0.50),
                foreground: Color(nsColor: .systemPurple),
                roleLabel: "PAT"
            )
        case .linkingElement:
            return MorphemeChipPalette(
                background: Color.gray.opacity(0.14),
                border: Color.gray.opacity(0.40),
                foreground: Color.secondary,
                roleLabel: "LNK"
            )
        case .suffix:
            return MorphemeChipPalette(
                background: Color.teal.opacity(0.14),
                border: Color.teal.opacity(0.45),
                foreground: Color(nsColor: .systemTeal),
                roleLabel: "SUFF"
            )
        case .enclitic:
            return MorphemeChipPalette(
                background: Color.green.opacity(0.14),
                border: Color.green.opacity(0.45),
                foreground: Color(nsColor: .systemGreen),
                roleLabel: "ENCL"
            )
        case .zeroMorpheme:
            return MorphemeChipPalette(
                background: Color.gray.opacity(0.08),
                border: Color.gray.opacity(0.35),
                foreground: Color.secondary,
                roleLabel: "ZERO"
            )
        }
    }
}

/// BiDi-safe morpheme chip bar supporting LTR (`de`, `en`) and RTL (`ar`, `fa`, `ur`) flow
/// plus stacked non-concatenative `Root` + `Pattern` pairs (`SPEC.md §8.3`).
public struct MorphemeChipBar: View {
    public let morphemes: [Morpheme]
    public let language: Language

    public init(morphemes: [Morpheme], language: Language) {
        self.morphemes = morphemes
        self.language = language
    }

    public var body: some View {
        let slots = MorphemeChipLayout.buildSlots(from: morphemes)
        let sampleSurface = morphemes.first(where: { !$0.surface.isEmpty })?.surface
        let direction = BiDiFormatting.layoutDirection(for: language, surface: sampleSurface)

        // Wrapping chip flow (no horizontal scrolling — unreliable inside
        // the vertical body scroller on macOS). RTL languages flow
        // right-to-left from the first slot, matching reading order.
        FlowLayout(spacing: 6, isRightToLeft: direction == .rightToLeft) {
            ForEach(Array(slots.enumerated()), id: \.offset) { _, slot in
                switch slot {
                case .single(let morpheme):
                    SingleMorphemeChip(morpheme: morpheme, language: language)
                case .stackedRootPattern(let root, let pattern):
                    StackedRootPatternChip(root: root, pattern: pattern, language: language)
                }
            }
        }
        .padding(.vertical, 4)
    }
}

private struct SingleMorphemeChip: View {
    let morpheme: Morpheme
    let language: Language

    var body: some View {
        let style = MorphemeChipPalette.palette(for: morpheme.morphemeType)
        let lineSpacing = max(0, (BiDiFormatting.lineHeightMultiplier(for: language, surface: morpheme.surface) - 1.0) * 14)

        VStack(alignment: .center, spacing: 2) {
            Text(MorphemeChipLayout.formattedSurface(for: morpheme))
                .font(BiDiFormatting.surfaceFont(for: language, size: 15, weight: .semibold, surface: morpheme.surface))
                .foregroundColor(style.foreground)
                .lineSpacing(lineSpacing)
                .fixedSize(horizontal: true, vertical: true)

            if !morpheme.gloss.isEmpty {
                Text(BiDiFormatting.isolate(morpheme.gloss))
                    .font(.system(size: 10, weight: .medium))
                    .foregroundColor(.secondary)
                    .lineLimit(1)
            }
        }
        .padding(.horizontal, 9)
        .padding(.vertical, 6)
        .background(
            RoundedRectangle(cornerRadius: 8, style: .continuous)
                .fill(style.background)
        )
        .overlay(
            RoundedRectangle(cornerRadius: 8, style: .continuous)
                .strokeBorder(
                    style.border,
                    style: morpheme.morphemeType == .zeroMorpheme
                        ? StrokeStyle(lineWidth: 1, dash: [3, 2])
                        : StrokeStyle(lineWidth: 1)
                )
        )
        .accessibilityElement(children: .combine)
        .accessibilityLabel("\(style.roleLabel): \(morpheme.surface), \(morpheme.gloss)")
    }
}

private struct StackedRootPatternChip: View {
    let root: Morpheme
    let pattern: Morpheme
    let language: Language

    var body: some View {
        let rootStyle = MorphemeChipPalette.palette(for: .root)
        let patternStyle = MorphemeChipPalette.palette(for: .pattern)
        let lineSpacing = max(0, (BiDiFormatting.lineHeightMultiplier(for: language, surface: root.surface) - 1.0) * 13)

        VStack(alignment: .center, spacing: 3) {
            HStack(spacing: 4) {
                Text(MorphemeChipLayout.formattedSurface(for: root))
                    .font(BiDiFormatting.surfaceFont(for: language, size: 14, weight: .bold, surface: root.surface))
                    .foregroundColor(rootStyle.foreground)
                    .lineSpacing(lineSpacing)
            }
            .padding(.horizontal, 8)
            .padding(.vertical, 3)
            .frame(minWidth: 74)
            .background(
                RoundedRectangle(cornerRadius: 6, style: .continuous)
                    .fill(rootStyle.background)
            )
            .overlay(
                RoundedRectangle(cornerRadius: 6, style: .continuous)
                    .strokeBorder(rootStyle.border, lineWidth: 1)
            )

            HStack(spacing: 4) {
                Text(MorphemeChipLayout.formattedSurface(for: pattern))
                    .font(BiDiFormatting.surfaceFont(for: language, size: 13, weight: .semibold, surface: pattern.surface))
                    .foregroundColor(patternStyle.foreground)
                    .lineSpacing(lineSpacing)
            }
            .padding(.horizontal, 8)
            .padding(.vertical, 3)
            .frame(minWidth: 74)
            .background(
                RoundedRectangle(cornerRadius: 6, style: .continuous)
                    .fill(patternStyle.background)
            )
            .overlay(
                RoundedRectangle(cornerRadius: 6, style: .continuous)
                    .strokeBorder(patternStyle.border, lineWidth: 1)
            )

            if !root.gloss.isEmpty {
                Text(BiDiFormatting.isolate(root.gloss))
                    .font(.system(size: 10, weight: .medium))
                    .foregroundColor(.secondary)
                    .lineLimit(1)
            }
        }
        .padding(.horizontal, 5)
        .padding(.vertical, 4)
        .background(
            RoundedRectangle(cornerRadius: 9, style: .continuous)
                .fill(Color.primary.opacity(0.04))
        )
        .overlay(
            RoundedRectangle(cornerRadius: 9, style: .continuous)
                .strokeBorder(Color.primary.opacity(0.14), lineWidth: 1)
        )
        .accessibilityElement(children: .combine)
        .accessibilityLabel("Root \(root.surface), Pattern \(pattern.surface), \(root.gloss)")
    }
}
