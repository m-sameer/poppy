import PoppyBridge
import SwiftUI

/// Observable state driving `PopupContentView`.
public final class PopupViewModel: ObservableObject {
    public enum Status: Equatable {
        case idle
        case loading(surface: String)
        case loaded(AnalysisResponse)
        case error(title: String, detail: String, showAccessibilityAction: Bool)
    }

    @Published public var status: Status = .idle
    @Published public var selectedParseIndex: Int = 0
    @Published public var isPinned: Bool = false

    /// Sentence ribbon state (populated asynchronously after a contextual
    /// lookup; empty for context-free lookups).
    @Published public var sentenceTokens: [TokenAnalysis] = []
    @Published public var sentenceArcs: [DependencyArc] = []
    @Published public var selectedTokenIndex: Int = 0
    @Published public var sentenceText: String = ""
    /// Set when the ribbon was attached for a multi-word selection: the
    /// word list must stay visible regardless of the "Show Sentence Ribbon"
    /// setting and even when the selected token has no parses.
    @Published public var ribbonForced: Bool = false

    private var baseLanguageCandidates: [LanguageScore] = []
    private var baseElapsedUs: UInt64 = 0

    public var onTogglePin: ((Bool) -> Void)?
    public var onDismiss: (() -> Void)?
    /// Called when displayed content height changes after first show
    /// (ribbon attach, token switch) so the panel can refit its frame.
    public var onResize: (() -> Void)?
    public var onOpenAccessibilitySettings: (() -> Void)?
    public var onOpenGuide: (() -> Void)?
    public var onOpenSettings: (() -> Void)?

    public init(status: Status = .idle) {
        self.status = status
    }

    public func present(_ response: AnalysisResponse) {
        self.selectedParseIndex = 0
        self.sentenceTokens = []
        self.sentenceArcs = []
        self.selectedTokenIndex = 0
        self.sentenceText = ""
        self.ribbonForced = false
        self.baseLanguageCandidates = response.languageCandidates
        self.baseElapsedUs = response.elapsedUs
        self.status = .loaded(response)
    }

    /// Attaches asynchronously fetched sentence tokens (ribbon) to the
    /// already-presented single-word response, preselecting the token that
    /// was originally looked up. A `forced` ribbon (multi-word selection)
    /// stays visible regardless of the "Show Sentence Ribbon" setting.
    public func attachSentence(
        _ sentence: SentenceAnalysisResponse,
        selectedSurface: String,
        forced: Bool = false
    ) {
        sentenceTokens = sentence.tokens
        sentenceArcs = DependencyArcs.build(
            tokens: sentence.tokens,
            sentences: sentence.sentences
        )
        sentenceText = sentence.text
        selectedTokenIndex =
            sentence.tokens.firstIndex(where: {
                $0.surface == selectedSurface || $0.normalizedSurface == selectedSurface
            }) ?? 0
        ribbonForced = forced
        onResize?()
    }

    /// Swaps the displayed response to the tapped ribbon token's parses.
    public func selectToken(at index: Int) {
        guard sentenceTokens.indices.contains(index) else { return }
        selectedTokenIndex = index
        let token = sentenceTokens[index]
        selectedParseIndex = 0
        status = .loaded(
            AnalysisResponse(
                querySurface: token.surface,
                normalizedSurface: token.normalizedSurface,
                detectedScript: token.detectedScript,
                languageCandidates: baseLanguageCandidates,
                parses: token.parses,
                elapsedUs: baseElapsedUs
            )
        )
        onResize?()
    }

    public func presentError(title: String, detail: String, showAccessibilityAction: Bool = false) {
        sentenceTokens = []
        sentenceArcs = []
        selectedTokenIndex = 0
        sentenceText = ""
        ribbonForced = false
        self.status = .error(
            title: title,
            detail: detail,
            showAccessibilityAction: showAccessibilityAction
        )
    }

    public func togglePin() {
        isPinned.toggle()
        onTogglePin?(isPinned)
    }

    /// Selects a ranked parse by index, clamped to the loaded parses.
    /// No-op (stays at 0) when nothing is loaded.
    public func selectParse(at index: Int) {
        guard case .loaded(let response) = status, !response.parses.isEmpty else {
            selectedParseIndex = 0
            return
        }
        selectedParseIndex = min(max(0, index), response.parses.count - 1)
    }

    /// Advances to the next ranked parse, wrapping from last to first.
    public func selectNextParse() {
        guard case .loaded(let response) = status, !response.parses.isEmpty else { return }
        selectParse(at: (selectedParseIndex + 1) % response.parses.count)
    }

    /// Goes back to the previous ranked parse, wrapping from first to last.
    public func selectPreviousParse() {
        guard case .loaded(let response) = status, !response.parses.isEmpty else { return }
        selectParse(at: (selectedParseIndex - 1 + response.parses.count) % response.parses.count)
    }
}

/// Minimal wrapping layout (rows wrap when they exceed the proposed
/// width, optionally right-to-left). Shared by the ranked-parse switcher,
/// morpheme chip bar, UniMorph tag row, and sentence ribbon: horizontal
/// scrollers nested inside the vertical body scroller do not reliably
/// scroll on macOS, so the popup contains no horizontal scrolling at all.
struct FlowLayout: Layout {
    var spacing: CGFloat = 6
    var isRightToLeft: Bool = false

    private func wrappedRows(maxWidth: CGFloat, subviews: Subviews) -> [[CGSize]] {
        var rows: [[CGSize]] = []
        var current: [CGSize] = []
        var currentWidth: CGFloat = 0
        for subview in subviews {
            let size = subview.sizeThatFits(.unspecified)
            let needed = current.isEmpty ? size.width : currentWidth + spacing + size.width
            if !current.isEmpty && needed > maxWidth {
                rows.append(current)
                current = [size]
                currentWidth = size.width
            } else {
                current.append(size)
                currentWidth = needed
            }
        }
        if !current.isEmpty {
            rows.append(current)
        }
        return rows
    }

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout Void) -> CGSize {
        let rows = wrappedRows(maxWidth: proposal.width ?? .infinity, subviews: subviews)
        let rowHeights: [CGFloat] = rows.map { row in
            let tallest: CGFloat = row.map(\.height).max() ?? 0
            return tallest
        }
        let vSpacing: CGFloat = rows.isEmpty ? 0 : spacing * CGFloat(rows.count - 1)
        let height = rowHeights.reduce(0, +) + vSpacing
        let rowWidths: [CGFloat] = rows.map { row in
            let sum: CGFloat = row.map(\.width).reduce(0, +)
            let hSpacing: CGFloat = spacing * CGFloat(max(0, row.count - 1))
            return sum + hSpacing
        }
        let widestRow: CGFloat = rowWidths.max() ?? 0
        return CGSize(width: proposal.width ?? widestRow, height: height)
    }

    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout Void) {
        let rows = wrappedRows(maxWidth: bounds.width, subviews: subviews)
        var y = bounds.minY
        var index = 0
        for row in rows {
            let rowHeight = row.map(\.height).max() ?? 0
            var x = isRightToLeft ? bounds.maxX : bounds.minX
            for size in row {
                let centeredY = y + (rowHeight - size.height) / 2
                if isRightToLeft {
                    x -= size.width
                    subviews[index].place(at: CGPoint(x: x, y: centeredY), proposal: ProposedViewSize(size))
                    x -= spacing
                } else {
                    subviews[index].place(at: CGPoint(x: x, y: centeredY), proposal: ProposedViewSize(size))
                    x += size.width + spacing
                }
                index += 1
            }
            y += rowHeight + spacing
        }
    }
}

/// Main SwiftUI view hosted inside `FloatingPanel` (`SPEC.md §8.1`, `§8.3`).
public struct PopupContentView: View {
    @ObservedObject public var viewModel: PopupViewModel
    @ObservedObject public var settings: PoppySettings

    public init(viewModel: PopupViewModel, settings: PoppySettings = PoppySettings()) {
        self.viewModel = viewModel
        self.settings = settings
    }

    public var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            headerBar

            Divider()

            // Scrollable body: long parses (etymology / literary examples)
            // scroll instead of being clipped at the panel's height cap.
            ScrollView(.vertical, showsIndicators: true) {
            switch viewModel.status {
            case .idle:
                Text("Select a word and press ⌘⇧D to analyze.")
                    .font(.callout)
                    .foregroundColor(.secondary)
                    .padding(.vertical, 8)

            case .loading(let surface):
                HStack(spacing: 8) {
                    ProgressView()
                        .controlSize(.small)
                    Text("Analyzing \(BiDiFormatting.isolate(surface))…")
                        .font(.callout)
                        .foregroundColor(.secondary)
                }
                .padding(.vertical, 8)

            case .error(let title, let detail, let showAccessibilityAction):
                VStack(alignment: .leading, spacing: 8) {
                    Label(title, systemImage: "exclamationmark.triangle.fill")
                        .font(.headline)
                        .foregroundColor(.orange)
                    Text(detail)
                        .font(.callout)
                        .foregroundColor(.secondary)
                        .fixedSize(horizontal: false, vertical: true)

                    if showAccessibilityAction {
                        Button("Open Accessibility Settings") {
                            viewModel.onOpenAccessibilitySettings?()
                        }
                        .buttonStyle(.borderedProminent)
                        .controlSize(.small)
                    }
                }
                .padding(.vertical, 4)

            case .loaded(let response):
                // The ribbon must survive OOV tokens: a selected word with
                // no parses is exactly when the other words need to stay
                // reachable, so it renders in both loaded branches.
                sentenceRibbon(response: response)

                if response.parses.isEmpty {
                    VStack(alignment: .leading, spacing: 6) {
                        Text("No morphological parses found")
                            .font(.headline)
                        Text("Normalized token: \(BiDiFormatting.isolate(response.normalizedSurface))")
                            .font(.callout)
                            .foregroundColor(.secondary)
                    }
                    .padding(.vertical, 6)
                } else {
                    loadedBody(response: response)
                }
            }
            }
            .frame(maxHeight: 520)
        }
        .padding(14)
        .frame(width: 480, alignment: .topLeading)
        .background(.regularMaterial)
    }

    // MARK: - Subviews

    @ViewBuilder
    private var headerBar: some View {
        HStack(alignment: .center, spacing: 8) {
            if case .loaded(let response) = viewModel.status {
                let topLang = currentParse(in: response)?.language ?? response.languageCandidates.first?.language
                Text(BiDiFormatting.isolate(response.querySurface))
                    .font(
                        topLang.map {
                            BiDiFormatting.surfaceFont(for: $0, size: 17, weight: .bold, surface: response.querySurface)
                        } ?? .system(size: 17, weight: .bold)
                    )
                    .lineLimit(1)

                if let lang = topLang {
                    Text(BiDiFormatting.languageBadgeCode(lang))
                        .font(.system(size: 10, weight: .bold, design: .rounded))
                        .padding(.horizontal, 6)
                        .padding(.vertical, 2)
                        .background(Capsule().fill(Color.accentColor.opacity(0.18)))
                        .foregroundColor(.accentColor)
                }

                Spacer()

                if settings.debugMode {
                    Text(formatLatency(response.elapsedUs))
                        .font(.system(size: 10, design: .monospaced))
                        .foregroundColor(.secondary)
                }
            } else {
                Text("Poppy")
                    .font(.headline)
                Spacer()
            }

            if let onOpenGuide = viewModel.onOpenGuide {
                Button(action: onOpenGuide) {
                    Image(systemName: "questionmark.circle")
                        .font(.system(size: 12))
                        .foregroundColor(.secondary)
                }
                .buttonStyle(.plain)
                .help("Quick Guide")
                .accessibilityLabel("Quick Guide")
            }

            if let onOpenSettings = viewModel.onOpenSettings {
                Button(action: onOpenSettings) {
                    Image(systemName: "gearshape")
                        .font(.system(size: 12))
                        .foregroundColor(.secondary)
                }
                .buttonStyle(.plain)
                .help("Settings")
                .accessibilityLabel("Settings")
            }

            Button(action: { viewModel.togglePin() }) {
                Image(systemName: viewModel.isPinned ? "pin.fill" : "pin")
                    .font(.system(size: 12))
                    .foregroundColor(viewModel.isPinned ? .accentColor : .secondary)
            }
            .buttonStyle(.plain)
            .help(viewModel.isPinned ? "Unpin popup" : "Pin popup")
            .accessibilityLabel(viewModel.isPinned ? "Unpin popup" : "Pin popup")

            Button(action: { viewModel.onDismiss?() }) {
                Image(systemName: "xmark.circle.fill")
                    .font(.system(size: 13))
                    .foregroundColor(.secondary)
            }
            .buttonStyle(.plain)
            .help("Dismiss (Esc)")
            .accessibilityLabel("Dismiss popup")
        }
    }

    /// Sentence token ribbon (contextual lookups only): click any word of
    /// the surrounding sentence to swap in its breakdown. Shown when the
    /// setting allows it or the ribbon was forced (multi-word selection).
    @ViewBuilder
    private func sentenceRibbon(response: AnalysisResponse) -> some View {
        if viewModel.sentenceTokens.count > 1,
           viewModel.ribbonForced || settings.showSentenceRibbon
        {
            let language: Language? =
                currentParse(in: response)?.language
                    ?? response.languageCandidates.first?.language
            if let language {
                SentenceTokenRibbon(
                    tokens: viewModel.sentenceTokens,
                    arcs: viewModel.sentenceArcs,
                    selectedIndex: viewModel.selectedTokenIndex,
                    language: language,
                    sentenceText: viewModel.sentenceText,
                    onSelectToken: { viewModel.selectToken(at: $0) }
                )
            }
        }
    }

    @ViewBuilder
    private func loadedBody(response: AnalysisResponse) -> some View {
        let parses = response.parses
        let safeIndex = min(max(0, viewModel.selectedParseIndex), parses.count - 1)
        let active = parses[safeIndex]

        // Ranked parse switcher when multiple candidates exist. Wraps to
        // multiple rows (no horizontal scrolling needed); ←/→ and ⌘1–⌘9
        // keyboard shortcuts are attached below.
        if parses.count > 1 {
            FlowLayout(spacing: 6) {
                ForEach(Array(parses.enumerated()), id: \.offset) { index, parse in
                    let isSelected = index == safeIndex
                    Button(action: { viewModel.selectParse(at: index) }) {
                        HStack(spacing: 4) {
                            if settings.debugMode {
                                Text("#\(parse.rank)")
                                    .font(.system(size: 10, weight: .bold, design: .monospaced))
                            }
                            Text(BiDiFormatting.isolate(parse.lemma))
                                .font(.system(size: 12, weight: isSelected ? .semibold : .regular))
                            Text(posShortName(parse.pos))
                                .font(.system(size: 9, weight: .medium))
                                .foregroundColor(isSelected ? .white.opacity(0.85) : .secondary)
                        }
                        .padding(.horizontal, 8)
                        .padding(.vertical, 4)
                        .background(
                            RoundedRectangle(cornerRadius: 6, style: .continuous)
                                .fill(isSelected ? Color.accentColor : Color.primary.opacity(0.07))
                        )
                        .foregroundColor(isSelected ? .white : .primary)
                    }
                    .buttonStyle(.plain)
                }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .background {
                parseKeyboardShortcuts(count: parses.count)
            }
        }

        // Lemma + POS + Gloss section.
        VStack(alignment: .leading, spacing: 4) {
            HStack(alignment: .firstTextBaseline, spacing: 8) {
                Text(BiDiFormatting.isolate(active.lemma))
                    .font(BiDiFormatting.surfaceFont(for: active.language, size: 18, weight: .bold, surface: active.lemma))

                if let unvoc = active.lemmaUnvocalized, !unvoc.isEmpty, unvoc != active.lemma {
                    Text("(\(BiDiFormatting.isolate(unvoc)))")
                        .font(BiDiFormatting.surfaceFont(for: active.language, size: 13, weight: .regular, surface: unvoc))
                        .foregroundColor(.secondary)
                }

                Text(posShortName(active.pos))
                    .font(.system(size: 10, weight: .semibold, design: .monospaced))
                    .padding(.horizontal, 6)
                    .padding(.vertical, 2)
                    .background(RoundedRectangle(cornerRadius: 4).fill(Color.secondary.opacity(0.16)))
                    .foregroundColor(.secondary)

                Spacer()

                if settings.debugMode {
                    Text(String(format: "%.0f%%", active.score * 100))
                        .font(.system(size: 10, weight: .medium, design: .monospaced))
                        .foregroundColor(.secondary)
                }
            }

            if !active.gloss.isEmpty {
                Text(active.gloss)
                    .font(.body)
                    .foregroundColor(.primary)
                    .fixedSize(horizontal: false, vertical: true)
            }
        }

        // BiDi-isolated morpheme chip bar.
        MorphemeChipBar(morphemes: active.morphemes, language: active.language)

        // UniMorph 4.0 feature tags (wrapping flow, no horizontal scroll).
        if settings.showUniMorphTags && !active.unimorphTags.isEmpty {
            FlowLayout(spacing: 4) {
                ForEach(active.unimorphTags, id: \.self) { tag in
                    Text(tag)
                        .font(.system(size: 10, weight: .medium, design: .monospaced))
                        .padding(.horizontal, 6)
                        .padding(.vertical, 2)
                        .background(
                            RoundedRectangle(cornerRadius: 4, style: .continuous)
                                .fill(Color.primary.opacity(0.07))
                        )
                        .foregroundColor(.secondary)
                }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
        }

        // Optional linguistic notes (e.g. broken plural, separable verb, compound breakdown).
        if let notes = active.notes, !notes.isEmpty {
            Text(notes)
                .font(.caption)
                .foregroundColor(.secondary)
                .fixedSize(horizontal: false, vertical: true)
        }

        if let reading = readingLine(active) {
            Text(reading)
                .font(.callout)
                .foregroundColor(.secondary)
                .textSelection(.enabled)
        }

        Text(evidenceLine(active))
            .font(.caption2)
            .foregroundColor(.secondary)
            .fixedSize(horizontal: false, vertical: true)

        // Offline etymology card (schema 1.1.0).
        if let etym = active.etymology {
            EtymologyCard(etymology: etym)
        }

        // Offline literary example / couplet / idiom card (schema 1.1.0).
        if let ex = active.literaryExamples.first {
            LiteraryExampleCard(example: ex, language: active.language)
        }
    }

    /// Plain-language support label plus source datasets (`SPEC.md §3.3`).
    private func evidenceLine(_ parse: CandidateParse) -> String {
        let label: String
        switch parse.evidence {
        case .attested: label = "Listed in the source"
        case .derived: label = "Built by rule from a listed word"
        case .conjectured: label = "Guess from the word’s parts"
        }
        return ([label] + parse.sources).joined(separator: " · ")
    }

    /// Vocalized form and romanization, isolated so mixed directions do not reorder.
    private func readingLine(_ parse: CandidateParse) -> String? {
        let parts = [parse.vocalized, parse.translit].compactMap { $0 }
        guard !parts.isEmpty else { return nil }
        return parts.map { "\u{2068}\($0)\u{2069}" }.joined(separator: " · ")
    }

    /// Invisible keyboard shortcuts (active while the panel is the key
    /// window, e.g. after clicking into it): ←/→ cycle ranked parses and
    /// ⌘1…⌘9 jump directly. Logical order (rank order) is used for every
    /// language, including RTL.
    @ViewBuilder
    private func parseKeyboardShortcuts(count: Int) -> some View {
        let digitKeys: [KeyEquivalent] = ["1", "2", "3", "4", "5", "6", "7", "8", "9"]
        ZStack {
            Button("") { viewModel.selectPreviousParse() }
                .keyboardShortcut(.leftArrow, modifiers: [])
            Button("") { viewModel.selectNextParse() }
                .keyboardShortcut(.rightArrow, modifiers: [])
            ForEach(1...min(9, count), id: \.self) { number in
                Button("") { viewModel.selectParse(at: number - 1) }
                    .keyboardShortcut(digitKeys[number - 1], modifiers: [.command])
            }
        }
        .frame(width: 0, height: 0)
        .opacity(0)
        .accessibilityHidden(true)
    }

    private func currentParse(in response: AnalysisResponse) -> CandidateParse? {
        guard !response.parses.isEmpty else { return nil }
        let idx = min(max(0, viewModel.selectedParseIndex), response.parses.count - 1)
        return response.parses[idx]
    }

    private func formatLatency(_ elapsedUs: UInt64) -> String {
        if elapsedUs < 1000 {
            return "\(elapsedUs) µs"
        }
        return String(format: "%.1f ms", Double(elapsedUs) / 1000.0)
    }

    private func posShortName(_ pos: PartOfSpeech) -> String {
        switch pos {
        case .noun: return "NOUN"
        case .verb: return "VERB"
        case .adj: return "ADJ"
        case .adv: return "ADV"
        case .pron: return "PRON"
        case .adp: return "ADP"
        case .conj: return "CONJ"
        case .part: return "PART"
        case .det: return "DET"
        case .num: return "NUM"
        case .propn: return "PROPN"
        case .intj: return "INTJ"
        case .aux: return "AUX"
        case .unknown: return "UNK"
        }
    }
}
