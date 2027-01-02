import PoppyBridge
import SwiftUI

/// Colours of the reading view, the same values as Android's `PoppyTheme.kt`: the palette of
/// shamela.ws, parchment paper with brown and maroon ink (`SPEC.md §8.3`).
/// Brown marks what can be tapped and what is linked; maroon marks the current word.
public enum ReadingColor {
    public static let link = dynamic(0x76542E, 0xC9A77F)
    public static let current = dynamic(0x800000, 0xE8938C)
    public static let onCurrent = dynamic(0xFFFFFF, 0x1A140C)
    public static let text = dynamic(0x1E1C19, 0xE6E1DA)
    public static let quiet = dynamic(0x695F52, 0xA59C8F)
    public static let page = dynamic(0xFBF8F3, 0x141311)
    public static let panel = dynamic(0xF6F2EB, 0x211F1C)
    public static let outline = dynamic(0x8F8371, 0x80776B)
    public static let rule = dynamic(0xE5DFD5, 0x33302C)

    /// A phrase's role in its clause: its name and line, and the tint behind its words.
    static func role(_ role: PhraseRole) -> (ink: Color, tint: Color) {
        switch role {
        case .subject: return (dynamic(0x0B6666, 0x6BD3CB), dynamic(0xE0F1F0, 0x163534))
        case .predicate: return (dynamic(0x7A2E7A, 0xE3A2E3), dynamic(0xF5E6F5, 0x3A213A))
        case .object, .recipient: return (dynamic(0x9A4708, 0xF4AE74), dynamic(0xFBEADD, 0x402817))
        case .detail: return (dynamic(0x4C5F1F, 0xBCD283), dynamic(0xEBF0DC, 0x2C3419))
        case .connector: return (quiet, dynamic(0xF1ECE4, 0x292623))
        }
    }

    public static let warning = (ink: dynamic(0x7A4B00, 0xFFD48A), tint: dynamic(0xFFE8BD, 0x47340C))

    #if os(macOS)
        private static func dynamic(_ light: UInt32, _ dark: UInt32) -> Color {
            Color(nsColor: NSColor(name: nil) { appearance in
                let isDark = appearance.bestMatch(from: [.aqua, .darkAqua]) == .darkAqua
                let (r, g, b) = parts(isDark ? dark : light)
                return NSColor(srgbRed: r, green: g, blue: b, alpha: 1)
            })
        }
    #else
        private static func dynamic(_ light: UInt32, _ dark: UInt32) -> Color {
            Color(uiColor: UIColor { traits in
                let (r, g, b) = parts(traits.userInterfaceStyle == .dark ? dark : light)
                return UIColor(red: r, green: g, blue: b, alpha: 1)
            })
        }
    #endif

    private static func parts(_ hex: UInt32) -> (CGFloat, CGFloat, CGFloat) {
        (CGFloat(hex >> 16 & 0xFF) / 255, CGFloat(hex >> 8 & 0xFF) / 255, CGFloat(hex & 0xFF) / 255)
    }
}

/// Interface text. Sizes are given for a phone; the Mac popup is read from
/// closer to the pointer than to the thumb, so it runs a little smaller.
private struct InterfaceFont: ViewModifier {
    @ScaledMetric private var unit: CGFloat = 1
    let size: CGFloat
    let weight: Font.Weight

    func body(content: Content) -> some View {
        content.font(.system(size: size * unit * ReadingType.platformScale, weight: weight))
    }
}

enum ReadingType {
    #if os(macOS)
        static let platformScale: CGFloat = 0.85
    #else
        static let platformScale: CGFloat = 1
    #endif
}

extension View {
    func readingFont(_ size: CGFloat = 16, _ weight: Font.Weight = .regular) -> some View {
        modifier(InterfaceFont(size: size, weight: weight))
    }
}

/// English text on grammar. Arabic terms in brackets, as in `Object (مفعول به)`, take Noto
/// Sans Arabic, which stays legible at label size; words of the sentence keep their own font.
struct GrammarText: View {
    @ScaledMetric private var unit: CGFloat = 1
    let text: String
    let language: Language
    let size: CGFloat
    let weight: Font.Weight

    init(_ text: String, _ language: Language, _ size: CGFloat, _ weight: Font.Weight = .regular) {
        self.text = text
        self.language = language
        self.size = size
        self.weight = weight
    }

    var body: some View {
        let points = size * unit * ReadingType.platformScale
        Text(styled(points))
            .font(.system(size: points, weight: weight))
            .environment(\.layoutDirection, .leftToRight)
    }

    private func styled(_ points: CGFloat) -> AttributedString {
        var result = AttributedString()
        for (index, piece) in text.components(separatedBy: BiDiFormatting.fsi).enumerated() {
            let end = piece.range(of: BiDiFormatting.pdi)?.upperBound
            guard index > 0, let end else {
                result += AttributedString(piece)
                continue
            }
            var word = AttributedString(BiDiFormatting.fsi + piece[..<end])
            if BiDiFormatting.isRTL(language) {
                word.font = result.characters.last == "("
                    ? .custom("NotoSansArabic-Medium", fixedSize: points)
                    : BiDiFormatting.surfaceFont(for: language, size: points * 1.1, weight: .regular)
            }
            result += word + AttributedString(piece[end...])
        }
        return result
    }
}

/// An Arabic grammar term on its own, in the font that stays legible at label size.
struct ArabicTerm: View {
    @ScaledMetric private var unit: CGFloat = 1
    let text: String
    let size: CGFloat

    init(_ text: String, _ size: CGFloat) {
        self.text = text
        self.size = size
    }

    var body: some View {
        Text(BiDiFormatting.isolate(text))
            .font(.custom("NotoSansArabic-Medium", fixedSize: size * unit * ReadingType.platformScale))
            .fixedSize(horizontal: false, vertical: true)
    }
}

/// Text in the studied language: right font and line height, isolated from its
/// surroundings (`AGENTS.md §6.2`).
struct ScriptText: View {
    @ScaledMetric private var unit: CGFloat = 1
    @Environment(\.layoutDirection) private var layoutDirection
    let text: String
    let language: Language
    let size: CGFloat
    var weight: Font.Weight = .regular

    init(_ text: String, _ language: Language, _ size: CGFloat, weight: Font.Weight = .regular) {
        self.text = text
        self.language = language
        self.size = size
        self.weight = weight
    }

    var body: some View {
        let points = size * unit * ReadingType.platformScale * ScriptSpacing.sizeScale(language)
        // Only for the system serif: the Arabic-script fonts carry their full line height.
        let extra = points * (BiDiFormatting.lineHeightMultiplier(for: language) - 1)
        let letters = Text(ScriptSpacing.spaced(text.hasPrefix(BiDiFormatting.fsi) ? text : BiDiFormatting.isolate(text), language, points))
            .font(font(points))
        if BiDiFormatting.isRTL(language) {
            letters
                .foregroundColor(.clear)
                .overlay { Unclipped(letters: letters, room: points) }
                .padding(layoutDirection == .rightToLeft ? .leading : .trailing, points * ScriptSpacing.strokeRoom(language))
        } else {
            letters.lineSpacing(extra)
        }
    }

    private func font(_ points: CGFloat) -> Font {
        switch language {
        case .de: return .system(size: points, weight: weight, design: .serif)
        case .ar, .fa:
            return BiDiFormatting.surfaceFont(for: language, size: points, weight: weight).weight(weight)
        }
    }
}

/// Draws `letters` over the invisible text they belong to, with room around it.
/// SwiftUI cuts off strokes that leave a text's box, which turns گ into ک. The
/// text underneath still does the layout, selection and accessibility.
private struct Unclipped: View {
    let letters: Text
    let room: CGFloat

    var body: some View {
        Canvas { context, size in
            context.draw(letters, in: CGRect(origin: .zero, size: size).insetBy(dx: room - 1, dy: room - 1))
        }
        .padding(-room)
        .allowsHitTesting(false)
        .accessibilityHidden(true)
    }
}

/// Corrections for the Nastaliq fonts, the same as Android's `ScriptTypography`.
enum ScriptSpacing {
    /// IranNastaliq draws its letters about a fifth smaller than the other fonts.
    static func sizeScale(_ language: Language) -> CGFloat { language == .fa ? 1.2 : 1 }

    /// Room, in ems, for the stroke of a first ک or گ, which reaches past the word's right edge.
    static func strokeRoom(_ language: Language) -> CGFloat {
        switch language {
        case .fa: return 0.5
        default: return 0
        }
    }

    /// IranNastaliq's space is so narrow that words run together, so Persian
    /// takes Amiri's. (Kerning the spaces makes SwiftUI cut off strokes.)
    static func spaced(_ text: String, _ language: Language, _ points: CGFloat) -> AttributedString {
        var result = AttributedString(text)
        guard language == .fa else { return result }
        let space = BiDiFormatting.surfaceFont(for: .ar, size: points, weight: .regular)
        for index in result.characters.indices where result.characters[index] == " " {
            result[index..<result.characters.index(after: index)].font = space
        }
        return result
    }
}

extension Text {
    /// One word of the studied language inside English text, in its own font.
    static func script(_ word: String, _ language: Language) -> Text {
        let points = 17 * ReadingType.platformScale * ScriptSpacing.sizeScale(language)
        return Text(ScriptSpacing.spaced(BiDiFormatting.isolate(word), language, points))
            .font(BiDiFormatting.surfaceFont(for: language, size: points, weight: .regular))
    }
}
