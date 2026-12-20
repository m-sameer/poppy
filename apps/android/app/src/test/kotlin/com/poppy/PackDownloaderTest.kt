package com.poppy

import com.poppy.storage.PackDownloader
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class PackDownloaderTest {

    @Test
    fun officialCatalogCoversAllTwelveLanguagesWithHttpsUrls() {
        val codes = PackDownloader.OFFICIAL_PACKS.map { it.code }.toSet()
        assertEquals(
            setOf("de", "en", "ar", "fa", "ur", "he", "hi", "az", "sd", "pa", "bn", "tr"),
            codes,
        )
        PackDownloader.OFFICIAL_PACKS.forEach { entry ->
            val url = entry.downloadUrl()
            assertTrue("Expected HTTPS URL: $url", url.startsWith("https://"))
            assertTrue("Expected .poppypack.zip suffix: $url", url.endsWith("${entry.code}.poppypack.zip"))
        }
    }

    @Test
    fun parseSha256SumsHandlesStandardAndPathPrefixedLines() {
        val hashA = "a".repeat(64)
        val hashB = "b".repeat(64)
        val sample = """
            # comment line
            $hashA  de.poppypack.zip
            $hashB *dist/packs/fa.poppypack.zip
            invalid-short-line foo.zip
        """.trimIndent()

        val parsed = PackDownloader.parseSha256Sums(sample)
        assertEquals(2, parsed.size)
        assertEquals(hashA, parsed["de.poppypack.zip"])
        assertEquals(hashB, parsed["fa.poppypack.zip"])
    }
}
