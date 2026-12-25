import Foundation
import PoppyBridge

/// One lookup as the app and its extensions show it.
public extension Reading {
    /// Looks up a word, or a sentence starting with its first word. Blocking:
    /// call it off the main thread.
    static func lookUp(
        _ text: String,
        in engine: MorphEngineBridge,
        languageHint: Language? = nil
    ) throws -> Reading {
        let text = text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard text.contains(where: \.isWhitespace) else {
            return Reading(response: try engine.analyze(surface: text, languageHint: languageHint))
        }
        let sentence = try engine.analyzeSentence(text: text, languageHint: languageHint)
        guard let first = sentence.tokens.first else {
            return Reading(response: try engine.analyze(surface: text, languageHint: languageHint))
        }
        return Reading(
            response: DependencyArcs.responseForToken(
                sentence: sentence, token: first, baseElapsedUs: sentence.elapsedUs
            ),
            tokens: sentence.tokens,
            arcs: DependencyArcs.build(tokens: sentence.tokens, sentences: sentence.sentences),
            phrases: sentence.phrases,
            sentenceLanguage: sentence.dominantLanguage
        )
    }

    /// Shows the sentence word at `index`; does nothing for a bad index.
    mutating func selectToken(_ index: Int) {
        guard tokens.indices.contains(index) else { return }
        let token = tokens[index]
        response = AnalysisResponse(
            querySurface: token.surface,
            normalizedSurface: token.normalizedSurface,
            detectedScript: token.detectedScript,
            languageCandidates: response.languageCandidates,
            parses: token.parses,
            elapsedUs: response.elapsedUs
        )
        selectedParseIndex = 0
        selectedTokenIndex = index
    }
}
