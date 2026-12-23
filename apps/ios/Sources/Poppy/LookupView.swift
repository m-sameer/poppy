import SwiftUI
import PoppyCore
import PoppyBridge

/// The primary lookup surface: query field + optional context + language hint, then ranked parses
/// with lemma, gloss, the BiDi morpheme chip bar, and UniMorph tags (`SPEC.md §3`, `§8.3`).
struct LookupView: View {
    @ObservedObject private var coordinator: AppCoordinator
    @StateObject private var viewModel: AnalysisViewModel
    @State private var surface: String = ""
    @State private var context: String = ""
    @State private var selectedHint: Language = .de
    @FocusState private var queryFocused: Bool

    init(coordinator: AppCoordinator) {
        _coordinator = ObservedObject(wrappedValue: coordinator)
        _viewModel = StateObject(wrappedValue: AnalysisViewModel(coordinator: coordinator))
    }

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 14) {
                querySection
                resultsSection
            }
            .padding(16)
        }
        .background(Color.primary.opacity(0.05))
        .navigationTitle("Poppy")
    }

    // MARK: - Query

    @ViewBuilder
    private var querySection: some View {
        TextField("Type or paste a word", text: $surface, axis: .vertical)
            .textFieldStyle(.roundedBorder)
            .focused($queryFocused)
            #if os(iOS)
            .textInputAutocapitalization(.never)
            #endif
            .autocorrectionDisabled()
            .font(.system(size: 18))

        VStack(alignment: .leading, spacing: 6) {
            Text("Context sentence (optional)")
                .font(.caption)
                .foregroundColor(.secondary)
            TextField("Surrounding sentence improves disambiguation", text: $context, axis: .vertical)
                .textFieldStyle(.roundedBorder)
                #if os(iOS)
            .textInputAutocapitalization(.never)
            #endif
        }

        HStack {
            Picker("Language hint", selection: $selectedHint) {
                ForEach(hintOptions, id: \.self) { lang in
                    Text(BiDiFormatting.languageBadgeCode(lang)).tag(lang)
                }
            }
            .pickerStyle(.menu)

            Spacer()

            Button {
                let trimmed = surface.trimmingCharacters(in: .whitespacesAndNewlines)
                guard !trimmed.isEmpty else {
                    viewModel.status = .error(title: "Empty Query", detail: "Enter a word to analyze.")
                    return
                }
                queryFocused = false
                viewModel.analyze(surface: trimmed, contextSentence: context.isEmpty ? nil : context, languageHint: selectedHint)
            } label: {
                Text("Analyze")
                    .font(.headline)
                    .padding(.horizontal, 20)
                    .padding(.vertical, 8)
            }
            .buttonStyle(.borderedProminent)
        }

        QuickSampleStrip(selectedHint: $selectedHint)
    }

    // MARK: - Results

    @ViewBuilder
    private var resultsSection: some View {
        switch viewModel.status {
        case .idle:
            emptyState
        case .loading(let surface):
            HStack {
                ProgressView()
                Text("Analyzing \(BiDiFormatting.isolate(surface))…")
                    .font(.callout)
                    .foregroundColor(.secondary)
            }
            .padding(.vertical, 8)
        case .error(let title, let detail):
            errorBox(title: title, detail: detail)
        case .loaded(let response):
            parsedBody(response: response)
        }
    }

    private var emptyState: some View {
        VStack(alignment: .leading, spacing: 8) {
            Text("No analysis yet")
                .font(.headline)
            Text("Type a word in any of the 5 supported languages, optionally with its context sentence, then tap Analyze.")
                .font(.callout)
                .foregroundColor(.secondary)
                .fixedSize(horizontal: false, vertical: true)
        }
        .padding(.vertical, 10)
    }

    private func errorBox(title: String, detail: String) -> some View {
        VStack(alignment: .leading, spacing: 8) {
            Label(title, systemImage: "exclamationmark.triangle.fill")
                .font(.headline)
                .foregroundColor(.orange)
            Text(BiDiFormatting.isolate(detail))
                .font(.callout)
                .foregroundColor(.secondary)
                .fixedSize(horizontal: false, vertical: true)
        }
        .padding(10)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(Color.orange.opacity(0.12), in: RoundedRectangle(cornerRadius: 10))
    }

    private func parsedBody(response: AnalysisResponse) -> AnyView {
        let parses = response.parses
        guard !parses.isEmpty else {
            return AnyView(
                VStack(alignment: .leading, spacing: 6) {
                    Text("No morphological parses found")
                        .font(.headline)
                    Text("Normalized token: \(BiDiFormatting.isolate(response.normalizedSurface))")
                        .font(.callout)
                        .foregroundColor(.secondary)
                }
                .padding(.vertical, 6)
            )
        }

        let active = parses[min(max(0, viewModel.selectedParseIndex), parses.count - 1)]

        return AnyView(
            VStack(alignment: .leading, spacing: 10) {
                // Ranked parse switcher.
                if parses.count > 1 {
                    ScrollView(.horizontal, showsIndicators: false) {
                        HStack(spacing: 6) {
                            ForEach(Array(parses.enumerated()), id: \.offset) { index, parse in
                                let selected = index == viewModel.selectedParseIndex
                                Button {
                                    viewModel.selectedParseIndex = index
                                } label: {
                                    HStack(spacing: 4) {
                                        Text("#\(parse.rank)").font(.system(size: 10, weight: .bold, design: .monospaced))
                                        Text(BiDiFormatting.isolate(parse.lemma)).font(.system(size: 12, weight: selected ? .semibold : .regular))
                                        Text(posShort(parse.pos)).font(.system(size: 9, weight: .medium))
                                    }
                                    .padding(.horizontal, 8)
                                    .padding(.vertical, 4)
                                    .background(RoundedRectangle(cornerRadius: 6).fill(selected ? Color.accentColor : Color.primary.opacity(0.07)))
                                    .foregroundColor(selected ? .white : .primary)
                                }
                                .buttonStyle(.plain)
                            }
                        }
                    }
                }

                // Lemma + unvocalized + POS + gloss.
                VStack(alignment: .leading, spacing: 6) {
                    HStack(alignment: .firstTextBaseline, spacing: 8) {
                        Text(BiDiFormatting.isolate(active.lemma))
                            .font(BiDiFormatting.surfaceFont(for: active.language, size: 20, weight: .bold, surface: active.lemma))
                        if let unvoc = active.lemmaUnvocalized, !unvoc.isEmpty, unvoc != active.lemma {
                            Text("(\(BiDiFormatting.isolate(unvoc)))")
                                .font(BiDiFormatting.surfaceFont(for: active.language, size: 14, weight: .regular, surface: unvoc))
                                .foregroundColor(.secondary)
                        }
                        Text(posShort(active.pos))
                            .font(.system(size: 10, weight: .semibold, design: .monospaced))
                            .padding(.horizontal, 6)
                            .padding(.vertical, 2)
                            .background(RoundedRectangle(cornerRadius: 4).fill(Color.secondary.opacity(0.16)))
                            .foregroundColor(.secondary)
                        Spacer()
                        Text(String(format: "%.0f%%", active.score * 100))
                            .font(.system(size: 10, weight: .medium, design: .monospaced))
                            .foregroundColor(.secondary)
                    }
                    if !active.gloss.isEmpty {
                        Text(active.gloss)
                            .font(.body)
                            .foregroundColor(.primary)
                            .fixedSize(horizontal: false, vertical: true)
                    }
                }

                // BiDi-safe morpheme chip bar.
                MorphemeChipBar(morphemes: active.morphemes, language: active.language)

                // UniMorph 4.0 tags.
                if !active.unimorphTags.isEmpty {
                    ScrollView(.horizontal, showsIndicators: false) {
                        HStack(spacing: 4) {
                            ForEach(active.unimorphTags, id: \.self) { tag in
                                Text(tag)
                                    .font(.system(size: 10, weight: .medium, design: .monospaced))
                                    .padding(.horizontal, 6)
                                    .padding(.vertical, 2)
                                    .background(RoundedRectangle(cornerRadius: 4).fill(Color.primary.opacity(0.07)))
                                    .foregroundColor(.secondary)
                            }
                        }
                    }
                }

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

                Text("Latency: \(formatLatency(response.elapsedUs))")
                    .font(.system(size: 10, design: .monospaced))
                    .foregroundColor(.secondary)
            }
        )
    }

    // MARK: - Helpers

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

    private var hintOptions: [Language] { [.de, .en, .ar, .fa, .ur] }

    private func posShort(_ pos: PartOfSpeech) -> String {
        switch pos {
        case .noun: return "NOUN"; case .verb: return "VERB"; case .adj: return "ADJ"
        case .adv: return "ADV"; case .pron: return "PRON"; case .adp: return "ADP"
        case .conj: return "CONJ"; case .part: return "PART"; case .det: return "DET"
        case .num: return "NUM"; case .propn: return "PROPN"; case .intj: return "INTJ"
        case .aux: return "AUX"; case .unknown: return "UNK"
        }
    }

    private func formatLatency(_ elapsedUs: UInt64) -> String {
        elapsedUs < 1000 ? "\(elapsedUs) µs" : String(format: "%.1f ms", Double(elapsedUs) / 1000.0)
    }
}

/// Quick-tap chips for one representative query per language, so users can explore all scripts.
private struct QuickSampleStrip: View {
    @Binding var selectedHint: Language

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            Text("Try a sample")
                .font(.caption)
                .foregroundColor(.secondary)
            ScrollView(.horizontal, showsIndicators: false) {
                HStack(spacing: 6) {
                    ForEach(QuickSamples.all, id: \.language) { sample in
                        Button {
                            selectedHint = sample.language
                        } label: {
                            HStack(spacing: 4) {
                                Text(BiDiFormatting.languageBadgeCode(sample.language))
                                    .font(.system(size: 9, weight: .bold, design: .rounded))
                                Text(BiDiFormatting.isolate(sample.surface)).font(.system(size: 12, weight: .semibold))
                            }
                            .padding(.horizontal, 8)
                            .padding(.vertical, 5)
                            .background(RoundedRectangle(cornerRadius: 8).fill(Color.primary.opacity(0.08)))
                            .foregroundColor(.primary)
                        }
                        .buttonStyle(.plain)
                    }
                }
            }
        }
    }
}
