package com.poppy.bridge

import com.poppy.bridge.generated.AnalysisResponse
import com.poppy.bridge.generated.ClassicalArticle
import com.poppy.bridge.generated.Language
import com.poppy.bridge.generated.MorphEngine
import com.poppy.bridge.generated.PackInfo
import com.poppy.bridge.generated.SentenceAnalysisResponse

/**
 * Thin Kotlin wrapper over the UniFFI-generated [MorphEngine] (`SPEC.md §7.2`).
 * Contains zero morphological logic.
 */
class MorphEngineBridge(packsDir: String) : AutoCloseable {
    private val engine: MorphEngine = MorphEngine.open(packsDir)

    fun loadedPacks(): List<PackInfo> = engine.loadedPacks()

    fun analyze(
        surface: String,
        languageHint: Language? = null,
        maxParses: UByte = 5u,
    ): AnalysisResponse = engine.analyze(surface, languageHint, maxParses)

    fun analyzeWithContext(
        surface: String,
        contextSentence: String,
        cursorUtf16Offset: UInt? = null,
        languageHint: Language? = null,
        maxParses: UByte = 5u,
    ): AnalysisResponse = engine.analyzeWithContext(
        surface = surface,
        contextSentence = contextSentence,
        cursorUtf16Offset = cursorUtf16Offset,
        languageHint = languageHint,
        maxParses = maxParses,
    )

    fun analyzeSentence(
        text: String,
        languageHint: Language? = null,
        maxParsesPerToken: UByte = 5u,
    ): SentenceAnalysisResponse = engine.analyzeSentence(text, languageHint, maxParsesPerToken)

    fun classicalArticles(root: String): List<ClassicalArticle> = engine.classicalArticles(root)

    override fun close() {
        engine.close()
    }
}
