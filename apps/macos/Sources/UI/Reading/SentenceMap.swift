import PoppyBridge
import SwiftUI

/// Who does what: a line per clause, each phrase tinted by its role with the role's name
/// below. The stroke under a phrase differs too, so colour is never the only sign. Curves
/// tie the current word to the word it belongs to and to those that belong to it
/// (`SPEC.md §8.4`).
struct SentenceMap: View {
    let reading: Reading
    let onSelect: (Int) -> Void
    /// Room above each row of phrases for the curves.
    private let headroom: CGFloat = 22

    var body: some View {
        let rightToLeft = BiDiFormatting.isRTL(reading.language)
        VStack(alignment: .leading, spacing: 10) {
            ForEach(Array(ReadingRules.clauseLines(reading.phrases).enumerated()), id: \.offset) { _, line in
                VStack(alignment: .leading, spacing: 0) {
                    GrammarText(line.caption, reading.language, 14).foregroundColor(ReadingColor.quiet)
                    FlowLayout(spacing: 8, isRightToLeft: rightToLeft) {
                        ForEach(line.phrases, id: \.firstToken) { phrase in
                            view(of: phrase, rightToLeft).padding(.top, headroom)
                        }
                    }
                    .environment(\.layoutDirection, .leftToRight)
                }
                .padding(.leading, CGFloat(min(line.depth, 3)) * 20)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .environment(\.layoutDirection, BiDiFormatting.layoutDirection(for: reading.language))
        .overlayPreferenceValue(WordBounds.self) { words in
            GeometryReader { space in
                let curves = LinkCurve.curves(in: reading) { index in words[index].map { space[$0] } }
                ForEach(Array(curves.enumerated()), id: \.offset) { _, curve in
                    curve.path.stroke(ReadingColor.link, style: curve.style)
                    Circle()
                        .fill(ReadingColor.link)
                        .frame(width: 8, height: 8)
                        .position(curve.end)
                }
            }
            // Word bounds are measured from the left in both directions.
            .environment(\.layoutDirection, .leftToRight)
            .allowsHitTesting(false)
            .accessibilityHidden(true)
        }
    }

    private func view(of phrase: Phrase, _ rightToLeft: Bool) -> some View {
        let colors = ReadingColor.role(phrase.role)
        let words = Int(phrase.firstToken)...Int(phrase.lastToken)
        return VStack(alignment: rightToLeft ? .trailing : .leading, spacing: 2) {
            VStack(spacing: 0) {
                FlowLayout(spacing: 0, isRightToLeft: rightToLeft) {
                    ForEach(words.filter(reading.tokens.indices.contains), id: \.self, content: word)
                }
                .background(UnevenTop(radius: 6).fill(colors.tint))
                RoleStroke(role: phrase.role).foregroundColor(colors.ink)
            }
            .fixedSize(horizontal: false, vertical: true)
            GrammarText(phrase.label, reading.language, 14, .semibold).foregroundColor(colors.ink)
        }
        .accessibilityElement(children: .contain)
        .accessibilityLabel(phrase.label)
    }

    private func word(_ index: Int) -> some View {
        let token = reading.tokens[index]
        let selected = index == reading.selectedTokenIndex
        let doubtful = token.syntax?.uncertain == true
        return Button { onSelect(index) } label: {
            SentenceWord(
                text: ReadingRules.written(token) + token.after,
                language: reading.language,
                size: 21,
                selected: selected,
                uncertain: ReadingRules.hasUncertainVowels(token),
                link: reading.link(of: index),
                doubtful: doubtful
            )
            .anchorPreference(key: WordBounds.self, value: .bounds) { [index: $0] }
        }
        .buttonStyle(.plain)
        .accessibilityAddTraits(selected ? .isSelected : [])
        .accessibilityValue(doubtful ? "Uncertain link" : "")
    }
}

/// Where each word is drawn, by its position in the sentence.
private struct WordBounds: PreferenceKey {
    static let defaultValue: [Int: Anchor<CGRect>] = [:]
    static func reduce(value: inout [Int: Anchor<CGRect>], nextValue: () -> [Int: Anchor<CGRect>]) {
        value.merge(nextValue()) { $1 }
    }
}

/// A curve from a word to the one it belongs to, with a dot at the latter.
struct LinkCurve {
    let path: Path
    let end: CGPoint
    let style: StrokeStyle

    /// Height of a phrase's stroke and name, which a curve to a lower line starts below.
    private static let label: CGFloat = 30

    static func curves(in reading: Reading, bounds: (Int) -> CGRect?) -> [LinkCurve] {
        let current = reading.selectedTokenIndex
        return reading.arcs.compactMap { arc in
            guard !arc.isRoot, arc.dependentIndex == current || arc.headIndex == current,
                  let from = bounds(arc.dependentIndex), let to = bounds(arc.headIndex)
            else { return nil }
            let doubtful = reading.tokens[arc.dependentIndex].syntax?.uncertain == true
            return LinkCurve(from: from, to: to, strong: arc.dependentIndex == current, doubtful: doubtful)
        }
    }

    init(from: CGRect, to: CGRect, strong: Bool, doubtful: Bool) {
        var start = CGPoint(x: from.midX, y: from.minY)
        var end = CGPoint(x: to.midX, y: to.minY)
        var bend: (start: CGFloat, end: CGFloat)
        if abs(from.minY - to.minY) < 8 {
            let height = min(24, 12 + abs(from.midX - to.midX) * 0.08)
            bend = (-height, -height)
        } else if from.minY < to.minY {
            start.y = from.maxY + Self.label
            bend = (18, -18)
        } else {
            end.y = to.maxY + Self.label
            bend = (-18, 18)
        }
        var path = Path()
        path.move(to: start)
        path.addCurve(
            to: end,
            control1: CGPoint(x: start.x, y: start.y + bend.start),
            control2: CGPoint(x: end.x, y: end.y + bend.end)
        )
        self.path = path
        self.end = end
        style = StrokeStyle(lineWidth: strong ? 3 : 1.75, lineCap: .round, dash: doubtful ? [3, 6] : [])
    }
}

/// Rounded at the top only: the phrase stands on its stroke.
private struct UnevenTop: Shape {
    let radius: CGFloat

    func path(in rect: CGRect) -> Path {
        var path = Path(roundedRect: rect, cornerRadius: radius)
        path.addRect(CGRect(x: rect.minX, y: rect.midY, width: rect.width, height: rect.height / 2))
        return path
    }
}

/// Thick for the verb, double for an object, dashes for an indirect one, dots for a
/// circumstance, thin for a connector.
private struct RoleStroke: View {
    let role: PhraseRole

    var body: some View {
        Canvas { context, size in
            func line(_ y: CGFloat, _ width: CGFloat, dash: [CGFloat] = [], round: Bool = false) {
                var path = Path()
                path.move(to: CGPoint(x: width / 2, y: y))
                path.addLine(to: CGPoint(x: size.width - width / 2, y: y))
                let style = StrokeStyle(lineWidth: width, lineCap: round ? .round : .butt, dash: dash)
                context.stroke(path, with: .foreground, style: style)
            }
            switch role {
            case .subject: line(1.5, 3)
            case .predicate: line(3, 6)
            case .object: line(1, 2); line(5, 2)
            case .recipient: line(1.5, 3, dash: [9, 6])
            case .detail: line(2, 3.5, dash: [0.1, 7], round: true)
            case .connector: line(0.5, 1)
            }
        }
        .frame(height: 6)
        .accessibilityHidden(true)
    }
}

/// The current word under the sentence map: what it belongs to and what belongs to it.
/// Hosts put it below the scrolling part, so it stays in view.
public struct SentenceDetails: View {
    private let reading: Reading
    private let onSelectToken: (Int) -> Void
    @State private var showSource = false

    /// Nil when the sentence tab is closed or has no links to explain.
    public init?(reading: Reading, tab: ReadingTab, onSelectToken: @escaping (Int) -> Void) {
        guard tab == .sentence, !reading.phrases.isEmpty,
              reading.tokens.indices.contains(reading.selectedTokenIndex)
        else { return nil }
        self.reading = reading
        self.onSelectToken = onSelectToken
    }

    public var body: some View {
        let token = reading.tokens[reading.selectedTokenIndex]
        VStack(alignment: .leading, spacing: 0) {
            ReadingRule()
            VStack(alignment: .leading, spacing: 8) {
                HStack(alignment: .firstTextBaseline, spacing: 12) {
                    ScriptText(ReadingRules.written(token), reading.language, 24)
                    GrammarText(reading.linkLine, reading.language, 16)
                        .fixedSize(horizontal: false, vertical: true)
                }
                if let gloss = token.parses.first?.gloss, !gloss.isEmpty {
                    Text(BiDiFormatting.isolate(gloss)).foregroundColor(ReadingColor.quiet).lineLimit(1)
                }
                dependents
                if token.syntax?.uncertain == true { warning }
                if ReadingRules.hasUncertainVowels(token) {
                    Text(ReadingRules.uncertainVowels).foregroundColor(ReadingColor.quiet)
                }
                if let source = token.syntax?.source, !source.isEmpty { details(source) }
                Text("\(DependencyArcs.caution)\(ReadingRules.doubtfulLinks(reading))")
                    .readingFont(14)
                    .foregroundColor(ReadingColor.quiet)
                    .fixedSize(horizontal: false, vertical: true)
            }
            .padding(.horizontal, ReadingLayout.margin)
            .padding(.vertical, 12)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .foregroundColor(ReadingColor.text)
        .readingFont()
        .background(ReadingColor.panel)
    }

    @ViewBuilder
    private var dependents: some View {
        let children = reading.arcs.filter { !$0.isRoot && $0.headIndex == reading.selectedTokenIndex }
        if !children.isEmpty {
            HStack(spacing: 8) {
                Text("Belongs to it:").foregroundColor(ReadingColor.quiet)
                ScrollView(.horizontal, showsIndicators: false) {
                    HStack(spacing: 6) {
                        ForEach(children, id: \.dependentIndex) { chip($0.dependentIndex) }
                    }
                }
            }
        }
    }

    private func chip(_ index: Int) -> some View {
        let token = reading.tokens[index]
        return Button { onSelectToken(index) } label: {
            HStack(alignment: .firstTextBaseline, spacing: 6) {
                ScriptText(ReadingRules.written(token), reading.language, 17).foregroundColor(ReadingColor.link)
                GrammarText(token.syntax?.shortLabel ?? "", reading.language, 14)
                    .foregroundColor(ReadingColor.quiet)
            }
            .padding(.horizontal, 10)
            .frame(minHeight: ReadingLayout.target)
            .background(RoundedRectangle(cornerRadius: 8).fill(ReadingColor.page))
            .overlay(RoundedRectangle(cornerRadius: 8).strokeBorder(ReadingColor.rule))
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
    }

    private var warning: some View {
        (Text("Uncertain link. ").bold() + Text(ReadingRules.uncertainLink))
            .foregroundColor(ReadingColor.warning.ink)
            .fixedSize(horizontal: false, vertical: true)
            .padding(.horizontal, 12)
            .padding(.vertical, 8)
            .background(RoundedRectangle(cornerRadius: 8).fill(ReadingColor.warning.tint))
    }

    private func details(_ source: String) -> some View {
        VStack(alignment: .leading, spacing: 4) {
            Button { showSource.toggle() } label: {
                HStack(spacing: 6) {
                    Image(systemName: showSource ? "chevron.down" : "chevron.right").imageScale(.small)
                    Text("Grammar term and source")
                }
                .foregroundColor(ReadingColor.link)
                .frame(minHeight: 32)
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityValue(showSource ? "Open" : "Closed")
            if showSource {
                Text(source)
                    .readingFont(14)
                    .foregroundColor(ReadingColor.quiet)
                    .fixedSize(horizontal: false, vertical: true)
            }
        }
    }
}
