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
    @Published public var sentencePhrases: [Phrase] = []
    @Published public var selectedTokenIndex: Int = 0
    @Published public var sentenceText: String = ""
    /// Set when the ribbon was attached for a multi-word selection: the
    /// word list must stay visible regardless of the "Show Sentence Ribbon"
    /// setting and even when the selected token has no parses.
    @Published public var ribbonForced: Bool = false
    @Published public var sentenceLanguage: Language?
    @Published public var sentenceError: String?

    /// Which side of the reading is open; a new lookup starts on the word.
    @Published public var tab: ReadingTab = .word { didSet { if tab != oldValue { onResize?() } } }
    @Published public var showSources: Bool = false { didSet { if showSources != oldValue { onResize?() } } }
    @Published public var openArticle: String? { didSet { if openArticle != oldValue { onResize?() } } }
    /// Set by the app, which owns the engine.
    public var classicalArticles: (String) throws -> [ClassicalArticle] = { _ in [] }
    public var sarf: (CandidateParse) throws -> Sarf? = { _ in nil }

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
        self.sentencePhrases = []
        self.selectedTokenIndex = 0
        self.sentenceText = ""
        self.ribbonForced = false
        self.sentenceLanguage = nil
        self.sentenceError = nil
        self.tab = .word
        self.showSources = false
        self.openArticle = nil
        self.baseLanguageCandidates = response.languageCandidates
        self.baseElapsedUs = response.elapsedUs
        self.status = .loaded(response)
    }

    /// Attaches asynchronously fetched sentence tokens (ribbon) to the
    /// already-presented single-word response, preselecting the token that
    /// was originally looked up. A `forced` ribbon (multi-word selection)
    /// stays visible regardless of the "Show Sentence Ribbon" setting.
    ///
    /// The word is then shown as read in its sentence, exactly as clicking it
    /// would: looked up alone, German "Die" can win as English "die". A
    /// reading already picked by hand stays.
    public func attachSentence(
        _ sentence: SentenceAnalysisResponse,
        selectedSurface: String,
        cursorUtf16Offset: UInt32? = nil,
        forced: Bool = false
    ) {
        sentenceTokens = sentence.tokens
        sentencePhrases = sentence.phrases
        sentenceArcs = DependencyArcs.build(
            tokens: sentence.tokens,
            sentences: sentence.sentences
        )
        sentenceText = sentence.text
        sentenceLanguage = sentence.dominantLanguage
        ribbonForced = forced
        let match = DependencyArcs.tokenIndex(
            tokens: sentence.tokens,
            surface: selectedSurface,
            cursorUtf16Offset: cursorUtf16Offset
        )
        selectedTokenIndex = match ?? 0
        if let match, selectedParseIndex == 0 {
            selectToken(at: match)
        } else {
            onResize?()
        }
    }

    /// The sentence could not be analysed; the word stays, with the reason.
    public func presentSentenceError(_ detail: String) {
        sentenceError = detail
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

    /// What `ReadingView` draws for `response`.
    public func reading(_ response: AnalysisResponse, showSentence: Bool) -> Reading {
        Reading(
            response: response,
            selectedParseIndex: selectedParseIndex,
            tokens: showSentence ? sentenceTokens : [],
            arcs: showSentence ? sentenceArcs : [],
            phrases: showSentence ? sentencePhrases : [],
            selectedTokenIndex: selectedTokenIndex,
            sentenceLanguage: showSentence ? sentenceLanguage : nil
        )
    }

    public func presentError(title: String, detail: String, showAccessibilityAction: Bool = false) {
        sentenceTokens = []
        sentenceArcs = []
        sentencePhrases = []
        selectedTokenIndex = 0
        sentenceText = ""
        ribbonForced = false
        sentenceLanguage = nil
        sentenceError = nil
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
        tab = .word
        onResize?()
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

/// Main SwiftUI view hosted inside `FloatingPanel` (`SPEC.md §8.1`, `§8.3`).
public struct PopupContentView: View {
    @ObservedObject public var viewModel: PopupViewModel
    @ObservedObject public var settings: PoppySettings

    public init(viewModel: PopupViewModel, settings: PoppySettings = PoppySettings()) {
        self.viewModel = viewModel
        self.settings = settings
    }

    public var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            headerBar
            // Long readings scroll instead of being clipped at the panel's height cap.
            ScrollView(.vertical) { content }
                .frame(maxHeight: 580)
            if case .loaded(let response) = viewModel.status {
                let shown = viewModel.ribbonForced || settings.showSentenceRibbon
                SentenceDetails(
                    reading: viewModel.reading(response, showSentence: shown),
                    tab: viewModel.tab,
                    onSelectToken: { viewModel.selectToken(at: $0) }
                )
            }
        }
        .frame(width: 480, alignment: .topLeading)
        .background(ReadingColor.page)
    }

    @ViewBuilder
    private var content: some View {
        switch viewModel.status {
        case .idle:
            ReadingMessage("Look up a word or a sentence", "Select it in any app and press the Poppy shortcut.")

        case .loading(let surface):
            HStack(spacing: 8) {
                ProgressView().controlSize(.small)
                Text(BiDiFormatting.isolate(surface)).readingFont()
            }
            .padding(ReadingLayout.margin)
            .frame(maxWidth: .infinity, alignment: .leading)
            .accessibilityLabel("Looking up \(surface)")

        case .error(let title, let detail, let showAccessibilityAction):
            VStack(alignment: .leading, spacing: 0) {
                ReadingMessage(title, detail)
                if showAccessibilityAction {
                    Button("Open Accessibility Settings") {
                        viewModel.onOpenAccessibilitySettings?()
                    }
                    .buttonStyle(.borderedProminent)
                    .padding(.horizontal, ReadingLayout.margin)
                    .padding(.bottom, ReadingLayout.margin)
                }
            }

        case .loaded(let response):
            VStack(alignment: .leading, spacing: 0) {
                if let sentenceError = viewModel.sentenceError {
                    Text("The sentence couldn’t be analyzed: \(sentenceError)")
                        .readingFont()
                        .foregroundColor(ReadingColor.quiet)
                        .fixedSize(horizontal: false, vertical: true)
                        .padding(.horizontal, ReadingLayout.margin)
                        .padding(.top, 12)
                }
                ReadingView(
                    reading: viewModel.reading(
                        response,
                        showSentence: viewModel.ribbonForced || settings.showSentenceRibbon
                    ),
                    tab: $viewModel.tab,
                    showSources: $viewModel.showSources,
                    openArticle: $viewModel.openArticle,
                    showCodes: settings.showUniMorphTags,
                    showDiagnostics: settings.debugMode,
                    classicalArticles: viewModel.classicalArticles,
                    sarf: viewModel.sarf,
                    onSelectParse: { viewModel.selectParse(at: $0) },
                    onSelectToken: { viewModel.selectToken(at: $0) }
                )
            }
            .background {
                if response.parses.count > 1 {
                    parseKeyboardShortcuts(count: response.parses.count)
                }
            }
        }
    }

    // MARK: - Header

    private var headerBar: some View {
        HStack(spacing: 2) {
            Text(headerTitle)
                .readingFont(14)
                .foregroundColor(ReadingColor.quiet)
            Spacer()
            if let onOpenGuide = viewModel.onOpenGuide {
                headerButton("questionmark.circle", "Quick Guide", action: onOpenGuide)
            }
            if let onOpenSettings = viewModel.onOpenSettings {
                headerButton("gearshape", "Settings", action: onOpenSettings)
            }
            headerButton(
                viewModel.isPinned ? "pin.fill" : "pin",
                viewModel.isPinned ? "Unpin popup" : "Pin popup",
                active: viewModel.isPinned
            ) { viewModel.togglePin() }
            headerButton("xmark", "Close (Esc)") { viewModel.onDismiss?() }
        }
        .padding(.leading, ReadingLayout.margin)
        .padding(.trailing, 10)
        .padding(.top, 6)
        .background(ReadingColor.panel)
    }

    /// The language read, so a wrong guess is easy to spot.
    private var headerTitle: String {
        guard case .loaded(let response) = viewModel.status else { return "Poppy" }
        let language = viewModel.reading(response, showSentence: false).active?.language
            ?? viewModel.sentenceLanguage
            ?? response.languageCandidates.first?.language
        return language.map(BiDiFormatting.languageDisplayName) ?? "Poppy"
    }

    private func headerButton(
        _ symbol: String,
        _ label: String,
        active: Bool = false,
        action: @escaping () -> Void
    ) -> some View {
        Button(action: action) {
            Image(systemName: symbol)
                .font(.system(size: 13))
                .foregroundColor(active ? ReadingColor.link : ReadingColor.quiet)
                .frame(width: 28, height: 28)
                .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .help(label)
        .accessibilityLabel(label)
    }

    /// Invisible keyboard shortcuts (active while the panel is the key
    /// window, e.g. after clicking into it): ←/→ cycle ranked parses and
    /// ⌘1…⌘9 jump directly. Logical order (rank order) is used for every
    /// language, including RTL.
    private func parseKeyboardShortcuts(count: Int) -> some View {
        let digitKeys: [KeyEquivalent] = ["1", "2", "3", "4", "5", "6", "7", "8", "9"]
        return ZStack {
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
}
