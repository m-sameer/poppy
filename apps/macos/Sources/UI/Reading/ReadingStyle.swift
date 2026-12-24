import PoppyBridge
import SwiftUI

/// Colours of the reading view, the same values as Android's `PoppyTheme.kt`.
/// Blue marks what can be tapped and what is linked; red marks the current word.
public enum ReadingColor {
    public static let link = dynamic(0x1F4E8C, 0x9CC2F5)
    public static let current = dynamic(0xB3261E, 0xFF9B90)
    public static let onCurrent = dynamic(0xFFFFFF, 0x3B0906)
    public static let text = dynamic(0x16181D, 0xF1F3F6)
    public static let quiet = dynamic(0x565D69, 0xABB2BE)
    public static let page = dynamic(0xFFFFFF, 0x14161A)
    public static let panel = dynamic(0xF1F3F6, 0x20242B)
    public static let outline = dynamic(0x8A93A1, 0x7A8392)
    public static let rule = dynamic(0xD5D9E0, 0x343A44)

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

/// Text in the studied language: right font and line height, isolated from its
/// surroundings (`AGENTS.md §6.2`).
struct ScriptText: View {
    @ScaledMetric private var unit: CGFloat = 1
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
        let points = size * unit * ReadingType.platformScale
        let extra = points * (BiDiFormatting.lineHeightMultiplier(for: language) - 1)
        Text(text.hasPrefix(BiDiFormatting.fsi) ? text : BiDiFormatting.isolate(text))
            .font(font(points))
            .lineSpacing(extra)
            .padding(.vertical, BiDiFormatting.isRTL(language) ? extra / 3 : 0)
    }

    private func font(_ points: CGFloat) -> Font {
        switch language {
        case .de, .en: return .system(size: points, weight: weight, design: .serif)
        case .ar, .fa, .ur:
            return BiDiFormatting.surfaceFont(for: language, size: points, weight: weight).weight(weight)
        }
    }
}
