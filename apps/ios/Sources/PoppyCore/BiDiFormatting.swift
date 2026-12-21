import Foundation
import SwiftUI
import PoppyBridge

/// Unicode BiDi isolation & script typography helpers (`SPEC.md §8.3`, `AGENTS.md §6.2`).
///
/// Note: the rich domain types (`Language`, `Morpheme`, …) live in the `PoppyBridge` module (they
/// are the Swift half of the UniFFI bindings), so `PoppyCore` depends on `PoppyBridge` purely to
/// reference their types — it still contains zero morphological analysis logic.
///
/// This is a faithful, platform-neutral port of `apps/macos/Sources/UI/MorphemeChipBar.swift`'s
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

    /// Returns true if `surface` contains Perso-Arabic script codepoints. Used for Punjabi's
    /// dual-script surface-awareness (Gurmukhi is LTR/Latin-ish, Shahmukhi is RTL/Perso-Arabic).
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

    /// Returns the required chip-row layout direction for a target language and optional surface
    /// (`SPEC.md §8.3`). Punjabi (`.pa`) is dual-script and resolves based on the actual codepoints.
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
        case .he: return "HE"
        case .hi: return "HI"
        case .bn: return "BN"
        case .pa: return "PA"
        case .sd: return "SD"
        case .tr: return "TR"
        case .az: return "AZ"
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
        case .he: return "Hebrew"
        case .hi: return "Hindi"
        case .bn: return "Bengali"
        case .pa: return "Punjabi"
        case .sd: return "Sindhi"
        case .tr: return "Turkish"
        case .az: return "Azerbaijani"
        }
    }

    /// Line-height multiplier per `AGENTS.md` Hard Rules (prevents Nastaliq/Arabic/niqqud/matras
    /// clipping inside rounded chips). Exactly: `ur` 1.6; `ar fa sd hi bn pa` 1.35; everything else 1.15.
    public static func lineHeightMultiplier(for language: Language, surface: String? = nil) -> CGFloat {
        switch language {
        case .ur: return 1.6
        case .ar, .fa, .sd, .hi, .bn, .pa: return 1.35
        case .de, .en, .he, .tr, .az: return 1.15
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

        for name in candidates where fontIsAvailable(name) {
            return .custom(name, size: size)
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
