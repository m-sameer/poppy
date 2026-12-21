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
        view.backgroundColor = .systemBackground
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
        case loaded(AnalysisResponse)
        case error(title: String, detail: String)
    }

    @Published private(set) var status: Status = .idle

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
            let result: Result<AnalysisResponse, Error>
            do {
                let bridge = try MorphEngineBridge(packsDir: PoppyPaths.resolvedPacksRoot().path)
                result = .success(try bridge.analyze(surface: surface, languageHint: nil, maxParses: 5))
            } catch {
                result = .failure(error)
            }
            Task { @MainActor [weak self] in
                guard let self else { return }
                switch result {
                case let .success(response):
                    if let top = response.parses.first {
                        recentLookups.record(
                            surface: response.querySurface,
                            language: top.language,
                            lemma: top.lemma
                        )
                        WidgetCenter.shared.reloadAllTimelines()
                    }
                    status = .loaded(response)
                case let .failure(error):
                    status = .error(title: "Analysis Error", detail: Self.describe(error))
                }
            }
        }
    }

    static func describe(_ error: Error) -> String {
        if let morphError = error as? MorphError {
            switch morphError {
            case let .PackNotFound(path):
                return "Pack directory not found: \(path)"
            case let .InvalidPack(lang, reason):
                return "Invalid pack (\(lang)): \(reason)"
            case let .SchemaMismatch(expected, found):
                return "Incompatible pack schema: expected \(expected), found \(found)"
            case let .Internal(detail):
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
        VStack(alignment: .leading, spacing: 12) {
            Text("Poppy")
                .font(.headline)

            switch viewModel.status {
            case .idle:
                EmptyView()
            case .loading:
                HStack(spacing: 8) {
                    ProgressView()
                    Text("Analyzing…")
                        .foregroundColor(.secondary)
                }
            case let .error(title, detail):
                VStack(alignment: .leading, spacing: 6) {
                    Text(title)
                        .font(.headline)
                    Text(detail)
                        .font(.callout)
                        .foregroundColor(.secondary)
                        .fixedSize(horizontal: false, vertical: true)
                }
            case let .loaded(response):
                ScrollView {
                    loadedBody(response: response)
                }
            }

            Spacer()

            HStack {
                Spacer()
                Button("Cancel", action: onCancel)
                Button("Done", action: onDone)
                    .buttonStyle(.borderedProminent)
                    .disabled(!isLoaded)
            }
        }
        .padding(16)
    }

    private var isLoaded: Bool {
        if case .loaded = viewModel.status { return true }
        return false
    }

    @ViewBuilder
    private func loadedBody(response: AnalysisResponse) -> some View {
        if response.parses.isEmpty {
            VStack(alignment: .leading, spacing: 6) {
                Text("No morphological parses found")
                    .font(.headline)
                Text("Normalized token: \(BiDiFormatting.isolate(response.normalizedSurface))")
                    .font(.callout)
                    .foregroundColor(.secondary)
            }
        } else {
            let top = response.parses[0]
            VStack(alignment: .leading, spacing: 8) {
                Text(BiDiFormatting.isolate(top.lemma))
                    .font(
                        BiDiFormatting.surfaceFont(
                            for: top.language, size: 20, weight: .bold, surface: top.lemma
                        )
                    )
                if !top.gloss.isEmpty {
                    Text(top.gloss)
                        .font(.body)
                }
                MorphemeChipBar(morphemes: top.morphemes, language: top.language)
                if response.parses.count > 1 {
                    Text("\(response.parses.count) ranked parses — open Poppy to compare them all.")
                        .font(.caption)
                        .foregroundColor(.secondary)
                }
            }
        }
    }
}
#endif // canImport(UIKit)
