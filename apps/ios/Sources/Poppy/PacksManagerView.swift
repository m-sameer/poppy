import Foundation
import PoppyBridge
import PoppyCore
import SwiftUI
import UniformTypeIdentifiers
#if os(iOS)
    import UIKit
#endif

// UIKit-only shim: a directory-only document picker (`AGENTS.md` — UI confined to `#if os(iOS)`).
#if os(iOS)
    struct DirectoryPicker: UIViewControllerRepresentable {
        var onPick: (URL) -> Void

        func makeUIViewController(context: Context) -> UIDocumentPickerViewController {
            let picker = UIDocumentPickerViewController(forOpeningContentTypes: [.directory])
            picker.delegate = context.coordinator
            picker.allowsMultipleSelection = false
            return picker
        }

        func updateUIViewController(_ uiViewController: UIDocumentPickerViewController, context: Context) {}

        func makeCoordinator() -> Coordinator { Coordinator(self) }

        final class Coordinator: NSObject, UIDocumentPickerDelegate {
            private let parent: DirectoryPicker
            init(_ parent: DirectoryPicker) { self.parent = parent }

            func documentPicker(_ controller: UIDocumentPickerViewController, didPickDocumentsAt urls: [URL]) {
                guard let url = urls.first else { return }
                parent.onPick(url)
            }
        }
    }
#endif

/// The packs manager tab: shows the packs directory the engine is opened against, the engine's
/// installed packs, and lets the user point the engine at any directory of extracted `<lang>.pack`
/// folders — e.g. so the simulator can run against the repo's `packs/` (`AGENTS.md` §3).
///
/// Packs are loaded as already-extracted directories (no third-party ZIP dependency), mirroring the
/// macOS app's "Choose Packs Folder" model. All `manifest.json` schema validation lives in
/// `PoppyCore.PackValidator`; morphological analysis still happens exclusively behind the bridge.
struct PacksManagerView: View {
    @ObservedObject var coordinator: AppCoordinator
    #if os(iOS)
        @State private var showDirectoryPicker = false
    #else
        @State private var showDirectoryImporter = false
    #endif

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 16) {
                header
                engineStatus
                installedPacks
                actions
                instructions
            }
            .padding(16)
        }
        .background(ReadingColor.page)
        .navigationTitle("Languages")
        #if !os(iOS)
            .fileImporter(
                isPresented: $showDirectoryImporter,
                allowedContentTypes: [.directory],
                allowsMultipleSelection: false
            ) { result in
                guard case .success(let urls) = result, let url = urls.first else { return }
                coordinator.selectPacksDirectory(at: url)
            }
        #endif
    }

    private var header: some View {
        VStack(alignment: .leading, spacing: 4) {
            Text("Packs Directory")
                .font(.headline)
            Text(coordinator.packsManager.packsRoot.path)
                .font(.system(size: 11, design: .monospaced))
                .foregroundColor(.secondary)
                .fixedSize(horizontal: false, vertical: true)
        }
    }

    @ViewBuilder
    private var engineStatus: some View {
        if let bridge = coordinator.engineBridge {
            let packs = bridge.loadedPacks()
            Label("Engine loaded — \(packs.count) pack(s) ready", systemImage: "checkmark.seal.fill")
                .font(.subheadline)
                .foregroundColor(.green)
        } else {
            Label("Engine not available", systemImage: "xmark.seal.fill")
                .font(.subheadline)
                .foregroundColor(ReadingColor.warning.ink)
            if let error = coordinator.engineError {
                Text(BiDiFormatting.isolate(error))
                    .font(.caption)
                    .foregroundColor(.secondary)
                    .fixedSize(horizontal: false, vertical: true)
            }
        }
    }

    @ViewBuilder
    private var installedPacks: some View {
        if let bridge = coordinator.engineBridge {
            let packs = bridge.loadedPacks()
            if packs.isEmpty {
                Text("No packs loaded. Select a packs folder containing <lang>.pack directories.")
                    .font(.callout)
                    .foregroundColor(.secondary)
            } else {
                Text("Installed")
                    .font(.headline)
                ForEach(packs, id: \.language) { pack in
                    HStack {
                        Text(BiDiFormatting.languageDisplayName(pack.language))
                            .font(.body)
                        Spacer()
                        Text(BiDiFormatting.languageBadgeCode(pack.language))
                            .font(.system(size: 10, weight: .bold, design: .rounded))
                            .padding(.horizontal, 6)
                            .padding(.vertical, 2)
                            .background(Capsule().fill(ReadingColor.link.opacity(0.18)))
                            .foregroundColor(ReadingColor.link)
                    }
                    .padding(.vertical, 3)
                    Divider()
                }
            }
        }
    }

    private var actions: some View {
        #if os(iOS)
            Button {
                showDirectoryPicker = true
            } label: {
                Label("Select packs folder", systemImage: "folder.fill")
                    .frame(maxWidth: .infinity)
            }
            .buttonStyle(.borderedProminent)
            .padding(.vertical, 4)
        #else
            Button {
                showDirectoryImporter = true
            } label: {
                Label("Select packs folder", systemImage: "folder.fill")
                    .frame(maxWidth: .infinity)
            }
            .buttonStyle(.borderedProminent)
            .padding(.vertical, 4)
        #endif
    }

    private var instructions: some View {
        VStack(alignment: .leading, spacing: 6) {
            Text("How to add packs")
                .font(.headline)
            Label("Pack directories are loaded from disk at runtime and never bundled.", systemImage: "info.circle")
            Label("Tap “Select packs folder”, then choose a folder of extracted <lang>.pack directories.", systemImage: "arrow.right")
            Label("For the simulator, point at the repo’s <repo>/packs/ to exercise all 5 languages.", systemImage: "arrow.right")
            Label("Each pack must contain a manifest.json with schema_version 1.0.0, 1.1.0 or 1.2.0.", systemImage: "arrow.right")
        }
        .font(.callout)
        .foregroundColor(.secondary)
        .padding(12)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(ReadingColor.panel, in: RoundedRectangle(cornerRadius: 10))
    }
}
