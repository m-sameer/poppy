import AppKit
import PoppyBridge
import SwiftUI
import UniformTypeIdentifiers

/// macOS "Dictionaries…" management window:
/// - "Your dictionaries": drag to reorder, toggle on/off, remove with confirmation
/// - "Get more": open-licence catalogue by language with Download, plus "Import a file…" and drag-and-drop.
public struct DictionariesView: View {
    @ObservedObject public var model: DictionariesModel
    @State private var confirmDelete: DictionaryInfo?
    @State private var isDropTargeted = false

    public init(model: DictionariesModel) {
        self.model = model
    }

    public var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            if let title = model.activeTaskTitle {
                HStack(spacing: 10) {
                    ProgressView(value: model.activeProgress > 0 ? model.activeProgress : nil)
                        .frame(width: 120)
                    VStack(alignment: .leading, spacing: 2) {
                        Text(title).font(.subheadline.weight(.medium))
                        if model.activeEntriesDone > 0 {
                            Text("\(model.activeEntriesDone) entries imported…")
                                .font(.caption)
                                .foregroundColor(.secondary)
                        }
                    }
                    Spacer()
                    Button("Cancel") { model.cancelCurrent() }
                        .controlSize(.small)
                }
                .padding(12)
                .background(ReadingColor.link.opacity(0.08))
                Divider()
            }

            if let err = model.errorMessage {
                HStack(spacing: 8) {
                    Image(systemName: "exclamationmark.triangle.fill").foregroundColor(ReadingColor.warning.ink)
                    Text(err).font(.callout).fixedSize(horizontal: false, vertical: true)
                    Spacer()
                    Button("Dismiss") { model.errorMessage = nil }
                        .controlSize(.small)
                }
                .padding(12)
                .background(ReadingColor.warning.tint)
                Divider()
            }

            List {
                Section("Your dictionaries") {
                    if model.installed.isEmpty {
                        Text("No external dictionaries installed yet. Download one below or import a Yomitan, StarDict, TEI, or WordNet file.")
                            .foregroundColor(.secondary)
                            .font(.callout)
                    } else {
                        ForEach(model.installed, id: \.id) { dict in
                            HStack(spacing: 10) {
                                Toggle("", isOn: Binding(
                                    get: { dict.enabled },
                                    set: { model.toggleEnabled(dict, on: $0) }
                                ))
                                .labelsHidden()
                                VStack(alignment: .leading, spacing: 2) {
                                    Text(dict.meta.title).font(.body.weight(.medium))
                                    Text(detailLine(dict))
                                        .font(.caption)
                                        .foregroundColor(.secondary)
                                }
                                Spacer()
                                Button(role: .destructive) {
                                    confirmDelete = dict
                                } label: {
                                    Image(systemName: "trash")
                                }
                                .buttonStyle(.plain)
                                .foregroundColor(.secondary)
                                .help("Remove \(dict.meta.title)")
                            }
                            .padding(.vertical, 2)
                        }
                        .onMove(perform: model.move)
                    }
                }

                if !model.damaged.isEmpty {
                    Section("Damaged files") {
                        ForEach(model.damaged, id: \.file) { item in
                            Text("\(item.file): \(item.reason)")
                                .font(.caption)
                                .foregroundColor(ReadingColor.warning.ink)
                        }
                    }
                }

                Section("Get more") {
                    ForEach([Language.ar, Language.de, Language.fa], id: \.self) { lang in
                        let items = model.availableCatalogue.filter { $0.meta.language == lang }
                        VStack(alignment: .leading, spacing: 6) {
                            Text(BiDiFormatting.languageDisplayName(lang))
                                .font(.subheadline.weight(.semibold))
                                .foregroundColor(.secondary)
                            if lang == .fa {
                                Text("No open dictionary is available yet. You can import your own.")
                                    .font(.caption)
                                    .foregroundColor(.secondary)
                            } else if items.isEmpty {
                                Text("All catalogue dictionaries installed.")
                                    .font(.caption)
                                    .foregroundColor(.secondary)
                            } else {
                                ForEach(items, id: \.id) { item in
                                    HStack(alignment: .center, spacing: 10) {
                                        VStack(alignment: .leading, spacing: 2) {
                                            Text(item.meta.title).font(.body.weight(.medium))
                                            Text(item.summary).font(.caption).foregroundColor(.secondary)
                                            Text("\(item.meta.license ?? "Open") · \(formatBytes(item.files.reduce(0) { $0 + $1.sizeBytes }))")
                                                .font(.caption2)
                                                .foregroundColor(.secondary)
                                        }
                                        Spacer()
                                        Button("Download") {
                                            model.downloadAndImport(item)
                                        }
                                        .disabled(model.activeTaskTitle != nil)
                                    }
                                    .padding(.vertical, 3)
                                }
                            }
                        }
                        .padding(.vertical, 4)
                    }
                }
            }

            .scrollContentBackground(.hidden)

            Divider()
            HStack {
                Text("Drop a Yomitan, StarDict, TEI, or WordNet file anywhere in this window.")
                    .font(.caption)
                    .foregroundColor(.secondary)
                Spacer()
                Button("Import a file…") {
                    chooseFile()
                }
                .disabled(model.activeTaskTitle != nil)
            }
            .padding(12)
        }
        .frame(minWidth: 520, minHeight: 480)
        .background(ReadingColor.page)
        .tint(ReadingColor.link)
        .overlay(
            RoundedRectangle(cornerRadius: 8)
                .stroke(isDropTargeted ? ReadingColor.link : Color.clear, lineWidth: 3)
                .padding(4)
        )
        .onDrop(of: [.fileURL], isTargeted: $isDropTargeted) { providers in
            guard let provider = providers.first else { return false }
            _ = provider.loadObject(ofClass: URL.self) { url, _ in
                if let url {
                    Task { @MainActor in model.beginImport(url: url) }
                }
            }
            return true
        }
        .confirmationDialog(
            "Remove dictionary?",
            isPresented: Binding(
                get: { confirmDelete != nil },
                set: { if !$0 { confirmDelete = nil } }
            ),
            presenting: confirmDelete
        ) { dict in
            Button("Remove \(dict.meta.title)", role: .destructive) {
                model.remove(dict)
                confirmDelete = nil
            }
            Button("Cancel", role: .cancel) { confirmDelete = nil }
        } message: { dict in
            Text("This deletes \(dict.meta.title) from Poppy’s library. You can download or import it again later.")
        }
        .sheet(isPresented: Binding(
            get: { model.pendingLanguagePrompt != nil },
            set: { if !$0 { model.pendingLanguagePrompt = nil } }
        )) {
            if let pending = model.pendingLanguagePrompt {
                VStack(alignment: .leading, spacing: 14) {
                    Text("Which language does this dictionary explain?")
                        .font(.headline)
                    Text(pending.preview.title)
                        .foregroundColor(.secondary)
                    HStack(spacing: 10) {
                        ForEach([Language.ar, Language.de, Language.fa], id: \.self) { lang in
                            Button(BiDiFormatting.languageDisplayName(lang)) {
                                model.confirmPendingImport(language: lang)
                            }
                        }
                        Spacer()
                        Button("Cancel") { model.pendingLanguagePrompt = nil }
                    }
                }
                .padding(20)
                .frame(width: 420)
            }
        }
    }

    private func chooseFile() {
        let panel = NSOpenPanel()
        panel.canChooseFiles = true
        panel.canChooseDirectories = true
        panel.allowsMultipleSelection = false
        if panel.runModal() == .OK, let url = panel.url {
            model.beginImport(url: url)
        }
    }

    private func detailLine(_ dict: DictionaryInfo) -> String {
        let parts = [
            BiDiFormatting.languageDisplayName(dict.meta.language),
            "\(dict.entryCount) entries",
            formatBytes(dict.sizeBytes),
            dict.meta.license,
        ].compactMap { $0 }.filter { !$0.isEmpty }
        return parts.joined(separator: " · ")
    }

    private func formatBytes(_ bytes: UInt64) -> String {
        ByteCountFormatter.string(fromByteCount: Int64(bytes), countStyle: .file)
    }
}
