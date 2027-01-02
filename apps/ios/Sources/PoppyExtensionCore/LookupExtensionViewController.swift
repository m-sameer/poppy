import Foundation

// This module is an iOS app-extension implementation only. The host
// (macOS) SPM build compiles every target, where UIKit is unavailable,
// so the whole implementation is gated behind canImport(UIKit) and the
// host build sees an empty module (extension binaries are only ever
// produced by the --swift-sdk iOS-simulator builds in build-ios.sh).
#if canImport(UIKit)
    import PoppyBridge
    import PoppyCore
    import SwiftUI
    import UIKit
    import UniformTypeIdentifiers
    import WidgetKit

    /// Shared view controller for the Poppy Share extension
    /// (`com.apple.share-services`) and Action extension
    /// (`com.apple.ui-services`). Extracts plain text from the extension
    /// context's first item, analyzes it offline through `MorphEngineBridge`
    /// (packs resolved via `PoppyPaths`, including the shared app-group
    /// container), records the lookup in the shared recent-history store,
    /// and renders the top parse with the same BiDi-isolated chip bar as the
    /// app (`SPEC.md §8.3`). Contains no morphological logic of its own.
    public final class LookupExtensionViewController: UIViewController {
        private let viewModel = ExtensionLookupViewModel()

        public override func viewDidLoad() {
            super.viewDidLoad()
            view.backgroundColor = UIColor(ReadingColor.page)
            preferredContentSize = CGSize(width: 340, height: 440)

            let hosting = UIHostingController(
                rootView: LookupExtensionRootView(
                    viewModel: viewModel,
                    onDone: { [weak self] in
                        self?.extensionContext?.completeRequest(returningItems: nil, completionHandler: nil)
                    },
                    onCancel: { [weak self] in
                        self?.extensionContext?.cancelRequest(
                            withError: NSError(
                                domain: "org.poppy.lookupExtension",
                                code: 1,
                                userInfo: [NSLocalizedDescriptionKey: "Cancelled"]
                            )
                        )
                    }
                )
            )
            addChild(hosting)
            hosting.view.frame = view.bounds
            hosting.view.autoresizingMask = [.flexibleWidth, .flexibleHeight]
            view.addSubview(hosting.view)
            hosting.didMove(toParent: self)

            viewModel.load(from: extensionContext)
        }
    }

    final class ExtensionLookupViewModel: ObservableObject {
        enum Status: Equatable {
            case idle
            case loading
            case loaded(Reading)
            case error(title: String, detail: String)
        }

        @Published private(set) var status: Status = .idle
        @Published var tab: ReadingTab = .word
        @Published var showSources = false
        @Published var openArticle: String?
        private var bridge: MorphEngineBridge?

        func classicalArticles(root: String) throws -> [ClassicalArticle] {
            try bridge?.classicalArticles(root: root) ?? []
        }

        func sarf(of parse: CandidateParse) throws -> Sarf? {
            try bridge?.sarf(of: parse)
        }

        func selectParse(_ index: Int) {
            guard case .loaded(var reading) = status else { return }
            reading.selectedParseIndex = index
            status = .loaded(reading)
        }

        func selectToken(_ index: Int) {
            guard case .loaded(var reading) = status else { return }
            reading.selectToken(index)
            status = .loaded(reading)
        }

        private let queue = DispatchQueue(label: "org.poppy.ios.extension-analysis", qos: .userInitiated)
        private let recentLookups = RecentLookupStore()

        /// Extracts plain text from the first extension item's first
        /// text-carrying attachment, then analyzes it.
        func load(from context: NSExtensionContext?) {
            guard let context,
                  let item = context.inputItems.first as? NSExtensionItem,
                  let provider = item.attachments?.first(where: {
                      $0.hasItemConformingToTypeIdentifier(UTType.plainText.identifier)
                          || $0.hasItemConformingToTypeIdentifier(UTType.text.identifier)
                  })
            else {
                status = .error(
                    title: "No Text Provided",
                    detail: "Poppy needs a word or short phrase to analyze. Select some text and try again."
                )
                return
            }

            status = .loading
            provider.loadItem(forTypeIdentifier: UTType.plainText.identifier) { [weak self] result, _ in
                let text: String?
                if let nsString = result as? NSString {
                    text = nsString as String
                } else if let string = result as? String {
                    text = string
                } else {
                    text = nil
                }
                DispatchQueue.main.async {
                    guard let self else { return }
                    if let text, !text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
                        self.analyze(text)
                    } else {
                        self.status = .error(
                            title: "No Text Provided",
                            detail: "The shared content did not contain readable text."
                        )
                    }
                }
            }
        }

        private func analyze(_ text: String) {
            let surface = text.trimmingCharacters(in: .whitespacesAndNewlines)
            status = .loading
            queue.async { [weak self] in
                let result: Result<(Reading, MorphEngineBridge), Error>
                do {
                    let bridge = try MorphEngineBridge(packsDir: PoppyPaths.resolvedPacksRoot().path)
                    result = try .success((Reading.lookUp(surface, in: bridge), bridge))
                } catch {
                    result = .failure(error)
                }
                Task { @MainActor [weak self] in
                    guard let self else { return }
                    switch result {
                    case .success((let reading, let bridge)):
                        self.bridge = bridge
                        if let top = reading.active {
                            recentLookups.record(
                                surface: reading.response.querySurface,
                                language: top.language,
                                lemma: top.lemma
                            )
                            WidgetCenter.shared.reloadAllTimelines()
                        }
                        status = .loaded(reading)
                    case .failure(let error):
                        status = .error(title: "Analysis Error", detail: Self.describe(error))
                    }
                }
            }
        }

        static func describe(_ error: Error) -> String {
            if let morphError = error as? MorphError {
                switch morphError {
                case .PackNotFound(let path):
                    return "Pack directory not found: \(path)"
                case .InvalidPack(let lang, let reason):
                    return "Invalid pack (\(lang)): \(reason)"
                case .SchemaMismatch(let expected, let found):
                    return "Incompatible pack schema: expected \(expected), found \(found)"
                case .DictionaryFormat(let file, let reason):
                    return "Can’t read dictionary \(file): \(reason)"
                case .Cancelled:
                    return "Cancelled"
                case .Internal(let detail):
                    return "Internal engine error: \(detail)"
                }
            }
            return error.localizedDescription
        }
    }

    struct LookupExtensionRootView: View {
        @ObservedObject var viewModel: ExtensionLookupViewModel
        let onDone: () -> Void
        let onCancel: () -> Void

        var body: some View {
            VStack(alignment: .leading, spacing: 0) {
                HStack {
                    Button("Cancel", action: onCancel)
                    Spacer()
                    Button("Done", action: onDone).fontWeight(.semibold).disabled(!isLoaded)
                }
                .frame(minHeight: 44)
                .padding(.horizontal, 20)
                .background(ReadingColor.panel)

                ScrollView {
                    switch viewModel.status {
                    case .idle:
                        EmptyView()
                    case .loading:
                        ProgressView().padding(20)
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
                if case .loaded(let reading) = viewModel.status {
                    SentenceDetails(reading: reading, tab: viewModel.tab, onSelectToken: viewModel.selectToken)
                }
            }
            .tint(ReadingColor.link)
            .background(ReadingColor.page)
        }

        private var isLoaded: Bool {
            if case .loaded = viewModel.status { return true }
            return false
        }
    }
#endif // canImport(UIKit)
