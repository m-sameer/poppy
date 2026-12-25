import Foundation

/// Thin Swift wrapper over the UniFFI-generated `MorphEngine` (`SPEC.md §7.2`).
/// Contains zero morphological logic.
public final class MorphEngineBridge: @unchecked Sendable {
    private let engine: MorphEngine

    public init(packsDir: String) throws {
        self.engine = try MorphEngine.open(packsDir: packsDir)
    }

    public func loadedPacks() -> [PackInfo] {
        engine.loadedPacks()
    }

    public func analyze(
        surface: String,
        languageHint: Language? = nil,
        maxParses: UInt8 = 5
    ) throws -> AnalysisResponse {
        try engine.analyze(
            surface: surface,
            languageHint: languageHint,
            maxParses: maxParses
        )
    }

    /// Sentence-level analysis for the token ribbon (per-token parses with
    /// spans). Thin delegation only — analysis stays in morph-core.
    public func analyzeSentence(
        text: String,
        languageHint: Language? = nil,
        maxParsesPerToken: UInt8 = 5
    ) throws -> SentenceAnalysisResponse {
        try engine.analyzeSentence(
            text: text,
            languageHint: languageHint,
            maxParsesPerToken: maxParsesPerToken
        )
    }

    public func analyzeWithContext(
        surface: String,
        contextSentence: String,
        cursorUtf16Offset: UInt32? = nil,
        languageHint: Language? = nil,
        maxParses: UInt8 = 5
    ) throws -> AnalysisResponse {
        try engine.analyzeWithContext(
            surface: surface,
            contextSentence: contextSentence,
            cursorUtf16Offset: cursorUtf16Offset,
            languageHint: languageHint,
            maxParses: maxParses
        )
    }

    /// What the medieval dictionaries say about an Arabic root.
    public func classicalArticles(root: String) throws -> [ClassicalArticle] {
        try engine.classicalArticles(root: root)
    }

    /// Traditional morphology of an Arabic reading; nil when the pack has nothing to say.
    public func sarf(of parse: CandidateParse) throws -> Sarf? {
        try engine.sarf(parse: parse)
    }
}
