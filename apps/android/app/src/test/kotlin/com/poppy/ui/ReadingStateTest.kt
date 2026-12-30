package com.poppy.ui

import com.poppy.bridge.MorphEngineBridge
import com.poppy.bridge.generated.Language
import com.poppy.bridge.generated.formLabel
import com.poppy.bridge.generated.partLabel
import org.junit.Assert.assertEquals
import org.junit.Test

class ReadingStateTest {
    private fun link(word: Int, head: Int) = DependencyArc(word, head, "dep", isRoot = word == head)

    @Test
    fun outlinePutsEachWordUnderItsHead() {
        // Die Autorin erklärt das Wort
        val rows = sentenceOutline(5, listOf(link(0, 1), link(1, 2), link(2, 2), link(3, 4), link(4, 2)))
        assertEquals(listOf(2, 1, 0, 4, 3), rows.map { it.tokenIndex })
        assertEquals(listOf(0, 1, 2, 1, 2), rows.map { it.depth })
    }

    @Test
    fun outlineListsEveryWordOnceWhateverTheLinks() {
        assertEquals(listOf(0, 1, 2), sentenceOutline(3, emptyList()).map { it.tokenIndex })
        val loop = sentenceOutline(3, listOf(link(0, 1), link(1, 0), link(2, 2)))
        assertEquals(setOf(0, 1, 2), loop.map { it.tokenIndex }.toSet())
        assertEquals(3, loop.size)
    }

    @Test
    fun rootAndPatternShareOnePieceShowingTheWrittenLetters() {
        MorphEngineBridge(System.getProperty("poppy.packs.dir")!!).use { engine ->
            val response = engine.analyze("وبكتابهم", Language.AR, 5u)
            val parts = wordParts(response.parses.first(), response.normalizedSurface)
            assertEquals(
                listOf("و", "ب", "كتاب", "هم").map(BiDiFormatting::isolate),
                parts.map { it.text },
            )
            assertEquals(listOf("and", "with/by", "book", "their"), parts.map { partLabel(it.gloss) })
        }
    }

    @Test
    fun germanCompoundsSplitAtRealWords() {
        MorphEngineBridge(System.getProperty("poppy.packs.dir")!!).use { engine ->
            val response = engine.analyze("Sprachwissenschaft", Language.DE, 5u)
            val parse = response.parses.first()
            assertEquals(
                listOf("Sprach", "wissen", "schaft").map(BiDiFormatting::isolate),
                wordParts(parse, response.normalizedSurface).map { it.text },
            )
            assertEquals("noun, feminine singular", formLabel(parse.language, parse.pos, parse.unimorphTags))
        }
    }

    @Test
    fun otherReadingsNeverRepeatWhatIsOnScreen() {
        MorphEngineBridge(System.getProperty("poppy.packs.dir")!!).use { engine ->
            val parses = engine.analyze("کتاب‌ها", Language.FA, 5u).parses
            val lines = otherReadings(parses, 0).map { Triple(headword(it.parse), it.parse.gloss, it.detail) }
            assertEquals(lines.distinct(), lines)
            assertEquals(emptyList<OtherReading>(), otherReadings(emptyList(), 0))
        }
    }
}
