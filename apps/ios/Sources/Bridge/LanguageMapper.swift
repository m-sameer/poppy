import Foundation

/// Maps two-letter language codes (as used in `packs/` directory names, `manifest.json` `lang`,
/// and `tests/golden_tests.json`) to the UniFFI-generated `Language` enum and back.
///
/// The generated `Language` enum carries no string `rawValue`, so this tiny, exhaustive switch is
/// the single source of truth for code<->enum conversion. Contains **no** morphological logic.
public enum LanguageMapper {
    public static let allCodes = ["de", "en", "ar", "fa", "ur", "he", "sd", "hi", "bn", "pa", "tr", "az"]

    public static func fromCode(_ code: String) -> Language? {
        switch code.lowercased() {
        case "de": return .de
        case "en": return .en
        case "ar": return .ar
        case "fa": return .fa
        case "ur": return .ur
        case "he": return .he
        case "hi": return .hi
        case "az": return .az
        case "sd": return .sd
        case "pa": return .pa
        case "bn": return .bn
        case "tr": return .tr
        default: return nil
        }
    }

    public static func code(for language: Language) -> String {
        switch language {
        case .de: return "de"
        case .en: return "en"
        case .ar: return "ar"
        case .fa: return "fa"
        case .ur: return "ur"
        case .he: return "he"
        case .hi: return "hi"
        case .az: return "az"
        case .sd: return "sd"
        case .pa: return "pa"
        case .bn: return "bn"
        case .tr: return "tr"
        }
    }
}
