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
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    public init(
        results: [DictionaryResult],
        errorMessage: String? = nil,
        onCopyCitation: @escaping (DictionaryResult, DictionaryEntry) -> Void = { _, _ in }
    ) {
        self.results = results
        self.errorMessage = errorMessage
        self.onCopyCitation = onCopyCitation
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
                                            Text(BiDiFormatting.isolate(item.preview))
                                                .readingFont(14)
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
        VStack(alignment: .leading, spacing: 6) {
            HStack(alignment: .firstTextBaseline, spacing: 8) {
                ScriptText(entry.headword, result.dictionary.meta.language, 19, weight: .bold)
                if let wc = entry.wordClass, !wc.isEmpty {
                    Text(wc)
                        .font(.system(size: 13))
                        .foregroundColor(ReadingColor.quiet)
                }
            }
            .environment(\.layoutDirection, .leftToRight)

            ForEach(Array(entry.blocks.enumerated()), id: \.offset) { bIdx, block in
                blockView(block, index: bIdx + 1)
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
                let key = "\(result.dictionary.id)|\(entry.headword)|\(entry.sourceId ?? "")"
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
        let rendered = Self.formatRuns(block.runs)
        switch block.kind {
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
                .italic()
                .foregroundColor(ReadingColor.quiet)
                .padding(.leading, 16)
                .fixedSize(horizontal: false, vertical: true)
        case .note:
            rendered
                .font(.system(size: 13))
                .foregroundColor(ReadingColor.quiet)
                .fixedSize(horizontal: false, vertical: true)
        case .text:
            rendered
                .fixedSize(horizontal: false, vertical: true)
        }
    }

    /// Formats styled runs, wrapping every studied-language run in Unicode FSI/PDI (`U+2068`…`U+2069`).
    public static func formatRuns(_ runs: [DictRun]) -> Text {
        runs.reduce(Text("")) { acc, run in
            let safe = run.studied ? BiDiFormatting.isolate(run.text) : run.text
            var t = Text(safe)
            switch run.style {
            case .bold: t = t.bold()
            case .italic: t = t.italic()
            case .plain: break
            }
            return acc + t
        }
    }

    /// Pure string helper for testing BiDi isolation of studied runs.
    public static func isolatedRunText(_ run: DictRun) -> String {
        run.studied ? BiDiFormatting.isolate(run.text) : run.text
    }
}
