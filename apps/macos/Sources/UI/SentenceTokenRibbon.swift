import PoppyBridge
import SwiftUI

/// Interactive RTL/LTR word ribbon for sentence-level analysis (`FSI`/`PDI` isolated).
public struct SentenceTokenRibbon: View {
    public let tokens: [TokenAnalysis]
    public let selectedIndex: Int
    public let language: Language
    public let sentenceText: String
    public let onSelectToken: (Int) -> Void

    public init(
        tokens: [TokenAnalysis],
        selectedIndex: Int,
        language: Language,
        sentenceText: String,
        onSelectToken: @escaping (Int) -> Void
    ) {
        self.tokens = tokens
        self.selectedIndex = selectedIndex
        self.language = language
        self.sentenceText = sentenceText
        self.onSelectToken = onSelectToken
    }

    public var body: some View {
        let direction = BiDiFormatting.layoutDirection(for: language, surface: sentenceText)

        ScrollView(.horizontal, showsIndicators: false) {
            HStack(spacing: 6) {
                ForEach(Array(tokens.enumerated()), id: \.offset) { idx, tok in
                    let isSelected = idx == selectedIndex
                    Button(action: { onSelectToken(idx) }) {
                        Text(BiDiFormatting.isolate(tok.surface))
                            .font(
                                BiDiFormatting.surfaceFont(
                                    for: language,
                                    size: 13,
                                    weight: isSelected ? .bold : .medium,
                                    surface: tok.surface
                                )
                            )
                            .padding(.horizontal, 9)
                            .padding(.vertical, 4)
                            .background(
                                RoundedRectangle(cornerRadius: 7, style: .continuous)
                                    .fill(isSelected ? Color.accentColor : Color.primary.opacity(0.07))
                            )
                            .foregroundColor(isSelected ? .white : .primary)
                    }
                    .buttonStyle(.plain)
                }
            }
            .padding(.vertical, 2)
        }
        .environment(\.layoutDirection, direction)
    }
}
