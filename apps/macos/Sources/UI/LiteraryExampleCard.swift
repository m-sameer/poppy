import PoppyBridge
import SwiftUI

/// BiDi-isolated literary example / couplet / idiom / proverb card.
public struct LiteraryExampleCard: View {
    public let example: LiteraryExample
    public let language: Language
    public var onAnalyzeWords: ((String) -> Void)?

    public init(
        example: LiteraryExample,
        language: Language,
        onAnalyzeWords: ((String) -> Void)? = nil
    ) {
        self.example = example
        self.language = language
        self.onAnalyzeWords = onAnalyzeWords
    }

    public var body: some View {
        let direction = BiDiFormatting.layoutDirection(for: language, surface: example.text)
        let lines = example.text.split(separator: "\n", omittingEmptySubsequences: true)

        VStack(alignment: .leading, spacing: 6) {
            HStack {
                Text(kindLabel)
                    .font(.system(size: 10, weight: .bold, design: .rounded))
                    .padding(.horizontal, 6)
                    .padding(.vertical, 2)
                    .background(Capsule().fill(Color.accentColor.opacity(0.15)))
                    .foregroundColor(.accentColor)

                Spacer()

                if let onAnalyzeWords {
                    Button(action: { onAnalyzeWords(example.text) }) {
                        Text("Analyze words →")
                            .font(.system(size: 11, weight: .semibold))
                            .foregroundColor(.accentColor)
                    }
                    .buttonStyle(.plain)
                }
            }

            VStack(alignment: direction == .rightToLeft ? .trailing : .leading, spacing: 2) {
                ForEach(Array(lines.enumerated()), id: \.offset) { _, line in
                    Text(BiDiFormatting.isolate(String(line)))
                        .font(BiDiFormatting.surfaceFont(for: language, size: 14, weight: .regular, surface: String(line)))
                        .frame(maxWidth: .infinity, alignment: direction == .rightToLeft ? .trailing : .leading)
                }
            }
            .environment(\.layoutDirection, direction)

            if let translation = example.translation, !translation.isEmpty {
                Text(translation)
                    .font(.caption.italic())
                    .foregroundColor(.secondary)
                    .fixedSize(horizontal: false, vertical: true)
            }

            if let attribution = example.attribution, !attribution.isEmpty {
                Text("— \(attribution)")
                    .font(.caption2)
                    .foregroundColor(.secondary.opacity(0.85))
            }
        }
        .padding(10)
        .background(
            RoundedRectangle(cornerRadius: 8, style: .continuous)
                .fill(Color.primary.opacity(0.05))
        )
        .overlay(
            RoundedRectangle(cornerRadius: 8, style: .continuous)
                .stroke(Color.primary.opacity(0.12), lineWidth: 0.6)
        )
    }

    private var kindLabel: String {
        switch example.kind {
        case .couplet: return "COUPLET"
        case .quote: return "QUOTE"
        case .idiom: return "IDIOM"
        case .proverb: return "PROVERB"
        case .usage: return "USAGE"
        }
    }
}
