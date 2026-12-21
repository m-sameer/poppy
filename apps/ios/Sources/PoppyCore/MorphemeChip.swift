import Foundation
import SwiftUI
import PoppyBridge

/// Visual slot inside `MorphemeChipBar`. Adjacent non-concatenative `Root` + `Pattern`
/// morphemes are grouped into a single vertical stacked slot (`SPEC.md §8.3.4`).
public enum MorphemeChipSlot: Equatable {
    case single(Morpheme)
    case stackedRootPattern(root: Morpheme, pattern: Morpheme)
}

/// Groups morphemes into ordered logical visual slots and formats chip surfaces with the
/// mandatory `U+2068`/`U+2069` BiDi isolation (`SPEC.md §8.3`). Pure logic — no view code.
public enum MorphemeChipLayout {
    /// Groups morphemes into ordered logical visual slots.
    /// In RTL languages (`.ar`, `.fa`, `.ur`, ...) SwiftUI's
    /// `.environment(\.layoutDirection, .rightToLeft)` renders slot index 0 on the right.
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
            return "√ \(BiDiFormatting.isolate(morpheme.surface))"
        case .linkingElement:
            return BiDiFormatting.isolate("-\(morpheme.surface)-")
        case .zeroMorpheme:
            return BiDiFormatting.isolate("∅")
        default:
            return BiDiFormatting.isolate(morpheme.surface)
        }
    }
}

/// Color palette for morpheme roles (`SPEC.md §8.3.3`) with accessible WCAG-AI contrast.
/// `Color` system colors resolve per-platform (blue, teal, orange, ...).
public struct MorphemeChipPalette {
    public let background: Color
    public let border: Color
    public let foreground: Color
    public let roleLabel: String

    public static func palette(for type: MorphemeType) -> MorphemeChipPalette {
        switch type {
        case .proclitic:
            return MorphemeChipPalette(background: Color.blue.opacity(0.14), border: Color.blue.opacity(0.45), foreground: Color.blue, roleLabel: "PROCL")
        case .prefix:
            return MorphemeChipPalette(background: Color.blue.opacity(0.12), border: Color.blue.opacity(0.40), foreground: Color.blue, roleLabel: "PREF")
        case .stem:
            return MorphemeChipPalette(background: Color.primary.opacity(0.08), border: Color.primary.opacity(0.28), foreground: Color.primary, roleLabel: "STEM")
        case .root:
            return MorphemeChipPalette(background: Color.orange.opacity(0.16), border: Color.orange.opacity(0.55), foreground: Color.orange, roleLabel: "ROOT")
        case .pattern:
            return MorphemeChipPalette(background: Color.purple.opacity(0.15), border: Color.purple.opacity(0.50), foreground: Color.purple, roleLabel: "PAT")
        case .linkingElement:
            return MorphemeChipPalette(background: Color.gray.opacity(0.14), border: Color.gray.opacity(0.40), foreground: Color.secondary, roleLabel: "LNK")
        case .suffix:
            return MorphemeChipPalette(background: Color.teal.opacity(0.14), border: Color.teal.opacity(0.45), foreground: Color.teal, roleLabel: "SUFF")
        case .enclitic:
            return MorphemeChipPalette(background: Color.green.opacity(0.14), border: Color.green.opacity(0.45), foreground: Color.green, roleLabel: "ENCL")
        case .zeroMorpheme:
            return MorphemeChipPalette(background: Color.gray.opacity(0.08), border: Color.gray.opacity(0.35), foreground: Color.secondary, roleLabel: "ZERO")
        }
    }
}

/// BiDi-safe morpheme chip bar supporting LTR (`.de`, `.en`) and RTL (`.ar`, `.fa`, `.ur`) flow
/// plus stacked non-concatenative `Root` + `Pattern` pairs (`SPEC.md §8.3`).
///
/// The macOS variant lives in `apps/macos/Sources/UI/MorphemeChipBar.swift` (AppKit-tinted). This
/// is the touch-optimized SwiftUI port: larger hit targets, Dynamic Type friendly, horizontal
/// scroll so long Urdu/Persian token chains never clip on narrow phone screens.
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

        ScrollView(.horizontal, showsIndicators: false) {
            HStack(alignment: .center, spacing: 6) {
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
            .padding(.horizontal, 2)
        }
        .environment(\.layoutDirection, direction)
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
                .font(BiDiFormatting.surfaceFont(for: language, size: 16, weight: .semibold, surface: morpheme.surface))
                .foregroundColor(style.foreground)
                .lineSpacing(lineSpacing)
                .fixedSize(horizontal: true, vertical: true)

            if !morpheme.gloss.isEmpty {
                Text(BiDiFormatting.isolate(morpheme.gloss))
                    .font(.system(size: 11, weight: .medium))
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
                    .font(BiDiFormatting.surfaceFont(for: language, size: 15, weight: .bold, surface: root.surface))
                    .foregroundColor(rootStyle.foreground)
                    .lineSpacing(lineSpacing)
            }
            .padding(.horizontal, 8)
            .padding(.vertical, 3)
            .frame(minWidth: 76)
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
                    .font(BiDiFormatting.surfaceFont(for: language, size: 14, weight: .semibold, surface: pattern.surface))
                    .foregroundColor(patternStyle.foreground)
                    .lineSpacing(lineSpacing)
            }
            .padding(.horizontal, 8)
            .padding(.vertical, 3)
            .frame(minWidth: 76)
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
                    .font(.system(size: 11, weight: .medium))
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
