import Foundation
import SwiftUI
import PoppyBridge

/// Visual slot of a word part. Adjacent non-concatenative `Root` + `Pattern`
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
