import Foundation
import SwiftUI
import PoppyBridge

/// Unicode BiDi isolation & script typography helpers (`SPEC.md §8.3`, `AGENTS.md §6.2`).
///
/// Note: the rich domain types (`Language`, `Morpheme`, …) live in the `PoppyBridge` module (they
/// are the Swift half of the UniFFI bindings), so `PoppyCore` depends on `PoppyBridge` purely to
/// reference their types — it still contains zero morphological analysis logic.
///
/// This is a faithful, platform-neutral port of `apps/macos/Sources/UI/BiDiFormatting.swift`'s
/// `BiDiFormatting`. It deliberately contains **no** morphological analysis — only rendering rules.
/// `CGFloat`, `Font`, `Color` etc. come from SwiftUI, which is available on every supported
/// platform (UIKit is the only OS API that is gated behind `#if os(iOS)` elsewhere).
public enum BiDiFormatting {
    /// Unicode First-Strong Isolate (`U+2068`).
    public static let fsi = "\u{2068}"
    /// Unicode Pop Directional Isolate (`U+2069`).
    public static let pdi = "\u{2069}"

    /// Wraps any morpheme surface or mixed-script token in `U+2068 … U+2069`.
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

    /// Convenience: true when the resolved layout direction is right-to-left.
    public static func isRTL(_ language: Language, surface: String? = nil) -> Bool {
        layoutDirection(for: language, surface: surface) == .rightToLeft
    }

    /// Two-letter badge shown next to the query (e.g. `AR`, `UR`).
    public static func languageBadgeCode(_ language: Language) -> String {
        switch language {
        case .de: return "DE"
        case .en: return "EN"
        case .ar: return "AR"
        case .fa: return "FA"
        case .ur: return "UR"
        }
    }

    /// Human-readable language name.
    public static func languageDisplayName(_ language: Language) -> String {
        switch language {
        case .de: return "German"
        case .en: return "English"
        case .ar: return "Arabic"
        case .fa: return "Persian"
        case .ur: return "Urdu"
        }
    }

    /// Line-height multiplier per `AGENTS.md` Hard Rules (prevents Nastaliq/Arabic
    /// clipping inside rounded chips). Exactly: `ur` 1.6; `ar fa` 1.35; everything else 1.15.
    public static func lineHeightMultiplier(for language: Language, surface: String? = nil) -> CGFloat {
        switch language {
        case .ur: return 1.6
        case .ar, .fa: return 1.35
        case .de, .en: return 1.15
        }
    }

    /// Resolves the best available font for the language and script (`SPEC.md §8.3.5`). Falls back
    /// to the system font when a bundled/optional font is absent on the device.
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
        case .ar:
            candidates = ["Amiri", "Geeza Pro", "Noto Naskh Arabic", "Vazirmatn"]
        case .fa:
            candidates = ["IranNastaliq", "Geeza Pro", "Noto Naskh Arabic", "Vazirmatn"]
        case .de, .en:
            return .system(size: size, weight: weight, design: .default)
        }

        for name in candidates where fontIsAvailable(name) {
            return .custom(name, fixedSize: size)
        }
        return .system(size: size, weight: weight, design: .default)
    }

    /// Cross-platform font-availability probe (UIFont on iOS, NSFont on macOS).
    static func fontIsAvailable(_ name: String) -> Bool {
        #if os(iOS)
        return UIFont(name: name, size: 12) != nil
        #else
        return NSFont(name: name, size: 12) != nil
        #endif
    }
}
