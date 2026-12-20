package com.poppy.storage

import android.content.Context
import android.content.res.AssetManager
import java.io.File
import java.io.FileOutputStream
import java.io.IOException
import java.io.InputStream
import java.util.zip.ZipInputStream

/**
 * Typed storage error surfaced when pack extraction or import fails (`AGENTS.md §6.3`).
 */
class PackStorageException(message: String, cause: Throwable? = null) : Exception(message, cause)

/**
 * Source abstraction over bundled pack assets so [PackStorageManager] can be unit-tested
 * on the JVM without requiring Android framework mocks.
 */
interface BundledPackSource {
    /** Returns directory names under the bundled packs root (e.g. `["de.pack", "ar.pack"]`). */
    fun listPackDirectories(): List<String>

    /** Returns file names directly inside the given pack directory. */
    fun listPackFiles(packDirName: String): List<String>

    /** Opens an [InputStream] for a file inside a bundled pack directory. */
    fun openPackFile(packDirName: String, fileName: String): InputStream
}

/**
 * Android [AssetManager] implementation reading optional bundled packs from `assets/packs/`.
 */
class AndroidAssetPackSource(
    private val assetManager: AssetManager,
    private val assetRoot: String = "packs",
) : BundledPackSource {
    override fun listPackDirectories(): List<String> {
        val entries = assetManager.list(assetRoot) ?: return emptyList()
        return entries.filter { it.endsWith(".pack") }
    }

    override fun listPackFiles(packDirName: String): List<String> {
        val entries = assetManager.list("$assetRoot/$packDirName") ?: return emptyList()
        return entries.toList()
    }

    override fun openPackFile(packDirName: String, fileName: String): InputStream {
        return assetManager.open("$assetRoot/$packDirName/$fileName")
    }
}

/**
 * Summary of a first-run or refresh pack extraction pass.
 */
data class PackSyncReport(
    val packsDir: File,
    val extractedPacks: List<String>,
    val skippedPacks: List<String>,
)

/**
 * Manages offline language pack storage inside `context.filesDir/packs/` (`ROADMAP.md` Phase 5).
 *
 * - Copies bundled `.pack` directories from `assets/packs/` once on first run (skipping packs
 *   whose `manifest.json` already matches what is installed).
 * - Supports importing user-provided `.zip` / `.poppypack` archives with zip-slip protection.
 * - Never embeds pack data into native binaries (`AGENTS.md §2`).
 */
class PackStorageManager(
    val packsRootDir: File,
    private val bundledSource: BundledPackSource? = null,
) {
    /**
     * Ensures [packsRootDir] exists and copies any bundled `.pack` directories that are
     * missing or have an updated `manifest.json`.
     */
    fun ensureBundledPacksExtracted(): PackSyncReport {
        if (!packsRootDir.exists() && !packsRootDir.mkdirs()) {
            throw PackStorageException("Failed to create packs directory: ${packsRootDir.absolutePath}")
        }

        val source = bundledSource ?: return PackSyncReport(packsRootDir, emptyList(), emptyList())
        val extracted = mutableListOf<String>()
        val skipped = mutableListOf<String>()

        val packDirs = try {
            source.listPackDirectories()
        } catch (e: IOException) {
            throw PackStorageException("Failed to list bundled packs", e)
        }

        for (packName in packDirs) {
            val targetDir = File(packsRootDir, packName)
            val files = try {
                source.listPackFiles(packName)
            } catch (e: IOException) {
                throw PackStorageException("Failed to list files in bundled pack $packName", e)
            }
            if (!files.contains(MANIFEST_FILE) || !files.contains(LEXICON_FILE)) {
                continue
            }

            if (isAlreadyUpToDate(source, packName, targetDir)) {
                skipped.add(packName)
                continue
            }

            extractPackAtomically(source, packName, files, targetDir)
            extracted.add(packName)
        }

        return PackSyncReport(
            packsDir = packsRootDir,
            extractedPacks = extracted,
            skippedPacks = skipped,
        )
    }

    /**
     * Imports a user-provided `.zip` or `.poppypack` archive containing one or more `<lang>.pack/`
     * directories (or flat pack files if [fallbackPackName] is given) into [packsRootDir].
     *
     * Returns the list of installed pack directory names.
     */
    fun importPackArchive(
        archiveStream: InputStream,
        fallbackPackName: String? = null,
    ): List<String> {
        if (!packsRootDir.exists() && !packsRootDir.mkdirs()) {
            throw PackStorageException("Failed to create packs directory: ${packsRootDir.absolutePath}")
        }

        val stagingDir = File(packsRootDir, ".import-${System.nanoTime()}")
        if (!stagingDir.mkdirs()) {
            throw PackStorageException("Failed to create staging directory for pack import")
        }

        try {
            val canonicalStaging = stagingDir.canonicalPath + File.separator
            ZipInputStream(archiveStream).use { zis ->
                var entry = zis.nextEntry
                while (entry != null) {
                    if (!entry.isDirectory) {
                        val normalizedName = entry.name.trimStart('/')
                        if (normalizedName.isEmpty() || normalizedName.startsWith("__MACOSX/")) {
                            zis.closeEntry()
                            entry = zis.nextEntry
                            continue
                        }
                        val outFile = File(stagingDir, normalizedName)
                        if (!outFile.canonicalPath.startsWith(canonicalStaging)) {
                            throw PackStorageException("Unsafe path in pack archive: ${entry.name}")
                        }
                        outFile.parentFile?.mkdirs()
                        FileOutputStream(outFile).use { fos ->
                            zis.copyTo(fos)
                        }
                    }
                    zis.closeEntry()
                    entry = zis.nextEntry
                }
            }

            // Locate `<lang>.pack` subdirectories inside staging, or treat staging root as a pack.
            val discoveredPacks = findPackDirectories(stagingDir)
            val installedNames = mutableListOf<String>()

            if (discoveredPacks.isNotEmpty()) {
                for (stagedPack in discoveredPacks) {
                    val dest = File(packsRootDir, stagedPack.name)
                    replaceDirectoryAtomically(stagedPack, dest)
                    installedNames.add(stagedPack.name)
                }
            } else if (isValidPackDir(stagingDir)) {
                val packName = fallbackPackName?.takeIf { it.endsWith(".pack") }
                    ?: throw PackStorageException(
                        "Flat pack archive requires a <lang>.pack name (e.g. de.pack)"
                    )
                val dest = File(packsRootDir, packName)
                replaceDirectoryAtomically(stagingDir, dest)
                installedNames.add(packName)
            } else {
                throw PackStorageException(
                    "Archive does not contain a valid Poppy language pack (missing manifest.json or lexicon.db)"
                )
            }

            return installedNames
        } catch (e: PackStorageException) {
            throw e
        } catch (e: Exception) {
            throw PackStorageException("Failed to import language pack archive: ${e.message}", e)
        } finally {
            if (stagingDir.exists()) {
                stagingDir.deleteRecursively()
            }
        }
    }

    /**
     * Returns all valid installed `*.pack` directories under [packsRootDir].
     */
    fun listInstalledPackDirs(): List<File> {
        val children = packsRootDir.listFiles() ?: return emptyList()
        return children
            .filter { it.isDirectory && it.name.endsWith(".pack") && isValidPackDir(it) }
            .sortedBy { it.name }
    }

    private fun isAlreadyUpToDate(
        source: BundledPackSource,
        packName: String,
        targetDir: File,
    ): Boolean {
        val installedManifest = File(targetDir, MANIFEST_FILE)
        val installedLexicon = File(targetDir, LEXICON_FILE)
        if (!installedManifest.isFile || !installedLexicon.isFile) {
            return false
        }
        val bundledBytes = try {
            source.openPackFile(packName, MANIFEST_FILE).use { it.readBytes() }
        } catch (_: IOException) {
            return false
        }
        val installedBytes = try {
            installedManifest.readBytes()
        } catch (_: IOException) {
            return false
        }
        return bundledBytes.contentEquals(installedBytes)
    }

    private fun extractPackAtomically(
        source: BundledPackSource,
        packName: String,
        files: List<String>,
        targetDir: File,
    ) {
        val tempDir = File(packsRootDir, "$packName.tmp")
        if (tempDir.exists()) {
            tempDir.deleteRecursively()
        }
        if (!tempDir.mkdirs()) {
            throw PackStorageException("Failed to create temp directory for $packName")
        }

        try {
            for (fileName in files) {
                val outFile = File(tempDir, fileName)
                source.openPackFile(packName, fileName).use { input ->
                    FileOutputStream(outFile).use { output ->
                        input.copyTo(output)
                    }
                }
            }
            replaceDirectoryAtomically(tempDir, targetDir)
        } catch (e: Exception) {
            tempDir.deleteRecursively()
            if (e is PackStorageException) throw e
            throw PackStorageException("Failed to extract bundled pack $packName", e)
        }
    }

    private fun replaceDirectoryAtomically(sourceDir: File, destDir: File) {
        if (destDir.exists() && !destDir.deleteRecursively()) {
            throw PackStorageException("Failed to replace existing pack directory: ${destDir.name}")
        }
        if (!sourceDir.renameTo(destDir)) {
            // Fallback copy if rename crosses mount points
            sourceDir.copyRecursively(destDir, overwrite = true)
            sourceDir.deleteRecursively()
        }
    }

    private fun findPackDirectories(root: File): List<File> {
        val result = mutableListOf<File>()
        fun visit(dir: File) {
            if (dir != root && dir.name.endsWith(".pack") && isValidPackDir(dir)) {
                result.add(dir)
                return
            }
            dir.listFiles()?.filter { it.isDirectory }?.forEach { visit(it) }
        }
        visit(root)
        return result.sortedBy { it.name }
    }

    private fun isValidPackDir(dir: File): Boolean {
        return File(dir, MANIFEST_FILE).isFile && File(dir, LEXICON_FILE).isFile
    }

    companion object {
        const val MANIFEST_FILE = "manifest.json"
        const val LEXICON_FILE = "lexicon.db"

        fun forContext(context: Context): PackStorageManager {
            val packsDir = File(context.filesDir, "packs")
            return PackStorageManager(
                packsRootDir = packsDir,
                bundledSource = AndroidAssetPackSource(context.assets),
            )
        }
    }
}
