import PoppyBridge
import SwiftUI

/// The sentence, the word and how they fit together (`SPEC.md §8.3`–`§8.4`).
/// The same layout serves every language, the macOS popup and the iOS app.
public struct ReadingView: View {
    public let reading: Reading
    @Binding public var tab: ReadingTab
    @Binding public var showSources: Bool
    /// Title of the classical dictionary that is open.
    @Binding public var openArticle: String?
    public var showCodes: Bool
    /// Rank, score and lookup time, listed with the source (macOS Debug Mode).
    public var showDiagnostics: Bool
    /// Medieval dictionary articles on an Arabic root, from morph-core.
    public let classicalArticles: (String) throws -> [ClassicalArticle]
    public let onSelectParse: (Int) -> Void
    public let onSelectToken: (Int) -> Void

    public init(
        reading: Reading,
        tab: Binding<ReadingTab>,
        showSources: Binding<Bool>,
        openArticle: Binding<String?>,
        showCodes: Bool = true,
        showDiagnostics: Bool = false,
        classicalArticles: @escaping (String) throws -> [ClassicalArticle],
        onSelectParse: @escaping (Int) -> Void,
        onSelectToken: @escaping (Int) -> Void
    ) {
        self.reading = reading
        _tab = tab
        _showSources = showSources
        _openArticle = openArticle
        self.showCodes = showCodes
        self.showDiagnostics = showDiagnostics
        self.classicalArticles = classicalArticles
        self.onSelectParse = onSelectParse
        self.onSelectToken = onSelectToken
    }

    public var body: some View {
        let hasSentence = reading.tokens.count > 1
        VStack(alignment: .leading, spacing: 0) {
            if hasSentence {
                SentencePanel(reading: reading, onSelectToken: onSelectToken)
                tabRow
            }
            if hasSentence && tab == .sentence {
                SentenceOutlineView(reading: reading, onSelect: onSelectToken) { index in
                    onSelectToken(index)
                    tab = .word
                }
            } else if let parse = reading.active {
                wordTab(parse)
            } else {
                ReadingMessage(
                    BiDiFormatting.isolate(reading.response.querySurface),
                    "Poppy has no entry for this word."
                )
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .foregroundColor(ReadingColor.text)
        .readingFont()
    }

    // MARK: - Tabs

    private var tabRow: some View {
        VStack(spacing: 0) {
            HStack(spacing: 24) {
                ForEach(ReadingTab.allCases, id: \.self) { item in
                    let selected = tab == item
                    Button { tab = item } label: {
                        Text(item.rawValue)
                            .readingFont(16, .semibold)
                            .foregroundColor(selected ? ReadingColor.text : ReadingColor.quiet)
                            .frame(minHeight: ReadingLayout.target)
                            .overlay(alignment: .bottom) {
                                Rectangle()
                                    .fill(selected ? ReadingColor.current : .clear)
                                    .frame(height: 3)
                            }
                            .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                    .accessibilityAddTraits(selected ? .isSelected : [])
                }
                Spacer(minLength: 0)
            }
            .padding(.horizontal, ReadingLayout.margin)
            ReadingRule()
        }
    }

    // MARK: - Word

    private func wordTab(_ parse: CandidateParse) -> some View {
        VStack(alignment: .leading, spacing: 20) {
            wordHeading(parse)
            wordParts(parse)

            let others = ReadingRules.others(in: reading.response.parses, shown: reading.activeIndex)
            if !others.isEmpty {
                ReadingSection("It could also be") {
                    VStack(spacing: 0) {
                        ForEach(others, id: \.index) { other in
                            OtherReadingRow(other: other) { onSelectParse(other.index) }
                        }
                    }
                }
            }

            if let etymology = parse.etymology {
                ReadingSection("Where it comes from") { origin(etymology) }
            }
            if let example = parse.literaryExamples.first {
                ReadingSection(Self.title(of: example.kind)) { quotation(example, parse.language) }
            }
            if parse.language == .ar, let root = parse.root {
                ClassicalSection(root: root, articles: Result { try classicalArticles(root) }, open: $openArticle)
            }
            source(parse)
        }
        .padding(ReadingLayout.margin)
    }

    private func wordHeading(_ parse: CandidateParse) -> some View {
        VStack(alignment: .leading, spacing: 4) {
            FlowLayout(spacing: 12) {
                ScriptText(ReadingRules.headword(parse), parse.language, 34, weight: .bold)
                    .accessibilityAddTraits(.isHeader)
                if let translit = parse.translit {
                    Text(BiDiFormatting.isolate(translit))
                        .font(.system(.body, design: .serif).italic())
                        .foregroundColor(ReadingColor.quiet)
                }
            }
            .environment(\.layoutDirection, .leftToRight)
            if !parse.gloss.isEmpty {
                Text(BiDiFormatting.isolate(parse.gloss)).readingFont(21)
            }
            Text(ReadingRules.form(parse)).foregroundColor(ReadingColor.quiet)
            if let form = ReadingRules.dictionaryForm(parse) {
                (Text("Dictionary form: ") + .script(form, parse.language))
                    .foregroundColor(ReadingColor.quiet)
            }
        }
        .fixedSize(horizontal: false, vertical: true)
        .textSelection(.enabled)
    }

    @ViewBuilder
    private func wordParts(_ parse: CandidateParse) -> some View {
        let parts = ReadingRules.parts(of: parse, written: reading.response.normalizedSurface)
        if parts.count > 1 || parse.root != nil {
            ReadingSection("How it is built") {
                if parts.count > 1 {
                    FlowLayout(spacing: 6, isRightToLeft: BiDiFormatting.isRTL(parse.language)) {
                        ForEach(Array(parts.enumerated()), id: \.offset) { _, part in
                            PartCell(part: part, language: parse.language)
                        }
                    }
                    .environment(\.layoutDirection, .leftToRight)
                }
                if let root = parse.root {
                    HStack(spacing: 24) {
                        LabelledForm(label: "Root", value: root, language: parse.language)
                        if let pattern = parse.pattern {
                            LabelledForm(label: "Pattern", value: pattern, language: parse.language)
                        }
                    }
                }
            }
        }
    }

    @ViewBuilder
    private func origin(_ etymology: EtymologyEntry) -> some View {
        // Cognates are relatives, not ancestors, so they stay out of the chain.
        let ancestors = etymology.steps.filter { $0.rel != "cog" }
        if !ancestors.isEmpty {
            FlowLayout(spacing: 6) {
                ForEach(Array(ancestors.enumerated()), id: \.offset) { index, step in
                    let term = step.term.map { " \(BiDiFormatting.isolate($0))" } ?? ""
                    Text((index == 0 ? "" : "← ") + step.lang + term)
                }
            }
            .environment(\.layoutDirection, .leftToRight)
        }
        Text(BiDiFormatting.isolate(etymology.summary))
            .foregroundColor(ReadingColor.quiet)
            .fixedSize(horizontal: false, vertical: true)
            .textSelection(.enabled)
    }

    @ViewBuilder
    private func quotation(_ example: LiteraryExample, _ language: Language) -> some View {
        VStack(alignment: .leading, spacing: 2) {
            ForEach(Array(example.text.split(separator: "\n").enumerated()), id: \.offset) { _, line in
                ScriptText(String(line), language, 19)
                    .frame(maxWidth: .infinity, alignment: .leading)
            }
        }
        .environment(\.layoutDirection, BiDiFormatting.layoutDirection(for: language))
        .fixedSize(horizontal: false, vertical: true)
        .textSelection(.enabled)
        if let translation = example.translation, !translation.isEmpty {
            Text(translation).italic().fixedSize(horizontal: false, vertical: true)
        }
        if let attribution = example.attribution, !attribution.isEmpty {
            Text(attribution).foregroundColor(ReadingColor.quiet)
        }
    }

    private static func title(of kind: ExampleKind) -> String {
        switch kind {
        case .couplet: return "Couplet"
        case .quote: return "Quote"
        case .idiom: return "Idiom"
        case .proverb: return "Proverb"
        case .usage: return "In use"
        }
    }

    private func source(_ parse: CandidateParse) -> some View {
        VStack(alignment: .leading, spacing: 6) {
            Button { showSources.toggle() } label: {
                Text(showSources ? "Hide source" : showCodes ? "Source and codes" : "Source")
                    .readingFont(16, .semibold)
                    .foregroundColor(ReadingColor.link)
                    .frame(minHeight: ReadingLayout.target)
                    .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            if showSources {
                Group {
                    Text(ReadingRules.evidenceLine(parse))
                    if let notes = parse.notes, !notes.isEmpty {
                        Text(BiDiFormatting.isolate(notes))
                    }
                    if showCodes && !parse.unimorphTags.isEmpty {
                        Text(parse.unimorphTags.joined(separator: " ")).monospaced()
                    }
                    if showDiagnostics {
                        Text(diagnostics(parse)).monospaced().foregroundColor(ReadingColor.quiet)
                    }
                }
                .fixedSize(horizontal: false, vertical: true)
                .textSelection(.enabled)
            }
        }
    }

    private func diagnostics(_ parse: CandidateParse) -> String {
        String(
            format: "rank %d · score %.2f · %.1f ms",
            Int(parse.rank), parse.score, Double(reading.response.elapsedUs) / 1000
        )
    }
}

enum ReadingLayout {
    #if os(macOS)
    static let margin: CGFloat = 18
    static let target: CGFloat = 32
    #else
    static let margin: CGFloat = 20
    static let target: CGFloat = 44
    #endif
}

struct ReadingRule: View {
    var body: some View { Rectangle().fill(ReadingColor.rule).frame(height: 1) }
}

/// A short message in place of a reading.
public struct ReadingMessage: View {
    private let title: String
    private let detail: String

    public init(_ title: String, _ detail: String) {
        self.title = title
        self.detail = detail
    }

    public var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            Text(title).readingFont(22)
            Text(detail).readingFont().foregroundColor(ReadingColor.quiet)
        }
        .fixedSize(horizontal: false, vertical: true)
        .foregroundColor(ReadingColor.text)
        .padding(ReadingLayout.margin)
        .frame(maxWidth: .infinity, alignment: .leading)
    }
}

private struct ReadingSection<Content: View>: View {
    let title: String
    let content: Content

    init(_ title: String, @ViewBuilder content: () -> Content) {
        self.title = title
        self.content = content()
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            Text(title).readingFont(16, .semibold).accessibilityAddTraits(.isHeader)
            content
        }
    }
}

/// The selected text, word by word, with the current word's role under it.
private struct SentencePanel: View {
    let reading: Reading
    let onSelectToken: (Int) -> Void

    var body: some View {
        let current = reading.arcs.first { $0.dependentIndex == reading.selectedTokenIndex }
        let size: CGFloat = reading.tokens.count > 24 ? 19 : 23
        VStack(alignment: .leading, spacing: 4) {
            FlowLayout(spacing: 0, isRightToLeft: BiDiFormatting.isRTL(reading.language)) {
                ForEach(Array(reading.tokens.enumerated()), id: \.offset) { index, token in
                    Button { onSelectToken(index) } label: {
                        SentenceWord(
                            text: ReadingRules.written(token),
                            language: reading.language,
                            size: size,
                            selected: index == reading.selectedTokenIndex,
                            uncertain: ReadingRules.hasUncertainVowels(token),
                            link: link(of: index, current)
                        )
                    }
                    .buttonStyle(.plain)
                    .accessibilityAddTraits(index == reading.selectedTokenIndex ? .isSelected : [])
                }
            }
            .environment(\.layoutDirection, .leftToRight)
            Text(reading.currentRole)
                .foregroundColor(ReadingColor.link)
                .fixedSize(horizontal: false, vertical: true)
                .padding(.horizontal, 6)
                .padding(.vertical, 4)
        }
        .padding(.horizontal, ReadingLayout.margin - 6)
        .padding(.vertical, 8)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(ReadingColor.panel)
    }

    private func link(of index: Int, _ current: DependencyArc?) -> WordLink? {
        if index == reading.selectedTokenIndex { return nil }
        if let current, !current.isRoot, current.headIndex == index { return .head }
        let belongs = reading.arcs.contains {
            $0.dependentIndex == index && !$0.isRoot && $0.headIndex == reading.selectedTokenIndex
        }
        return belongs ? .dependent : nil
    }
}

/// How a word is linked to the current one: `head` is what it belongs to,
/// a `dependent` belongs to it.
enum WordLink { case head, dependent }

/// A word of the sentence: filled when current, a solid line under its head,
/// dots under its dependents.
struct SentenceWord: View {
    let text: String
    let language: Language
    let size: CGFloat
    var selected = false
    var uncertain = false
    var link: WordLink?

    var body: some View {
        ScriptText(text, language, size)
            .foregroundColor(selected ? ReadingColor.onCurrent : uncertain ? ReadingColor.quiet : ReadingColor.text)
            .accessibilityHint(uncertain ? ReadingRules.uncertainVowels : "")
            .padding(.horizontal, 6)
            .frame(minHeight: ReadingLayout.target)
            .background(RoundedRectangle(cornerRadius: 6).fill(selected ? ReadingColor.current : .clear))
            .overlay(alignment: .bottom) {
                if let link {
                    Underline()
                        .stroke(
                            ReadingColor.link,
                            style: StrokeStyle(lineWidth: 2, dash: link == .dependent ? [2, 3] : [])
                        )
                        .frame(height: 2)
                        .padding(.horizontal, 6)
                        .padding(.bottom, 3)
                }
            }
            .contentShape(Rectangle())
    }
}

private struct Underline: Shape {
    func path(in rect: CGRect) -> Path {
        Path { path in
            path.move(to: CGPoint(x: rect.minX, y: rect.midY))
            path.addLine(to: CGPoint(x: rect.maxX, y: rect.midY))
        }
    }
}

struct LabelledForm: View {
    let label: String
    let value: String
    let language: Language

    var body: some View {
        HStack(spacing: 6) {
            Text(label).foregroundColor(ReadingColor.quiet)
            ScriptText(value, language, 20, weight: .bold)
        }
        .accessibilityElement(children: .combine)
    }
}

struct PartCell: View {
    let part: WordPart
    let language: Language

    var body: some View {
        VStack(spacing: 2) {
            ScriptText(part.text, language, 23)
            Text(partLabel(gloss: part.gloss))
                .readingFont(14)
                .foregroundColor(ReadingColor.quiet)
                .lineLimit(1)
        }
        .padding(.horizontal, 6)
        .padding(.top, 8)
        .frame(minWidth: 52)
        .overlay(alignment: .top) { Rectangle().fill(line).frame(height: 3) }
        .accessibilityElement(children: .combine)
    }

    private var line: Color {
        switch part.kind {
        case .core: return ReadingColor.current
        case .affix: return ReadingColor.link
        case .link: return ReadingColor.outline
        }
    }
}

/// Medieval dictionaries on the word's root. The articles are long, so each opens on demand.
private struct ClassicalSection: View {
    let root: String
    let articles: Result<[ClassicalArticle], Error>
    @Binding var open: String?

    var body: some View {
        switch articles {
        case .failure(let error):
            ReadingSection("Classical dictionaries") {
                Text("These couldn’t be opened: \(String(describing: error))").foregroundColor(ReadingColor.quiet)
            }
        case .success(let articles) where !articles.isEmpty:
            ReadingSection("Classical dictionaries") {
                (Text("In Arabic, on the root ") + .script(root, .ar)).foregroundColor(ReadingColor.quiet)
                VStack(alignment: .leading, spacing: 0) {
                    ForEach(articles, id: \.title) { article in
                        row(article)
                        if open == article.title { text(of: article) }
                        ReadingRule()
                    }
                }
            }
        case .success:
            EmptyView()
        }
    }

    private func row(_ article: ClassicalArticle) -> some View {
        let isOpen = open == article.title
        return Button { open = isOpen ? nil : article.title } label: {
            HStack(spacing: 12) {
                VStack(alignment: .leading, spacing: 0) {
                    Text(article.title).readingFont(16, .semibold).foregroundColor(ReadingColor.link)
                    Text(article.author).readingFont(14).foregroundColor(ReadingColor.quiet)
                }
                Spacer(minLength: 0)
                Text(isOpen ? "Hide" : "Read").foregroundColor(ReadingColor.link)
            }
            .padding(.vertical, 6)
            .frame(minHeight: ReadingLayout.target)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityValue(isOpen ? "Open" : "Closed")
    }

    private func text(of article: ClassicalArticle) -> some View {
        VStack(alignment: .leading, spacing: 0) {
            ForEach(Array(article.text.split(separator: "\n").enumerated()), id: \.offset) { _, line in
                ScriptText(String(line), .ar, 19)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .environment(\.layoutDirection, .rightToLeft)
        .fixedSize(horizontal: false, vertical: true)
        .textSelection(.enabled)
        .padding(.bottom, 14)
    }
}

private struct OtherReadingRow: View {
    let other: OtherReading
    let onSelect: () -> Void

    var body: some View {
        VStack(spacing: 0) {
            Button(action: onSelect) {
                HStack(spacing: 12) {
                    ScriptText(ReadingRules.headword(other.parse), other.parse.language, 19)
                    VStack(alignment: .leading, spacing: 0) {
                        Text(BiDiFormatting.isolate(other.parse.gloss)).lineLimit(2)
                        Text(other.detail).readingFont(14).foregroundColor(ReadingColor.quiet)
                    }
                    Spacer(minLength: 0)
                }
                .padding(.vertical, 6)
                .frame(minHeight: ReadingLayout.target)
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            ReadingRule()
        }
    }
}

/// Every word under the word it belongs to; mirrored for right-to-left languages.
private struct SentenceOutlineView: View {
    let reading: Reading
    let onSelect: (Int) -> Void
    let onOpen: (Int) -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            if !reading.phrases.isEmpty {
                PhraseMap(reading: reading, onSelect: onSelect)
                Text("Word by word").readingFont(16, .semibold).padding(.top, 8)
            }
            VStack(spacing: 0) {
                ForEach(
                    ReadingRules.outline(tokenCount: reading.tokens.count, arcs: reading.arcs),
                    id: \.tokenIndex
                ) { row in
                    Button { onOpen(row.tokenIndex) } label: { line(row) }.buttonStyle(.plain)
                }
            }
            .environment(\.layoutDirection, BiDiFormatting.layoutDirection(for: reading.language))
            if reading.tokens.contains(where: { $0.vocalization != nil }) {
                Text(ReadingRules.vowelCaution)
                    .foregroundColor(ReadingColor.quiet)
                    .fixedSize(horizontal: false, vertical: true)
            }
            if !reading.arcs.isEmpty {
                Text(DependencyArcs.caution)
                    .foregroundColor(ReadingColor.quiet)
                    .fixedSize(horizontal: false, vertical: true)
            }
        }
        .padding(.horizontal, ReadingLayout.margin)
        .padding(.vertical, 12)
    }

    private func line(_ row: OutlineRow) -> some View {
        let token = reading.tokens[row.tokenIndex]
        let parse = token.parses.first
        let detail = row.arc.map(reading.roleLine) ?? parse.map(ReadingRules.form)
        return HStack(spacing: 12) {
            Rectangle()
                .fill(row.depth > 0 ? ReadingColor.outline : .clear)
                .frame(width: 2)
            ScriptText(ReadingRules.written(token), reading.language, 20)
                .foregroundColor(
                    row.tokenIndex == reading.selectedTokenIndex ? ReadingColor.current : ReadingColor.text
                )
                .layoutPriority(1)
            VStack(alignment: .leading, spacing: 0) {
                Text(parse.map { BiDiFormatting.isolate($0.gloss) } ?? "No entry").lineLimit(1)
                if let detail {
                    Text(detail).readingFont(14).foregroundColor(ReadingColor.link)
                }
                if ReadingRules.hasUncertainVowels(token) {
                    Text(ReadingRules.uncertainVowels).readingFont(14).foregroundColor(ReadingColor.quiet)
                }
            }
            .padding(.vertical, 6)
            Spacer(minLength: 0)
        }
        .frame(minHeight: ReadingLayout.target)
        .fixedSize(horizontal: false, vertical: true)
        .padding(.leading, CGFloat(min(row.depth, 6)) * 20)
        .contentShape(Rectangle())
    }
}

/// Who does what: a line per clause, each phrase tinted by its role with the role's name
/// below. The stroke under a phrase differs too, so colour is never the only sign.
private struct PhraseMap: View {
    let reading: Reading
    let onSelect: (Int) -> Void

    var body: some View {
        let rightToLeft = BiDiFormatting.isRTL(reading.language)
        VStack(alignment: .leading, spacing: 12) {
            ForEach(Array(ReadingRules.clauseLines(reading.phrases).enumerated()), id: \.offset) { _, line in
                VStack(alignment: .leading, spacing: 4) {
                    Text(line.caption).readingFont(14).foregroundColor(ReadingColor.quiet)
                    FlowLayout(spacing: 8, isRightToLeft: rightToLeft) {
                        ForEach(line.phrases, id: \.firstToken) { phrase($0, rightToLeft) }
                    }
                    .environment(\.layoutDirection, .leftToRight)
                }
                .padding(.leading, CGFloat(min(line.depth, 3)) * 20)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .environment(\.layoutDirection, BiDiFormatting.layoutDirection(for: reading.language))
    }

    private func phrase(_ phrase: Phrase, _ rightToLeft: Bool) -> some View {
        let colors = ReadingColor.role(phrase.role)
        let words = Int(phrase.firstToken)...Int(phrase.lastToken)
        return VStack(alignment: rightToLeft ? .trailing : .leading, spacing: 2) {
            VStack(spacing: 0) {
                FlowLayout(spacing: 0, isRightToLeft: rightToLeft) {
                    ForEach(words.filter(reading.tokens.indices.contains), id: \.self) { index in
                        Button { onSelect(index) } label: {
                            SentenceWord(
                                text: ReadingRules.written(reading.tokens[index]),
                                language: reading.language,
                                size: 21,
                                selected: index == reading.selectedTokenIndex,
                                uncertain: ReadingRules.hasUncertainVowels(reading.tokens[index])
                            )
                        }
                        .buttonStyle(.plain)
                        .accessibilityAddTraits(index == reading.selectedTokenIndex ? .isSelected : [])
                    }
                }
                .background(colors.tint)
                RoleStroke(role: phrase.role).foregroundColor(colors.ink)
            }
            .fixedSize(horizontal: false, vertical: true)
            Text(phrase.label).readingFont(14, .semibold).foregroundColor(colors.ink)
        }
        .accessibilityElement(children: .contain)
        .accessibilityLabel(phrase.label)
    }
}

/// Thick for the verb, double for an object, dots for a circumstance, thin for a connector.
private struct RoleStroke: View {
    let role: PhraseRole

    var body: some View {
        Canvas { context, size in
            func line(_ y: CGFloat, _ width: CGFloat, dash: [CGFloat] = []) {
                var path = Path()
                path.move(to: CGPoint(x: width / 2, y: y))
                path.addLine(to: CGPoint(x: size.width - width / 2, y: y))
                let style = StrokeStyle(lineWidth: width, lineCap: dash.isEmpty ? .butt : .round, dash: dash)
                context.stroke(path, with: .foreground, style: style)
            }
            switch role {
            case .subject: line(1.5, 3)
            case .predicate: line(3, 6)
            case .object: line(1, 2); line(5, 2)
            case .detail: line(2, 3.5, dash: [0.1, 7])
            case .connector: line(0.5, 1)
            }
        }
        .frame(height: 6)
        .accessibilityHidden(true)
    }
}

/// A sample sentence to start from.
public struct LiteraryDemoRow: View {
    private let demo: LiteraryDemo
    private let onSelect: () -> Void

    public init(demo: LiteraryDemo, onSelect: @escaping () -> Void) {
        self.demo = demo
        self.onSelect = onSelect
    }

    public var body: some View {
        VStack(spacing: 0) {
            Button(action: onSelect) {
                VStack(alignment: .leading, spacing: 2) {
                    ScriptText(demo.text, demo.language, 19)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .environment(\.layoutDirection, BiDiFormatting.layoutDirection(for: demo.language))
                    Text(demo.author).readingFont(14).foregroundColor(ReadingColor.quiet)
                }
                .multilineTextAlignment(.leading)
                .padding(.vertical, 10)
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            ReadingRule()
        }
        .padding(.horizontal, ReadingLayout.margin)
    }
}
