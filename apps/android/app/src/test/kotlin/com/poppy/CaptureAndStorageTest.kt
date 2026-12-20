package com.poppy

import com.poppy.capture.AccessibilityCaptureProvider
import com.poppy.capture.CapturedText
import com.poppy.capture.SelectionTrimmer
import com.poppy.storage.BundledPackSource
import com.poppy.storage.PackStorageException
import com.poppy.storage.PackStorageManager
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Assert.fail
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import java.io.ByteArrayInputStream
import java.io.ByteArrayOutputStream
import java.io.InputStream
import java.util.zip.ZipEntry
import java.util.zip.ZipOutputStream

class CaptureAndStorageTest {
    @get:Rule
    val tempFolder = TemporaryFolder()

    @Test
    fun selectionTrimmerCleansPunctuationAndPreservesScriptsAndZwnj() {
        assertEquals(
            CapturedText(surface = "Arbeitsvertragsrecht", context = null),
            SelectionTrimmer.fromRawSelection("  „Arbeitsvertragsrecht“, "),
        )
        assertEquals(
            CapturedText(surface = "وبكتابهم", context = null),
            SelectionTrimmer.fromRawSelection("«وبكتابهم»."),
        )
        // Preserve ZWNJ (U+200C) and Urdu ezafe kasra (U+0650)
        assertEquals(
            CapturedText(surface = "نمی\u200Cتوانستم", context = null),
            SelectionTrimmer.fromRawSelection("نمی\u200Cتوانستم!"),
        )
        assertEquals(
            CapturedText(surface = "وزیر\u0650اعظم", context = null),
            SelectionTrimmer.fromRawSelection("وزیر\u0650اعظم۔"),
        )
        // Multi-word selection retains full context
        assertEquals(
            CapturedText(surface = "Das", context = "Das Arbeitsvertragsrecht"),
            SelectionTrimmer.fromRawSelection("  Das Arbeitsvertragsrecht  "),
        )
        assertNull(SelectionTrimmer.fromRawSelection("   ...   "))
        assertNull(SelectionTrimmer.fromRawSelection(null))
    }

    @Test
    fun accessibilityCaptureProviderHookContract() {
        val defaultStub = AccessibilityCaptureProvider()
        assertNull(defaultStub.capture())

        val customProvider = AccessibilityCaptureProvider {
            CapturedText(surface = "Häuser", context = "Die alten Häuser wurden renoviert.")
        }
        assertEquals("Häuser", customProvider.capture()?.surface)
    }

    @Test
    fun packStorageExtractsOnceAndSkipsWhenUpToDate() {
        val filesMap = mutableMapOf(
            "de.pack" to mutableMapOf(
                "manifest.json" to """{"lang":"de","pack_version":"0.1.0"}""".toByteArray(),
                "lexicon.db" to byteArrayOf(1, 2, 3, 4),
            ),
        )
        val fakeSource = object : BundledPackSource {
            override fun listPackDirectories(): List<String> = filesMap.keys.toList()
            override fun listPackFiles(packDirName: String): List<String> =
                filesMap[packDirName]?.keys?.toList() ?: emptyList()
            override fun openPackFile(packDirName: String, fileName: String): InputStream =
                ByteArrayInputStream(filesMap.getValue(packDirName).getValue(fileName))
        }

        val root = tempFolder.newFolder("packs")
        val manager = PackStorageManager(root, fakeSource)

        val first = manager.ensureBundledPacksExtracted()
        assertEquals(listOf("de.pack"), first.extractedPacks)
        assertTrue(first.skippedPacks.isEmpty())
        assertEquals(1, manager.listInstalledPackDirs().size)

        // Second run should skip unchanged pack
        val second = manager.ensureBundledPacksExtracted()
        assertTrue(second.extractedPacks.isEmpty())
        assertEquals(listOf("de.pack"), second.skippedPacks)

        // Updating manifest triggers re-extraction
        filesMap["de.pack"]!!["manifest.json"] = """{"lang":"de","pack_version":"0.2.0"}""".toByteArray()
        val third = manager.ensureBundledPacksExtracted()
        assertEquals(listOf("de.pack"), third.extractedPacks)
    }

    @Test
    fun packStorageImportsValidZipAndBlocksZipSlip() {
        val root = tempFolder.newFolder("packs-import")
        val manager = PackStorageManager(root, bundledSource = null)

        val validZip = buildZip(
            "ar.pack/manifest.json" to """{"lang":"ar"}""".toByteArray(),
            "ar.pack/lexicon.db" to byteArrayOf(9, 8, 7),
        )
        val installed = manager.importPackArchive(ByteArrayInputStream(validZip))
        assertEquals(listOf("ar.pack"), installed)
        assertEquals(listOf("ar.pack"), manager.listInstalledPackDirs().map { it.name })

        // Zip-slip attempt must be rejected
        val maliciousZip = buildZip(
            "../escape.txt" to "nope".toByteArray(),
        )
        try {
            manager.importPackArchive(ByteArrayInputStream(maliciousZip))
            fail("Expected PackStorageException for zip-slip entry")
        } catch (e: PackStorageException) {
            assertTrue(e.message!!.contains("Unsafe path"))
        }

        // Archive without manifest.json / lexicon.db must be rejected
        val invalidZip = buildZip("readme.txt" to "hello".toByteArray())
        try {
            manager.importPackArchive(ByteArrayInputStream(invalidZip))
            fail("Expected PackStorageException for invalid pack archive")
        } catch (e: PackStorageException) {
            assertTrue(e.message!!.contains("missing manifest.json"))
        }
    }

    private fun buildZip(vararg entries: Pair<String, ByteArray>): ByteArray {
        val baos = ByteArrayOutputStream()
        ZipOutputStream(baos).use { zos ->
            for ((name, bytes) in entries) {
                zos.putNextEntry(ZipEntry(name))
                zos.write(bytes)
                zos.closeEntry()
            }
        }
        return baos.toByteArray()
    }
}
