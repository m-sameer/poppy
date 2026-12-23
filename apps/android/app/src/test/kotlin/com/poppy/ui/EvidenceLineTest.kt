package com.poppy.ui

import com.poppy.bridge.generated.CandidateParse
import com.poppy.bridge.generated.Evidence
import com.poppy.bridge.generated.Language
import com.poppy.bridge.generated.PartOfSpeech
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class EvidenceLineTest {
    private fun parse(
        evidence: Evidence,
        sources: List<String> = emptyList(),
        vocalized: String? = null,
        translit: String? = null,
    ) = CandidateParse(
        rank = 1u,
        language = Language.UR,
        score = 1f,
        lemma = "علم",
        lemmaUnvocalized = null,
        pos = PartOfSpeech.NOUN,
        gloss = "knowledge",
        root = null,
        pattern = null,
        morphemes = emptyList(),
        unimorphTags = emptyList(),
        notes = null,
        etymology = null,
        literaryExamples = emptyList(),
        evidence = evidence,
        sources = sources,
        vocalized = vocalized,
        translit = translit,
    )

    @Test
    fun namesTheSupportAndEverySource() {
        assertEquals("Listed in the source · A · B", evidenceLine(parse(Evidence.ATTESTED, listOf("A", "B"))))
        assertEquals("Guess from the word’s parts", evidenceLine(parse(Evidence.CONJECTURED)))
    }

    @Test
    fun isolatesEachScriptInTheReading() {
        assertNull(readingLine(parse(Evidence.ATTESTED)))
        assertEquals(
            "\u2068عِلْم\u2069 · \u2068\u02bfilm\u2069",
            readingLine(parse(Evidence.ATTESTED, vocalized = "عِلْم", translit = "\u02bfilm")),
        )
    }
}
