import Foundation
import PoppyBridge

/// One link between two words of a sentence (`SPEC.md §8.4`).
///
/// `dependentIndex` and `headIndex` are **global** token indices into the token
/// list. For root tokens `isRoot` is `true` and `headIndex == dependentIndex`;
/// the UI keys off `isRoot` structurally, never off `label` (the model is not
/// required to emit the literal label "root").
public struct DependencyArc: Equatable, Sendable {
    public let dependentIndex: Int
    public let headIndex: Int
    public let label: String
    public let isRoot: Bool

    public init(dependentIndex: Int, headIndex: Int, label: String, isRoot: Bool) {
        self.dependentIndex = dependentIndex
        self.headIndex = headIndex
        self.label = label
        self.isRoot = isRoot
    }
}

/// Maps engine sentence analysis into drawable arcs (`SPEC.md §8.4`).
///
/// `TokenSyntax.head` is a 0-based index **within the token's own sentence**
/// (root tokens point at themselves); this builder resolves it to a global
/// token index using the sentence spans, mirroring the engine's own token/sentence
/// overlap test (`morph-core` `attach_syntax`).
///
/// Pure index arithmetic — zero morphological logic (`AGENTS.md §2`). Tokens
/// without syntax (non-syntax pack, single-token sentence, tokens beyond the
/// model length cap) simply produce no arc; a head index outside the sentence
/// is skipped defensively.
public enum DependencyArcs {
    /// Shown with every sentence outline that has links (`SPEC.md §8.4`).
    public static let caution =
        "Links are automatic and can be wrong. Check them before citing."

    public static func build(tokens: [TokenAnalysis], sentences: [SentenceSplit]) -> [DependencyArc] {
        var arcs: [DependencyArc] = []
        for sent in sentences {
            let start = Int(sent.span.utf16Start)
            let end = Int(sent.span.utf16End)
            let idxs = tokens.indices.filter { i in
                let t = Int(tokens[i].span.utf16Start)
                return t >= start && t < end
            }
            guard idxs.count >= 2 else { continue }
            for (k, ti) in idxs.enumerated() {
                guard let syntax = tokens[ti].syntax else { continue }
                let head = Int(syntax.head)
                guard idxs.indices.contains(head) else { continue }
                arcs.append(
                    DependencyArc(
                        dependentIndex: ti,
                        headIndex: idxs[head],
                        label: syntax.relation,
                        isRoot: head == k
                    )
                )
            }
        }
        return arcs
    }

    /// Ribbon preselection: first token whose surface (or normalized surface)
    /// equals the looked-up word, else the first token.
    public static func preselectedTokenIndex(tokens: [TokenAnalysis], surface: String) -> Int {
        tokenIndex(tokens: tokens, surface: surface) ?? 0
    }

    /// The token that was looked up, or nil when the sentence does not hold it.
    /// `cursorUtf16Offset` tells repeated words apart ("der … der").
    public static func tokenIndex(
        tokens: [TokenAnalysis],
        surface: String,
        cursorUtf16Offset: UInt32? = nil
    ) -> Int? {
        func matches(_ token: TokenAnalysis) -> Bool {
            token.surface == surface || token.normalizedSurface == surface
        }
        if let cursor = cursorUtf16Offset,
           let exact = tokens.firstIndex(where: {
               matches($0) && $0.span.utf16Start <= cursor && cursor < $0.span.utf16End
           })
        {
            return exact
        }
        return tokens.firstIndex(where: matches)
    }

    /// Single-word `AnalysisResponse` for a ribbon token (token-swap pattern
    /// shared with `PopupViewModel.selectToken`), keeping the original
    /// single-word lookup's `baseElapsedUs`.
    public static func responseForToken(
        sentence: SentenceAnalysisResponse,
        token: TokenAnalysis,
        baseElapsedUs: UInt64
    ) -> AnalysisResponse {
        AnalysisResponse(
            querySurface: token.surface,
            normalizedSurface: token.normalizedSurface,
            detectedScript: token.detectedScript,
            languageCandidates: sentence.languageCandidates,
            parses: token.parses,
            elapsedUs: baseElapsedUs
        )
    }
}
