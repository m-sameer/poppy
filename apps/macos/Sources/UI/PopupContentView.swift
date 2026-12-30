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
    @Published public var sentenceSplits: [SentenceSplit] = []
    @Published public var sentenceArcs: [DependencyArc] = []
    @Published public var sentencePhrases: [Phrase] = []
    @Published public var sentenceAmbiguities: [DpAmbiguityCandidate] = []
    @Published public var dpResolutions: [ArabertDpResolution] = []
    @Published public var dpAppliedToTreeCount: Int = 0
    @Published public var pipelineStatusBadge: String? = nil
    @Published public var selectedTokenIndex: Int = 0
    @Published public var sentenceText: String = ""
    /// Set when the ribbon was attached for a multi-word selection: the
    /// word list must stay visible regardless of the "Show Sentence Ribbon"
    /// setting and even when the selected token has no parses.
    @Published public var ribbonForced: Bool = false
    @Published public var sentenceLanguage: Language?
    @Published public var sentenceError: String?

    /// On-device sentence translation state (`Apple Translation` / `Opus-MT ONNX`).
    @Published public var translationResult: SentenceTranslationResult?
    @Published public var translationError: String?
    @Published public var isTranslating: Bool = false

    /// BYOK context-aware word meaning state.
    @Published public var byokResult: ByokMeaningResult?
    @Published public var byokError: String?
    @Published public var isFetchingByok: Bool = false

    /// On-device context-aware word meaning state (`multilingual-e5-small` int8 ONNX).
    @Published public var onDeviceMeaningResult: OnDeviceMeaningResult?
    @Published public var onDeviceMeaningError: String?
    @Published public var isComputingLocalMeaning: Bool = false

    /// Bayan 4-ONNX Arabic TTS state.
    @Published public var bayanSpeaking: Bool = false
    @Published public var bayanError: String?
    @Published public var bayanLastVowelled: String?

    /// Offline system TTS state for German / Persian (`AVSpeechSynthesizer`).
    @Published public var nativeTtsSpeaking: Bool = false

    /// External dictionary results for the active reading.
    @Published public var dictionaryResults: [DictionaryResult] = []
    @Published public var dictionaryError: String?
    public var lookUpDictionaries: ((CandidateParse, String) async throws -> [DictionaryResult])?
    private var dictionaryLookupSeq: UInt64 = 0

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
        self.sentenceSplits = []
        self.sentenceArcs = []
        self.sentencePhrases = []
        self.sentenceAmbiguities = []
        self.dpResolutions = []
        self.dpAppliedToTreeCount = 0
        self.pipelineStatusBadge = nil
        self.selectedTokenIndex = 0
        self.sentenceText = ""
        self.ribbonForced = false
        self.sentenceLanguage = nil
        self.sentenceError = nil
        self.translationResult = nil
        self.translationError = nil
        self.isTranslating = false
        self.byokResult = nil
        self.byokError = nil
        self.isFetchingByok = false
        self.onDeviceMeaningResult = nil
        self.onDeviceMeaningError = nil
        self.isComputingLocalMeaning = false
        self.bayanError = nil
        self.bayanLastVowelled = nil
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
    public func attachSentence(
        _ sentence: SentenceAnalysisResponse,
        selectedSurface: String,
        cursorUtf16Offset: UInt32? = nil,
        forced: Bool = false
    ) {
        sentenceTokens = sentence.tokens
        sentenceSplits = sentence.sentences
        sentencePhrases = sentence.phrases
        sentenceAmbiguities = sentence.ambiguityCandidates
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

        if sentence.dominantLanguage == .de {
            sentenceTokens = ArabicNeuroSymbolicPipeline.reconcileGermanParsesWithTree(
                tokens: sentenceTokens,
                arcs: sentenceArcs
            )
            if let match, selectedParseIndex == 0 {
                selectToken(at: match)
            }
        } else if sentence.dominantLanguage == .ar {
            let candidates = sentence.ambiguityCandidates
            let text = sentence.text
            let initTokens = sentence.tokens
            let initSplits = sentence.sentences
            let initArcs = sentenceArcs
            Task { @MainActor [weak self] in
                let modelsRoot = ModelDownloadManager.shared.modelsRoot
                let output = await Task.detached(priority: .userInitiated) {
                    ArabicNeuroSymbolicPipeline.shared.run(
                        sentenceText: text,
                        tokens: initTokens,
                        sentences: initSplits,
                        baseArcs: initArcs,
                        ambiguityCandidates: candidates,
                        overrideResolutions: nil,
                        modelsRoot: modelsRoot
                    )
                }.value

                guard let self, self.sentenceText == text else { return }
                self.sentenceTokens = output.tokens
                self.sentenceArcs = output.arcs
                self.dpResolutions = output.dpResolutions
                self.dpAppliedToTreeCount = output.dpAppliedCount
                self.pipelineStatusBadge = output.statusBadge
                if self.selectedParseIndex == 0, self.sentenceTokens.indices.contains(self.selectedTokenIndex) {
                    self.selectToken(at: self.selectedTokenIndex)
                } else {
                    self.onResize?()
                }
            }
        }
    }

    @MainActor
    public func overrideDpAttachment(at index: Int, preferN1: Bool) {
        guard dpResolutions.indices.contains(index) else { return }
        let cur = dpResolutions[index]
        let updated = ArabertDpResolution(
            candidate: cur.candidate,
            probN1: preferN1 ? max(cur.probN1, 0.99) : min(cur.probN1, 0.01),
            probN2: preferN1 ? min(cur.probN2, 0.01) : max(cur.probN2, 0.99),
            modelBacked: cur.modelBacked
        )
        dpResolutions[index] = updated
        let text = sentenceText
        let curTokens = sentenceTokens
        let curSplits = sentenceSplits
        let curArcs = sentenceArcs
        let curCands = sentenceAmbiguities
        let overrides = dpResolutions
        let modelsRoot = ModelDownloadManager.shared.modelsRoot
        Task { @MainActor [weak self] in
            let output = await Task.detached(priority: .userInitiated) {
                ArabicNeuroSymbolicPipeline.shared.run(
                    sentenceText: text,
                    tokens: curTokens,
                    sentences: curSplits,
                    baseArcs: curArcs,
                    ambiguityCandidates: curCands,
                    overrideResolutions: overrides,
                    modelsRoot: modelsRoot
                )
            }.value
            guard let self, self.sentenceText == text else { return }
            self.sentenceTokens = output.tokens
            self.sentenceArcs = output.arcs
            self.dpAppliedToTreeCount = output.dpAppliedCount
            self.pipelineStatusBadge = output.statusBadge
            self.onResize?()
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
        byokResult = nil
        byokError = nil
        onDeviceMeaningResult = nil
        onDeviceMeaningError = nil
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
        Task { @MainActor [weak self] in self?.refreshDictionaries() }
        onResize?()
    }

    /// Resolves the active language of the currently displayed reading.
    public func activeLanguage(for response: AnalysisResponse) -> Language? {
        reading(response, showSentence: false).active?.language
            ?? sentenceLanguage
            ?? response.languageCandidates.first?.language
    }

    @MainActor
    public func speakWithBayan(response: AnalysisResponse, voice: String) {
        let mgr = ModelDownloadManager.shared
        guard mgr.isInstalled(.bayanTts) else {
            bayanError = "Bayan Arabic TTS models (~212 MB) are not downloaded yet."
            onResize?()
            return
        }
        let targetText = sentenceText.isEmpty ? response.querySurface : sentenceText
        let poppyVoc = sentenceText.isEmpty ? response.parses.first?.vocalized : nil
        let modelsRoot = mgr.modelsRoot
        bayanError = nil
        bayanSpeaking = true
        onResize?()

        Task { @MainActor [weak self] in
            let result: Result<String, Error> = await Task.detached(priority: .userInitiated) {
                Result {
                    try BayanTtsService.shared.speak(
                        text: targetText,
                        poppyVocalized: poppyVoc,
                        voice: voice,
                        modelsRoot: modelsRoot
                    )
                }
            }.value
            guard let self else { return }
            switch result {
            case .success(let vowelled):
                self.bayanLastVowelled = vowelled
                self.bayanSpeaking = false
                self.onResize?()
            case .failure(let error):
                self.bayanError = error.localizedDescription
                self.bayanSpeaking = false
                self.onResize?()
            }
        }
    }

    @MainActor
    public func stopBayan() {
        BayanTtsService.shared.stop()
        bayanSpeaking = false
    }

    @MainActor
    public func speakWithNativeTts(response: AnalysisResponse) {
        guard let lang = activeLanguage(for: response) else { return }
        let text = sentenceText.isEmpty ? response.querySurface : sentenceText
        nativeTtsSpeaking = true
        NativeTtsService.shared.speak(text: text, language: lang) { [weak self] in
            Task { @MainActor in
                self?.nativeTtsSpeaking = false
            }
        }
    }

    @MainActor
    public func stopNativeTts() {
        NativeTtsService.shared.stop()
        nativeTtsSpeaking = false
    }

    @MainActor
    public func translateSentence(response: AnalysisResponse) {
        guard let lang = activeLanguage(for: response) else { return }
        let target = sentenceText.isEmpty ? response.querySurface : sentenceText
        let modelsRoot = ModelDownloadManager.shared.modelsRoot
        isTranslating = true
        translationError = nil
        onResize?()

        Task { @MainActor [weak self] in
            do {
                let result = try await OnDeviceTranslationService.shared.translate(
                    sentence: target,
                    sourceLanguage: lang,
                    modelsRoot: modelsRoot
                )
                guard let self else { return }
                self.translationResult = result
                self.isTranslating = false
                self.onResize?()
            } catch {
                guard let self else { return }
                self.translationError = error.localizedDescription
                self.isTranslating = false
                self.onResize?()
            }
        }
    }

    @MainActor
    public func fetchByokMeaning(response: AnalysisResponse, settings: PoppySettings) {
        guard let lang = activeLanguage(for: response) else { return }
        let word = response.querySurface
        let baseSentence = sentenceText.isEmpty ? word : sentenceText
        let syntaxHint = ArabicNeuroSymbolicPipeline.syntacticContextHint(
            tokenIndex: selectedTokenIndex,
            tokens: sentenceTokens,
            arcs: sentenceArcs
        )
        let sentence = syntaxHint.map { "\(baseSentence)\n(\($0))" } ?? baseSentence
        let parses = response.parses
        let provider = settings.byokProvider
        let model = settings.byokModel
        let endpoint = settings.byokCustomEndpoint
        let key = settings.byokApiKey
        let modelsRoot = ModelDownloadManager.shared.modelsRoot
        isFetchingByok = true
        byokError = nil
        onResize?()

        Task { @MainActor [weak self] in
            do {
                let result: ByokMeaningResult
                if provider == .onDeviceSlm {
                    result = try await OnDeviceSlmService.shared.explainInContext(
                        word: word,
                        sentence: sentence,
                        language: lang,
                        parses: parses,
                        selectedModel: model,
                        modelsRoot: modelsRoot
                    )
                } else {
                    result = try await ByokMeaningService.shared.explainInContext(
                        word: word,
                        sentence: sentence,
                        language: lang,
                        parses: parses,
                        provider: provider,
                        model: model,
                        customEndpoint: endpoint,
                        apiKey: key
                    )
                }
                guard let self else { return }
                self.byokResult = result
                if let rec = result.recommendedReading, !rec.isEmpty {
                    self.applySemanticReadingFeedback(rec)
                }
                self.isFetchingByok = false
                self.onResize?()
            } catch {
                guard let self else { return }
                self.byokError = error.localizedDescription
                self.isFetchingByok = false
                self.onResize?()
            }
        }
    }

    @MainActor
    public func computeOnDeviceMeaning(response: AnalysisResponse) {
        let word = response.querySurface
        let baseSentence = sentenceText.isEmpty ? word : sentenceText
        let syntaxHint = ArabicNeuroSymbolicPipeline.syntacticContextHint(
            tokenIndex: selectedTokenIndex,
            tokens: sentenceTokens,
            arcs: sentenceArcs
        )
        let sentence = syntaxHint.map { "\(baseSentence) [\($0)]" } ?? baseSentence
        let parses = response.parses
        let modelsRoot = ModelDownloadManager.shared.modelsRoot
        isComputingLocalMeaning = true
        onDeviceMeaningError = nil
        onResize?()

        Task { @MainActor [weak self] in
            let res: Result<OnDeviceMeaningResult, Error> = await Task.detached(priority: .userInitiated) {
                Result {
                    try OnDeviceMeaningService.shared.disambiguate(
                        word: word,
                        sentence: sentence,
                        parses: parses,
                        modelsRoot: modelsRoot
                    )
                }
            }.value
            guard let self else { return }
            switch res {
            case .success(let value):
                self.onDeviceMeaningResult = value
                if !value.recommendedReading.isEmpty {
                    self.applySemanticReadingFeedback(value.recommendedReading)
                }
                self.isComputingLocalMeaning = false
                self.onResize?()
            case .failure(let error):
                self.onDeviceMeaningError = error.localizedDescription
                self.isComputingLocalMeaning = false
                self.onResize?()
            }
        }
    }

    /// Semantic homograph feedback: when E5-Small / Local SLM / BYOK recommends a specific
    /// reading, promote that parse and update the token's vocalization in the sentence ribbon.
    @MainActor
    private func applySemanticReadingFeedback(_ recommended: String) {
        guard sentenceTokens.indices.contains(selectedTokenIndex) else { return }
        let (updated, matchedIdx) = ArabicNeuroSymbolicPipeline.applyRecommendedReading(
            reading: recommended,
            to: sentenceTokens[selectedTokenIndex]
        )
        sentenceTokens[selectedTokenIndex] = updated
        if let idx = matchedIdx, idx < updated.parses.count {
            selectedParseIndex = idx
        }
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
        sentenceAmbiguities = []
        dpResolutions = []
        selectedTokenIndex = 0
        sentenceText = ""
        ribbonForced = false
        sentenceLanguage = nil
        sentenceError = nil
        translationResult = nil
        translationError = nil
        byokResult = nil
        byokError = nil
        onDeviceMeaningResult = nil
        onDeviceMeaningError = nil
        bayanError = nil
        bayanLastVowelled = nil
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
        Task { @MainActor [weak self] in self?.refreshDictionaries() }
        onResize?()
    }

    /// Looks up the active reading in all installed external dictionaries off the main thread.
    /// Drops any late response that belongs to an earlier word or reading.
    @MainActor
    public func refreshDictionaries() {
        dictionaryLookupSeq &+= 1
        let seq = dictionaryLookupSeq
        guard case .loaded(let response) = status,
              !response.parses.isEmpty,
              let lookup = lookUpDictionaries
        else {
            dictionaryResults = []
            dictionaryError = nil
            return
        }
        let idx = min(max(0, selectedParseIndex), response.parses.count - 1)
        let parse = response.parses[idx]
        let surface = response.querySurface
        dictionaryResults = []
        dictionaryError = nil
        Task { @MainActor [weak self] in
            do {
                let results = try await lookup(parse, surface)
                guard let self, self.dictionaryLookupSeq == seq else { return }
                self.dictionaryResults = results
                self.dictionaryError = nil
                self.onResize?()
            } catch {
                guard let self, self.dictionaryLookupSeq == seq else { return }
                self.dictionaryResults = []
                self.dictionaryError = error.localizedDescription
                self.onResize?()
            }
        }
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
    @ObservedObject private var modelManager = ModelDownloadManager.shared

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
                    useLeipzigLabels: $settings.useLeipzigLabels,
                    classicalArticles: viewModel.classicalArticles,
                    sarf: viewModel.sarf,
                    dictionaryResults: viewModel.dictionaryResults,
                    dictionaryError: viewModel.dictionaryError,
                    copyCitation: { res, entry in
                        let cit = DictionaryLibraryBridge.citation(info: res.dictionary, entry: entry)
                        NSPasteboard.general.clearContents()
                        NSPasteboard.general.setString(cit, forType: .string)
                    },
                    onSelectParse: { viewModel.selectParse(at: $0) },
                    onSelectToken: { viewModel.selectToken(at: $0) }
                )
                .id("\(settings.arabicFontChoice.rawValue)-\(settings.tashkeelMode.rawValue)-\(settings.tashkeelPalette.rawValue)")

                auxiliaryToolsSection(for: response)
            }
            .background {
                popupKeyboardShortcuts(response: response)
            }
        }
    }

    // MARK: - Auxiliary Tools (Tashkeel Kitab, Bayan TTS, Translation, BYOK, Arabic DP)

    @ViewBuilder
    private func auxiliaryToolsSection(for response: AnalysisResponse) -> some View {
        let lang = viewModel.activeLanguage(for: response)
        VStack(alignment: .leading, spacing: 10) {
            Divider()

            // Compact action strip (wraps cleanly in narrow popups)
            FlowLayout(spacing: 8) {
                if lang == .ar {
                    if viewModel.bayanSpeaking {
                        Button {
                            viewModel.stopBayan()
                        } label: {
                            Label("Stop", systemImage: "stop.circle.fill")
                        }
                        .controlSize(.small)
                    } else {
                        Button {
                            viewModel.speakWithBayan(response: response, voice: settings.bayanVoice)
                        } label: {
                            Label("Listen (Bayan)", systemImage: "speaker.wave.2.fill")
                        }
                        .controlSize(.small)
                    }

                    Menu {
                        ForEach(ArabicFontChoice.allCases) { choice in
                            Button {
                                settings.arabicFontChoice = choice
                            } label: {
                                Text((settings.arabicFontChoice == choice ? "✓ " : "") + choice.displayName)
                            }
                        }
                        if settings.arabicFontChoice == .tashkeelKitab {
                            Divider()
                            ForEach(TashkeelMode.allCases) { mode in
                                Button {
                                    settings.tashkeelMode = mode
                                } label: {
                                    Text((settings.tashkeelMode == mode ? "✓ " : "") + mode.displayName)
                                }
                            }
                        }
                    } label: {
                        Label(
                            settings.arabicFontChoice == .tashkeelKitab ? "Tashkeel Kitab" : "Amiri",
                            systemImage: "textformat"
                        )
                    }
                    .controlSize(.small)
                } else {
                    if viewModel.nativeTtsSpeaking {
                        Button {
                            viewModel.stopNativeTts()
                        } label: {
                            Label("Stop", systemImage: "stop.circle.fill")
                        }
                        .controlSize(.small)
                    } else {
                        Button {
                            viewModel.speakWithNativeTts(response: response)
                        } label: {
                            Label("Listen", systemImage: "speaker.wave.2.fill")
                        }
                        .controlSize(.small)
                    }
                }

                Button {
                    viewModel.translateSentence(response: response)
                } label: {
                    if viewModel.isTranslating {
                        ProgressView().controlSize(.mini)
                    } else {
                        Label("Translate", systemImage: "character.bubble")
                    }
                }
                .controlSize(.small)
                .disabled(viewModel.isTranslating)

                Button {
                    viewModel.computeOnDeviceMeaning(response: response)
                } label: {
                    if viewModel.isComputingLocalMeaning {
                        ProgressView().controlSize(.mini)
                    } else {
                        Label("Local Sense", systemImage: "cpu")
                    }
                }
                .controlSize(.small)
                .disabled(viewModel.isComputingLocalMeaning)

                Button {
                    viewModel.fetchByokMeaning(response: response, settings: settings)
                } label: {
                    if viewModel.isFetchingByok {
                        ProgressView().controlSize(.mini)
                    } else {
                        Label("Context AI", systemImage: "sparkles")
                    }
                }
                .controlSize(.small)
                .disabled(viewModel.isFetchingByok)

                Spacer()
            }

            // Bayan spoken vocalized output or download prompt
            if let vowelled = viewModel.bayanLastVowelled, !vowelled.isEmpty {
                VStack(alignment: .leading, spacing: 4) {
                    Text("Bayan Diacritized Reading")
                        .font(.caption.weight(.semibold))
                        .foregroundColor(ReadingColor.quiet)
                    Text(BiDiFormatting.isolate(vowelled))
                        .font(BiDiFormatting.surfaceFont(for: .ar, size: 17))
                        .environment(\.layoutDirection, .rightToLeft)
                        .frame(maxWidth: .infinity, alignment: .trailing)
                }
                .padding(8)
                .background(ReadingColor.panel)
                .cornerRadius(6)
            }
            if let bayanErr = viewModel.bayanError {
                HStack(alignment: .center, spacing: 8) {
                    Text(bayanErr)
                        .font(.caption)
                        .foregroundColor(ReadingColor.warning.ink)
                        .fixedSize(horizontal: false, vertical: true)
                    Spacer()
                    if !modelManager.isInstalled(.bayanTts) && modelManager.activeDownloads[.bayanTts] == nil {
                        Button("Download (~212 MB)") {
                            Task { await modelManager.download(.bayanTts) }
                        }
                        .controlSize(.mini)
                    } else if let status = modelManager.activeDownloads[.bayanTts] {
                        Text(status).font(.caption2).foregroundColor(.secondary)
                    }
                    Button { viewModel.bayanError = nil } label: {
                        Image(systemName: "xmark.circle.fill").foregroundColor(ReadingColor.warning.ink)
                    }
                    .buttonStyle(.plain)
                    .accessibilityLabel("Dismiss audio error")
                }
                .padding(8)
                .background(ReadingColor.warning.tint)
                .cornerRadius(8)
            }

            // On-device sentence translation card
            if let tr = viewModel.translationResult, !tr.text.isEmpty {
                VStack(alignment: .leading, spacing: 4) {
                    HStack {
                        Text("Sentence Translation")
                            .font(.caption.weight(.semibold))
                            .foregroundColor(ReadingColor.quiet)
                        Spacer()
                        Text(tr.engineLabel)
                            .font(.caption2)
                            .foregroundColor(ReadingColor.quiet)
                    }
                    Text(tr.text)
                        .readingFont(14)
                        .foregroundColor(ReadingColor.text)
                        .fixedSize(horizontal: false, vertical: true)
                }
                .padding(8)
                .background(ReadingColor.panel)
                .cornerRadius(6)
            }
            if let trErr = viewModel.translationError {
                HStack(alignment: .center, spacing: 8) {
                    Text(trErr)
                        .font(.caption)
                        .foregroundColor(ReadingColor.warning.ink)
                        .fixedSize(horizontal: false, vertical: true)
                    Spacer()
                    if lang == .fa && !modelManager.isInstalled(.persianMt) && modelManager.activeDownloads[.persianMt] == nil {
                        Button("Download (~107 MB)") {
                            Task { await modelManager.download(.persianMt) }
                        }
                        .controlSize(.mini)
                    }
                }
                .padding(8)
                .background(ReadingColor.warning.tint)
                .cornerRadius(6)
            }

            // On-device context-aware word meaning card (multilingual-e5-small int8 ONNX)
            if let local = viewModel.onDeviceMeaningResult {
                VStack(alignment: .leading, spacing: 6) {
                    HStack {
                        Text("On-Device Context Meaning")
                            .font(.caption.weight(.semibold))
                            .foregroundColor(ReadingColor.quiet)
                        Spacer()
                        Text(local.engineLabel)
                            .font(.caption2)
                            .foregroundColor(ReadingColor.quiet)
                    }
                    HStack {
                        Text(local.bestSense)
                            .readingFont(14, .semibold)
                            .foregroundColor(ReadingColor.text)
                        Spacer()
                        Text("\(Int((local.confidence * 100).rounded()))%")
                            .font(.caption.weight(.semibold))
                            .foregroundColor(ReadingColor.link)
                    }
                    Text("Reading: \(BiDiFormatting.isolate(local.recommendedReading))")
                        .font(.caption)
                        .foregroundColor(ReadingColor.link)
                    if local.rankedSenses.count > 1 {
                        ForEach(Array(local.rankedSenses.enumerated()), id: \.offset) { _, s in
                            let pct = Int((s.probability * 100).rounded())
                            HStack(spacing: 6) {
                                Text("\(pct)%")
                                    .font(.caption2.monospacedDigit())
                                    .foregroundColor(ReadingColor.quiet)
                                    .frame(width: 30, alignment: .trailing)
                                Text("\(BiDiFormatting.isolate(s.reading)) — \(s.gloss)")
                                    .font(.caption2)
                                    .foregroundColor(ReadingColor.quiet)
                                    .lineLimit(1)
                                Spacer()
                            }
                        }
                    }
                }
                .padding(8)
                .background(ReadingColor.panel)
                .cornerRadius(6)
            }
            if let localErr = viewModel.onDeviceMeaningError {
                HStack(alignment: .center, spacing: 8) {
                    Text(localErr)
                        .font(.caption)
                        .foregroundColor(ReadingColor.warning.ink)
                        .fixedSize(horizontal: false, vertical: true)
                    Spacer()
                    if !modelManager.isInstalled(.contextMeaning) && modelManager.activeDownloads[.contextMeaning] == nil {
                        Button("Download (~129 MB)") {
                            Task { await modelManager.download(.contextMeaning) }
                        }
                        .controlSize(.mini)
                    } else if let status = modelManager.activeDownloads[.contextMeaning] {
                        Text(status).font(.caption2).foregroundColor(.secondary)
                    }
                }
                .padding(8)
                .background(ReadingColor.warning.tint)
                .cornerRadius(6)
            }

            // BYOK context-aware word meaning card
            if let byok = viewModel.byokResult {
                VStack(alignment: .leading, spacing: 4) {
                    HStack {
                        Text("Context Meaning (BYOK)")
                            .font(.caption.weight(.semibold))
                            .foregroundColor(ReadingColor.quiet)
                        Spacer()
                        Text(byok.providerLabel)
                            .font(.caption2)
                            .foregroundColor(ReadingColor.quiet)
                    }
                    Text(byok.contextMeaning)
                        .readingFont(14, .semibold)
                        .foregroundColor(ReadingColor.text)
                        .fixedSize(horizontal: false, vertical: true)
                    if let rec = byok.recommendedReading, !rec.isEmpty {
                        Text("Reading: \(BiDiFormatting.isolate(rec))")
                            .font(.caption)
                            .foregroundColor(ReadingColor.link)
                    }
                    if !byok.explanation.isEmpty {
                        Text(byok.explanation)
                            .font(.caption)
                            .foregroundColor(ReadingColor.quiet)
                            .fixedSize(horizontal: false, vertical: true)
                    }
                }
                .padding(8)
                .background(ReadingColor.panel)
                .cornerRadius(6)
            }
            if let byokErr = viewModel.byokError {
                HStack(alignment: .center, spacing: 8) {
                    Text(byokErr)
                        .font(.caption)
                        .foregroundColor(ReadingColor.warning.ink)
                        .fixedSize(horizontal: false, vertical: true)
                    Spacer()
                    if let openSettings = viewModel.onOpenSettings {
                        Button("Settings…", action: openSettings)
                            .controlSize(.mini)
                    }
                }
                .padding(8)
                .background(ReadingColor.warning.tint)
                .cornerRadius(6)
            }

            // Arabic DP Syntactic Ambiguity card (arXiv:2610.02529)
            if !viewModel.dpResolutions.isEmpty {
                VStack(alignment: .leading, spacing: 8) {
                    HStack {
                        Text("Arabic DP Ambiguity (arXiv:2610.02529)")
                            .font(.caption.weight(.semibold))
                            .foregroundColor(ReadingColor.quiet)
                        Spacer()
                        let modelBacked = viewModel.dpResolutions.first?.modelBacked ?? false
                        Text(viewModel.pipelineStatusBadge ?? ((modelBacked ? "AraBERTv02 int8" : "Symbolic prior") + (viewModel.dpAppliedToTreeCount > 0 ? " · Tree updated" : "")))
                            .font(.caption2.weight(.medium))
                            .foregroundColor(modelBacked ? .green : ReadingColor.quiet)
                    }

                    ForEach(Array(viewModel.dpResolutions.enumerated()), id: \.offset) { idx, res in
                        let c = res.candidate
                        let n1Pct = Int((res.probN1 * 100).rounded())
                        let n2Pct = 100 - n1Pct
                        VStack(alignment: .leading, spacing: 4) {
                            HStack {
                                Text(constructionLabel(c.ambiguityType))
                                    .font(.caption.weight(.semibold))
                                    .foregroundColor(ReadingColor.link)
                                Spacer()
                                Text(BiDiFormatting.isolate(c.modifierSurface))
                                    .font(BiDiFormatting.surfaceFont(for: .ar, size: 15))
                            }
                            Button {
                                viewModel.overrideDpAttachment(at: idx, preferN1: true)
                            } label: {
                                Text("• High (\(n1Pct)%): \(c.n1Interpretation)")
                                    .font(.caption)
                                    .foregroundColor(res.prefersN1 ? ReadingColor.text : ReadingColor.quiet)
                                    .environment(\.layoutDirection, .leftToRight)
                                    .fixedSize(horizontal: false, vertical: true)
                                    .frame(maxWidth: .infinity, alignment: .leading)
                            }
                            .buttonStyle(.plain)
                            Button {
                                viewModel.overrideDpAttachment(at: idx, preferN1: false)
                            } label: {
                                Text("• Low (\(n2Pct)%): \(c.n2Interpretation)")
                                    .font(.caption)
                                    .foregroundColor(!res.prefersN1 ? ReadingColor.text : ReadingColor.quiet)
                                    .environment(\.layoutDirection, .leftToRight)
                                    .fixedSize(horizontal: false, vertical: true)
                                    .frame(maxWidth: .infinity, alignment: .leading)
                            }
                            .buttonStyle(.plain)
                            if !c.agreementFeatures.isEmpty {
                                Text("Agree: \(c.agreementFeatures)")
                                    .font(.caption2)
                                    .foregroundColor(ReadingColor.quiet)
                                    .environment(\.layoutDirection, .leftToRight)
                            }
                            GeometryReader { geo in
                                HStack(spacing: 0) {
                                    Rectangle()
                                        .fill(ReadingColor.link)
                                        .frame(width: geo.size.width * CGFloat(res.probN1))
                                    Rectangle()
                                        .fill(ReadingColor.outline.opacity(0.4))
                                }
                                .frame(height: 5)
                                .cornerRadius(3)
                            }
                            .frame(height: 5)
                        }
                        .padding(8)
                        .background(ReadingColor.panel)
                        .cornerRadius(6)
                    }

                    if !(viewModel.dpResolutions.first?.modelBacked ?? false),
                       modelManager.activeDownloads[.arabertDp] == nil
                    {
                        HStack {
                            Text("Download AraBERTv02 (~130 MB) for neural disambiguation.")
                                .font(.caption2)
                                .foregroundColor(ReadingColor.quiet)
                            Spacer()
                            Button("Download") {
                                Task { await modelManager.download(.arabertDp) }
                            }
                            .controlSize(.mini)
                        }
                    }
                }
            }
        }
        .padding(.horizontal, ReadingLayout.margin)
        .padding(.bottom, 12)
    }

    private func constructionLabel(_ kind: DpAmbiguityType) -> String {
        switch kind {
        case .constructState: return "Construct State (iḍāfa)"
        case .coordinatedDp: return "Coordinated DP"
        case .vpNpAttachment: return "VP / NP Attachment"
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

    /// Keyboard shortcuts active while the popup is focused:
    /// `←`/`→` cycle readings, `⌘1`…`⌘9` jump to reading, `⌘T` translate, `⌘L` Plain↔Leipzig, `⌘P` pin, `Esc` close.
    private func popupKeyboardShortcuts(response: AnalysisResponse) -> some View {
        let digitKeys: [KeyEquivalent] = ["1", "2", "3", "4", "5", "6", "7", "8", "9"]
        let count = response.parses.count
        return ZStack {
            if count > 1 {
                Button("") { viewModel.selectPreviousParse() }
                    .keyboardShortcut(.leftArrow, modifiers: [])
                Button("") { viewModel.selectNextParse() }
                    .keyboardShortcut(.rightArrow, modifiers: [])
                ForEach(1...min(9, count), id: \.self) { number in
                    Button("") { viewModel.selectParse(at: number - 1) }
                        .keyboardShortcut(digitKeys[number - 1], modifiers: [.command])
                }
            }
            Button("") { viewModel.translateSentence(response: response) }
                .keyboardShortcut("t", modifiers: [.command])
            Button("") { settings.useLeipzigLabels.toggle() }
                .keyboardShortcut("l", modifiers: [.command])
            Button("") { viewModel.togglePin() }
                .keyboardShortcut("p", modifiers: [.command])
            Button("") { viewModel.onDismiss?() }
                .keyboardShortcut(.escape, modifiers: [])
        }
        .frame(width: 0, height: 0)
        .opacity(0)
        .accessibilityHidden(true)
    }
}
