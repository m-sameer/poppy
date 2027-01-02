import PoppyBridge
import SwiftUI

/// Collapsible list of external dictionary results rendered directly under the word reading.
/// Shared by macOS and iOS (`apps/ios/Sources/PoppyCore/Reading/DictionarySection.swift`).
public struct DictionarySection: View {
    public let results: [DictionaryResult]
    public let errorMessage: String?
    public let onCopyCitation: (DictionaryResult, DictionaryEntry) -> Void
    @State private var openDictionaryId: String? = nil
    @State private var copiedKey: String? = nil
    /// Long articles the reader asked to see in full.
    @State private var unfolded: Set<String> = []
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    public init(
        results: [DictionaryResult],
        errorMessage: String? = nil,
        initiallyOpen: String? = nil,
        onCopyCitation: @escaping (DictionaryResult, DictionaryEntry) -> Void = { _, _ in }
    ) {
        self.results = results
        self.errorMessage = errorMessage
        self.onCopyCitation = onCopyCitation
        _openDictionaryId = State(initialValue: initiallyOpen)
    }

    public var body: some View {
        if let errorMessage, !errorMessage.isEmpty {
            VStack(alignment: .leading, spacing: 6) {
                Text("Dictionaries")
                    .readingFont(16, .semibold)
                    .accessibilityAddTraits(.isHeader)
                Text("Dictionaries couldn’t be searched: \(errorMessage)")
                    .foregroundColor(ReadingColor.quiet)
                    .fixedSize(horizontal: false, vertical: true)
            }
        } else if !results.isEmpty {
            VStack(alignment: .leading, spacing: 10) {
                Text("Dictionaries")
                    .readingFont(16, .semibold)
                    .accessibilityAddTraits(.isHeader)
                VStack(spacing: 0) {
                    ForEach(results, id: \.dictionary.id) { item in
                        let isOpen = openDictionaryId == item.dictionary.id
                        ReadingRule()
                        VStack(alignment: .leading, spacing: 8) {
                            Button {
                                let toggle = { openDictionaryId = isOpen ? nil : item.dictionary.id }
                                if reduceMotion { toggle() } else { withAnimation(.easeInOut(duration: 0.16), toggle) }
                            } label: {
                                HStack(alignment: .firstTextBaseline, spacing: 10) {
                                    VStack(alignment: .leading, spacing: 2) {
                                        Text(item.dictionary.meta.title)
                                            .readingFont(15, .semibold)
                                            .foregroundColor(ReadingColor.link)
                                        if !item.preview.isEmpty && !isOpen {
                                            DictionaryText([DictRun(text: item.preview, style: .plain, studied: false)], size: 14)
                                                .foregroundColor(ReadingColor.quiet)
                                                .lineLimit(1)
                                        }
                                    }
                                    Spacer(minLength: 0)
                                    Text(isOpen ? "Hide" : "Read")
                                        .readingFont(14, .semibold)
                                        .foregroundColor(ReadingColor.link)
                                }
                                .frame(minHeight: ReadingLayout.target)
                                .contentShape(Rectangle())
                            }
                            .buttonStyle(.plain)
                            .accessibilityElement(children: .combine)
                            .accessibilityLabel("\(item.dictionary.meta.title), \(item.preview)")
                            .accessibilityValue(isOpen ? "Open" : "Closed")

                            if isOpen {
                                ForEach(Array(item.entries.enumerated()), id: \.offset) { _, entry in
                                    entryBody(entry, result: item)
                                }
                            }
                        }
                        .padding(.vertical, 6)
                    }
                    ReadingRule()
                }
            }
            .onChange(of: results.map(\.dictionary.id)) { _ in
                if let id = openDictionaryId, !results.contains(where: { $0.dictionary.id == id }) {
                    openDictionaryId = nil
                }
            }
        }
    }

    @ViewBuilder
    private func entryBody(_ entry: DictionaryEntry, result: DictionaryResult) -> some View {
        let key = "\(result.dictionary.id)|\(entry.headword)|\(entry.sourceId ?? "")"
        let arabic = entry.blocks.first.map { DictionaryText.isArabic($0.runs) } ?? false
        let shown = unfolded.contains(key) ? entry.blocks.count : Self.openingBlocks(entry.blocks)
        VStack(alignment: .leading, spacing: 6) {
            HStack(alignment: .firstTextBaseline, spacing: 8) {
                if result.dictionary.meta.language == .ar {
                    DictionaryText([DictRun(text: entry.headword, style: .bold, studied: true)], size: 19)
                } else {
                    ScriptText(entry.headword, result.dictionary.meta.language, 19, weight: .bold)
                }
                if let wc = entry.wordClass, !wc.isEmpty {
                    Text(wc)
                        .font(.system(size: 13))
                        .foregroundColor(ReadingColor.quiet)
                }
            }
            .environment(\.layoutDirection, .leftToRight)
            .frame(maxWidth: .infinity, alignment: arabic ? .trailing : .leading)

            ForEach(Array(entry.blocks.prefix(shown).enumerated()), id: \.offset) { bIdx, block in
                blockView(block, index: bIdx + 1)
            }
            if shown < entry.blocks.count {
                Button("Show the rest") { unfolded.insert(key) }
                    .buttonStyle(.plain)
                    .readingFont(14, .semibold)
                    .foregroundColor(ReadingColor.link)
                    .frame(minHeight: ReadingLayout.target)
            }

            HStack(alignment: .center, spacing: 10) {
                let metaLine = [result.dictionary.meta.edition, result.dictionary.meta.license]
                    .compactMap { $0 }
                    .filter { !$0.isEmpty }
                    .joined(separator: " · ")
                if !metaLine.isEmpty {
                    Text(metaLine)
                        .font(.system(size: 12))
                        .foregroundColor(ReadingColor.quiet)
                }
                Spacer(minLength: 0)
                let isCopied = copiedKey == key
                Button {
                    onCopyCitation(result, entry)
                    copiedKey = key
                    Task { @MainActor in
                        try? await Task.sleep(nanoseconds: 1_500_000_000)
                        if copiedKey == key { copiedKey = nil }
                    }
                } label: {
                    Text(isCopied ? "Copied ✓" : "Copy citation")
                        .font(.system(size: 12, weight: .semibold))
                        .foregroundColor(isCopied ? Color.green : ReadingColor.link)
                }
                .buttonStyle(.plain)
            }
            .padding(.top, 2)
        }
        .padding(.bottom, 8)
        .textSelection(.enabled)
    }

    @ViewBuilder
    private func blockView(_ block: DictBlock, index: Int) -> some View {
        let arabic = DictionaryText.isArabic(block.runs)
        let rendered = DictionaryText(block.runs)
            .multilineTextAlignment(arabic ? .trailing : .leading)
        switch block.kind {
        // Paragraphs of an Arabic dictionary are running text: numbers would be ours, not the author's.
        case _ where arabic && block.number == nil:
            rendered
                .fixedSize(horizontal: false, vertical: true)
                .frame(maxWidth: .infinity, alignment: .trailing)
                .environment(\.layoutDirection, .leftToRight)
        case .sense:
            HStack(alignment: .firstTextBaseline, spacing: 6) {
                Text("\(block.number ?? "\(index)").")
                    .font(.system(size: 13, weight: .semibold))
                    .foregroundColor(ReadingColor.quiet)
                rendered
                    .fixedSize(horizontal: false, vertical: true)
            }
        case .example:
            rendered
                .foregroundColor(ReadingColor.quiet)
                .padding(.leading, 16)
                .fixedSize(horizontal: false, vertical: true)
        case .note:
            rendered
                .foregroundColor(ReadingColor.quiet)
                .fixedSize(horizontal: false, vertical: true)
        case .text:
            rendered
                .fixedSize(horizontal: false, vertical: true)
        }
    }

    /// How many blocks to show at first. Some articles of Tāj al-ʿArūs fill thirty pages.
    public static func openingBlocks(_ blocks: [DictBlock]) -> Int {
        var letters = 0
        for (index, block) in blocks.enumerated() {
            letters += block.runs.reduce(0) { $0 + $1.text.count }
            // A few more lines are not worth a button.
            if letters > 2500 && blocks.count - index > 4 { return index + 1 }
        }
        return blocks.count
    }

    /// Pure string helper for testing BiDi isolation of studied runs.
    public static func isolatedRunText(_ run: DictRun) -> String {
        run.studied ? BiDiFormatting.isolate(run.text) : run.text
    }
}

/// Text of a dictionary entry. Arabic is set in Amiri, whatever font the reader chose for
/// sentences: these texts bring their own vowels, which Tashkeel Kitab would add to.
public struct DictionaryText: View {
    @ScaledMetric private var unit: CGFloat = 1
    let runs: [DictRun]
    let size: CGFloat

    public init(_ runs: [DictRun], size: CGFloat = 16) {
        self.runs = runs
        self.size = size
    }

    public var body: some View {
        let points = size * unit * ReadingType.platformScale
        Self.pieces(runs).reduce(Text("")) { text, piece in
            // Amiri draws its letters smaller than the system font, and has no italic.
            var part = Text(piece.text).font(
                piece.arabic ? .custom("Amiri", fixedSize: points * 1.3) : .system(size: points)
            )
            if piece.style == .bold { part = part.bold() }
            if piece.style == .italic && !piece.arabic { part = part.italic() }
            return text + part
        }
    }

    public struct Piece: Equatable {
        public var text: String
        public let arabic: Bool
        public let style: DictRunStyle
    }

    /// The text cut where its script changes. Arabic inside other text, and every run the
    /// dictionary marks as its studied language, is isolated so that it cannot reorder its
    /// neighbours. Mostly Arabic text is one right-to-left paragraph, Latin words included.
    public static func pieces(_ runs: [DictRun]) -> [Piece] {
        let paragraph = isArabic(runs)
        var found = runs.flatMap { run -> [Piece] in
            let cut = scripts(run.text).map { Piece(text: $0.text, arabic: $0.arabic, style: run.style) }
            return paragraph ? cut : cut.map { piece in
                var piece = piece
                if piece.arabic || (run.studied && cut.count == 1) { piece.text = BiDiFormatting.isolate(piece.text) }
                return piece
            }
        }
        if paragraph, !found.isEmpty {
            // The mark decides the direction even when a Latin word comes first.
            found[0].text = BiDiFormatting.fsi + "\u{200F}" + found[0].text
            found[found.count - 1].text += BiDiFormatting.pdi
        }
        return found
    }

    private static func scripts(_ text: String) -> [(text: String, arabic: Bool)] {
        var found: [(text: String, arabic: Bool)] = []
        /// Spaces, digits and punctuation after Arabic: part of it only if more Arabic follows.
        var pending = ""
        for character in text {
            let arabic = character.unicodeScalars.contains(where: isArabicLetter)
            if !arabic, found.last?.arabic == true, !character.isLetter {
                pending.append(character)
            } else if let last = found.last, last.arabic == arabic {
                found[found.count - 1].text += pending + String(character)
                pending = ""
            } else {
                found.append((pending + String(character), arabic))
                pending = ""
            }
        }
        if !pending.isEmpty { found.append((pending, false)) }
        return found
    }

    /// Whether the text is mostly Arabic, and so is read from the right.
    public static func isArabic(_ runs: [DictRun]) -> Bool {
        var arabic = 0
        var other = 0
        for scalar in runs.lazy.flatMap(\.text.unicodeScalars).prefix(400) where scalar.properties.isAlphabetic {
            if isArabicLetter(scalar) { arabic += 1 } else { other += 1 }
        }
        return arabic > 2 * other
    }

    private static func isArabicLetter(_ scalar: Unicode.Scalar) -> Bool {
        switch scalar.value {
        case 0x0621...0x065F, 0x0670...0x06D3, 0x06D6...0x06ED, 0x0750...0x077F, 0xFB50...0xFDFF, 0xFE70...0xFEFC: return true
        default: return false
        }
    }
}
