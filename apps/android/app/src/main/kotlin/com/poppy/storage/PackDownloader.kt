package com.poppy.storage

import com.poppy.bridge.generated.Language
import java.io.BufferedInputStream
import java.io.File
import java.io.FileInputStream
import java.io.FileOutputStream
import java.io.IOException
import java.net.HttpURLConnection
import java.net.URL
import java.security.MessageDigest

/**
 * Descriptor for an official prebuilt offline Poppy language pack hosted on GitHub Releases
 * (compiled from Kaikki.org Wiktionary, UniMorph, DEMorphy, CharSplit, CAMeL, Hazm, and Apertium).
 */
data class RemotePackEntry(
    val language: Language,
    val code: String,
    val displayName: String,
    val approxSizeLabel: String,
    val datasetsNote: String,
) {
    val archiveFileName: String
        get() = "$code.poppypack.zip"

    fun downloadUrl(baseUrl: String = PackDownloader.DEFAULT_RELEASE_BASE_URL): String =
        "${baseUrl.trimEnd('/')}/$archiveFileName"
}

/**
 * Download progress snapshot emitted while streaming a `.poppypack.zip` archive.
 */
data class PackDownloadProgress(
    val packCode: String,
    val packDisplayName: String,
    val bytesDownloaded: Long,
    val totalBytes: Long,
    val stage: String,
) {
    val fraction: Float?
        get() = if (totalBytes > 0L) (bytesDownloaded.toFloat() / totalBytes.toFloat()).coerceIn(0f, 1f) else null
}

/**
 * Downloads prebuilt `.poppypack.zip` archives over HTTPS, verifies optional `SHA256SUMS.txt`
 * checksums, and installs them into [PackStorageManager].
 *
 * Strictly user-initiated from the Android Pack Manager UI; `morph-core` itself never performs
 * network I/O (`AGENTS.md §4.3`).
 */
class PackDownloader(
    private val cacheDir: File,
    private val baseUrl: String = DEFAULT_RELEASE_BASE_URL,
) {
    fun downloadAndImport(
        entry: RemotePackEntry,
        storage: PackStorageManager,
        expectedSha256: String? = null,
        onProgress: (PackDownloadProgress) -> Unit = {},
    ): List<String> {
        if (!cacheDir.exists()) {
            cacheDir.mkdirs()
        }
        val tempFile = File(cacheDir, "${entry.code}-${System.nanoTime()}.poppypack.zip")
        try {
            onProgress(
                PackDownloadProgress(
                    packCode = entry.code,
                    packDisplayName = entry.displayName,
                    bytesDownloaded = 0L,
                    totalBytes = -1L,
                    stage = "Connecting…",
                ),
            )

            val actualSha256 = downloadFileWithRedirects(
                urlString = entry.downloadUrl(baseUrl),
                destFile = tempFile,
                onBytes = { downloaded, total ->
                    onProgress(
                        PackDownloadProgress(
                            packCode = entry.code,
                            packDisplayName = entry.displayName,
                            bytesDownloaded = downloaded,
                            totalBytes = total,
                            stage = "Downloading",
                        ),
                    )
                },
            )

            if (!expectedSha256.isNullOrBlank() && !actualSha256.equals(expectedSha256, ignoreCase = true)) {
                throw PackStorageException(
                    "Checksum mismatch for ${entry.archiveFileName}: expected $expectedSha256, got $actualSha256",
                )
            }

            onProgress(
                PackDownloadProgress(
                    packCode = entry.code,
                    packDisplayName = entry.displayName,
                    bytesDownloaded = tempFile.length(),
                    totalBytes = tempFile.length(),
                    stage = "Extracting",
                ),
            )

            return FileInputStream(tempFile).use { stream ->
                storage.importPackArchive(BufferedInputStream(stream), fallbackPackName = "${entry.code}.pack")
            }
        } catch (e: PackStorageException) {
            throw e
        } catch (e: Exception) {
            throw PackStorageException("Failed to download ${entry.displayName} pack: ${e.message}", e)
        } finally {
            if (tempFile.exists()) {
                tempFile.delete()
            }
        }
    }

    /**
     * Best-effort fetch of `SHA256SUMS.txt` from the release endpoint.
     * Returns an empty map if unavailable so downloads are not blocked when offline mirrors omit it.
     */
    fun fetchSha256Sums(): Map<String, String> {
        val sumsUrl = "${baseUrl.trimEnd('/')}/SHA256SUMS.txt"
        return try {
            val conn = openHttpsFollowingRedirects(sumsUrl)
            try {
                if (conn.responseCode !in 200..299) {
                    emptyMap()
                } else {
                    val body = conn.inputStream.bufferedReader(Charsets.UTF_8).use { it.readText() }
                    parseSha256Sums(body)
                }
            } finally {
                conn.disconnect()
            }
        } catch (_: Exception) {
            emptyMap()
        }
    }

    private fun downloadFileWithRedirects(
        urlString: String,
        destFile: File,
        onBytes: (Long, Long) -> Unit,
    ): String {
        val conn = openHttpsFollowingRedirects(urlString)
        try {
            val code = conn.responseCode
            if (code !in 200..299) {
                throw IOException("HTTP $code while fetching $urlString")
            }
            val totalBytes = conn.contentLengthLong
            val digest = MessageDigest.getInstance("SHA-256")
            var downloaded = 0L
            var lastReported = 0L

            conn.inputStream.use { input ->
                FileOutputStream(destFile).use { output ->
                    val buffer = ByteArray(32 * 1024)
                    while (true) {
                        val read = input.read(buffer)
                        if (read <= 0) break
                        output.write(buffer, 0, read)
                        digest.update(buffer, 0, read)
                        downloaded += read
                        if (downloaded - lastReported >= 128 * 1024 || (totalBytes > 0 && downloaded >= totalBytes)) {
                            lastReported = downloaded
                            onBytes(downloaded, totalBytes)
                        }
                    }
                }
            }
            onBytes(downloaded, totalBytes)
            return digest.digest().joinToString("") { "%02x".format(it) }
        } finally {
            conn.disconnect()
        }
    }

    private fun openHttpsFollowingRedirects(initialUrl: String): HttpURLConnection {
        var currentUrl = initialUrl
        repeat(MAX_REDIRECTS + 1) {
            val url = URL(currentUrl)
            if (!url.protocol.equals("https", ignoreCase = true)) {
                throw IOException("Refusing non-HTTPS pack download URL: $currentUrl")
            }
            val conn = (url.openConnection() as HttpURLConnection).apply {
                instanceFollowRedirects = false
                connectTimeout = CONNECT_TIMEOUT_MS
                readTimeout = READ_TIMEOUT_MS
                setRequestProperty("User-Agent", "Poppy-Android/0.1.0")
            }
            val status = conn.responseCode
            if (status in listOf(301, 302, 303, 307, 308)) {
                val location = conn.getHeaderField("Location")
                    ?: throw IOException("Redirect without Location header from $currentUrl")
                conn.disconnect()
                currentUrl = URL(url, location).toString()
            } else {
                return conn
            }
        }
        throw IOException("Too many redirects while downloading $initialUrl")
    }

    companion object {
        const val DEFAULT_RELEASE_BASE_URL =
            "https://github.com/m-sameer/poppy/releases/latest/download"
        private const val MAX_REDIRECTS = 5
        private const val CONNECT_TIMEOUT_MS = 15_000
        private const val READ_TIMEOUT_MS = 60_000

        val OFFICIAL_PACKS: List<RemotePackEntry> = listOf(
            RemotePackEntry(
                language = Language.DE,
                code = "de",
                displayName = "German",
                approxSizeLabel = "~38 MB",
                datasetsNote = "Kaikki Wiktionary • UniMorph • DEMorphy • CharSplit",
            ),
            RemotePackEntry(
                language = Language.EN,
                code = "en",
                displayName = "English",
                approxSizeLabel = "~38 MB",
                datasetsNote = "UniMorph • Kaikki Wiktionary",
            ),
            RemotePackEntry(
                language = Language.AR,
                code = "ar",
                displayName = "Arabic",
                approxSizeLabel = "~20 MB",
                datasetsNote = "CAMeL Morph • Apertium • UniMorph • Kaikki Wiktionary",
            ),
            RemotePackEntry(
                language = Language.FA,
                code = "fa",
                displayName = "Persian",
                approxSizeLabel = "~6 MB",
                datasetsNote = "Kaikki Wiktionary • Hazm • UniMorph • Apertium",
            ),
            RemotePackEntry(
                language = Language.UR,
                code = "ur",
                displayName = "Urdu",
                approxSizeLabel = "~11 MB",
                datasetsNote = "Kaikki Wiktionary • UniMorph • Apertium",
            ),
            RemotePackEntry(
                language = Language.HE,
                code = "he",
                displayName = "Hebrew",
                approxSizeLabel = "~5 MB",
                datasetsNote = "UniMorph • Kaikki Wiktionary",
            ),
            RemotePackEntry(
                language = Language.HI,
                code = "hi",
                displayName = "Hindi",
                approxSizeLabel = "~15 MB",
                datasetsNote = "Kaikki Wiktionary",
            ),
            RemotePackEntry(
                language = Language.AZ,
                code = "az",
                displayName = "Azerbaijani",
                approxSizeLabel = "~2 MB",
                datasetsNote = "Kaikki Wiktionary • UniMorph",
            ),
            RemotePackEntry(
                language = Language.SD,
                code = "sd",
                displayName = "Sindhi",
                approxSizeLabel = "~2 MB",
                datasetsNote = "Kaikki Wiktionary • Apertium",
            ),
            RemotePackEntry(
                language = Language.PA,
                code = "pa",
                displayName = "Punjabi",
                approxSizeLabel = "~4 MB",
                datasetsNote = "Kaikki Wiktionary",
            ),
            RemotePackEntry(
                language = Language.BN,
                code = "bn",
                displayName = "Bengali",
                approxSizeLabel = "~10 MB",
                datasetsNote = "Kaikki Wiktionary • UniMorph • Apertium",
            ),
            RemotePackEntry(
                language = Language.TR,
                code = "tr",
                displayName = "Turkish",
                approxSizeLabel = "~27 MB",
                datasetsNote = "Kaikki Wiktionary • UniMorph",
            ),
        )

        /**
         * Parses standard `sha256sum` output (`<hex>  <filename>`) into a `filename -> hex` map.
         */
        fun parseSha256Sums(text: String): Map<String, String> {
            val result = mutableMapOf<String, String>()
            text.lineSequence().forEach { rawLine ->
                val line = rawLine.trim()
                if (line.isEmpty() || line.startsWith("#")) return@forEach
                val parts = line.split(Regex("\\s+"), limit = 2)
                if (parts.size == 2 && parts[0].length == 64) {
                    val fileName = parts[1].trimStart('*').substringAfterLast('/')
                    result[fileName] = parts[0].lowercase()
                }
            }
            return result
        }
    }
}
