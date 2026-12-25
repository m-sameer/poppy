import SwiftUI
import PoppyCore
import PoppyBridge

/// The Read page: one search field, then the shared reading view (`SPEC.md §8.3`).
struct LookupView: View {
    @StateObject private var viewModel: AnalysisViewModel
    @State private var text = ""
    @State private var hint: Language?
    @FocusState private var searching: Bool

    init(coordinator: AppCoordinator) {
        _viewModel = StateObject(wrappedValue: AnalysisViewModel(coordinator: coordinator))
    }

    var body: some View {
        VStack(spacing: 0) {
            searchBar
            ScrollView { content }
                #if os(iOS)
                .scrollDismissesKeyboard(.interactively)
                #endif
            if case .loaded(let reading) = viewModel.status {
                SentenceDetails(reading: reading, tab: viewModel.tab, onSelectToken: viewModel.selectToken)
            }
        }
        .background(ReadingColor.page)
    }

    private var searchBar: some View {
        HStack(spacing: 4) {
            TextField("Word or sentence", text: $text)
                .focused($searching)
                .submitLabel(.search)
                .onSubmit(lookUp)
                .autocorrectionDisabled()
                #if os(iOS)
                .textInputAutocapitalization(.never)
                #endif
                .frame(minHeight: 48)
                .padding(.leading, 18)
            Menu {
                Picker("Language", selection: $hint) {
                    Text("Auto-detect").tag(Language?.none)
                    ForEach([Language.de, .en, .ar, .fa, .ur], id: \.self) { language in
                        Text(BiDiFormatting.languageDisplayName(language)).tag(Language?.some(language))
                    }
                }
            } label: {
                Group {
                    if let hint {
                        Text(BiDiFormatting.languageBadgeCode(hint)).fontWeight(.semibold)
                    } else {
                        Image(systemName: "globe")
                    }
                }
                .frame(minWidth: 44, minHeight: 44)
            }
            .accessibilityLabel("Language")
            Button(action: lookUp) {
                Image(systemName: "magnifyingglass").frame(width: 44, height: 44)
            }
            .accessibilityLabel("Look up")
            .padding(.trailing, 6)
        }
        .tint(ReadingColor.link)
        .background(ReadingColor.page, in: Capsule())
        .padding(.horizontal, 14)
        .padding(.vertical, 8)
        .background(ReadingColor.panel)
    }

    @ViewBuilder
    private var content: some View {
        switch viewModel.status {
        case .idle:
            start
        case .loading(let surface):
            HStack(spacing: 10) {
                ProgressView()
                Text(BiDiFormatting.isolate(surface)).lineLimit(1)
                Spacer(minLength: 0)
            }
            .padding(20)
        case .error(let title, let detail):
            ReadingMessage(title, detail)
        case .loaded(let reading):
            ReadingView(
                reading: reading,
                tab: $viewModel.tab,
                showSources: $viewModel.showSources,
                openArticle: $viewModel.openArticle,
                classicalArticles: viewModel.classicalArticles(root:),
                sarf: viewModel.sarf(of:),
                onSelectParse: viewModel.selectParse,
                onSelectToken: viewModel.selectToken
            )
        }
    }

    private var start: some View {
        VStack(alignment: .leading, spacing: 0) {
            ReadingMessage(
                "Look up a word or a sentence",
                "Type or paste it above. In other apps, select text, tap Share and choose Poppy."
            )
            Text("Or try one of these").fontWeight(.semibold).padding(.horizontal, 20)
            ForEach(LiteraryDemos.all) { demo in
                LiteraryDemoRow(demo: demo) {
                    text = demo.text
                    lookUp()
                }
            }
        }
        .foregroundColor(ReadingColor.text)
    }

    private func lookUp() {
        let query = text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !query.isEmpty else {
            searching = true
            return
        }
        searching = false
        viewModel.lookUp(query, languageHint: hint)
    }
}
