package com.poppy.services

import android.content.Context
import java.io.File
import java.io.FileOutputStream
import java.net.HttpURLConnection
import java.net.URL
import java.security.MessageDigest
import java.util.Locale
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

data class ModelAssetSpec(
    val relativePath: String,
    val url: String,
    val expectedSha256: String? = null,
)

enum class AndroidModelBundle(
    val id: String,
    val title: String,
    val sizeDescription: String,
    val assets: List<ModelAssetSpec>,
) {
    BAYAN_TTS(
        id = "bayan-tts",
        title = "Bayan Arabic TTS (4-ONNX Ensemble)",
        sizeDescription = "~212 MB (CATT-EO, CATT-ED, Rawi, Tiny-Voca)",
        assets = listOf(
            ModelAssetSpec(
                relativePath = "bayan/catt_eo.onnx",
                url = "https://huggingface.co/OpenVoiceOS-Model-Exports/catt-diacritizer/resolve/8ad763613cce96511c099e9943820be7cc80fbc2/catt_eo.onnx",
                expectedSha256 = "0f4040ae643c2a5aa40221bb845e146d8826690a95501c9250f72dbc5a12479c",
            ),
            ModelAssetSpec(
                relativePath = "bayan/catt_ed_encoder.onnx",
                url = "https://huggingface.co/OpenVoiceOS-Model-Exports/catt-diacritizer/resolve/8ad763613cce96511c099e9943820be7cc80fbc2/catt_ed_encoder.onnx",
                expectedSha256 = "3ec637243feb55f3b83b35264a5daa9c23e1261097ce42ecc85163fba5e1d962",
            ),
            ModelAssetSpec(
                relativePath = "bayan/catt_ed_decoder.onnx",
                url = "https://huggingface.co/OpenVoiceOS-Model-Exports/catt-diacritizer/resolve/8ad763613cce96511c099e9943820be7cc80fbc2/catt_ed_decoder.onnx",
                expectedSha256 = "14b5580ecb33f8687cdccb14edb120afa2a2cfbf7caf4444fa4a2a86548c375c",
            ),
            ModelAssetSpec(
                relativePath = "bayan/rawi_ensemble.onnx",
                url = "https://huggingface.co/TigreGotico/rawi-ensemble/resolve/de3fca3a2f24cf7315a955ba09f73def025209d8/rawi_ensemble.onnx",
                expectedSha256 = "3add2657fd5aa9bd0cda9943fef7f3f74a29324f3e7f07ad353f01d6d0e56dfc",
            ),
            ModelAssetSpec(
                relativePath = "bayan/rawi_vocab.json",
                url = "https://huggingface.co/TigreGotico/rawi-ensemble/resolve/de3fca3a2f24cf7315a955ba09f73def025209d8/vocab.json",
                expectedSha256 = "5a8972bc1c5985092973d543d8b04f4c9317b2d11625c242420baf69bb4bf037",
            ),
            ModelAssetSpec(
                relativePath = "bayan/tiny-voca.onnx",
                url = "https://huggingface.co/oddadmix/tiny-voca-arabic-v2.1/resolve/4f367b2eaa60e9c6670cbd808b931d793bbcc983/onnx/model.onnx",
                expectedSha256 = "5e4d26c9188345142080dd84f1382678e8ec066798bdf36607a42ad23ab2d1ca",
            ),
        ),
    ),
    ARABERT_DP(
        id = "arabert-dp",
        title = "AraBERTv02 Arabic DP Ambiguity (arXiv:2610.02529)",
        sizeDescription = "~130 MB (int8 quantized AraBERTv02)",
        assets = listOf(
            ModelAssetSpec(
                relativePath = "arabert-dp/arabert_dp_int8.onnx",
                url = "https://github.com/m-sameer/poppy/releases/latest/download/arabert_dp_int8.onnx",
                expectedSha256 = "506d61e3360c243700e51835e05625ef3a26c40d499f50c96595c9e4f50f5908",
            ),
            ModelAssetSpec(
                relativePath = "arabert-dp/arabert_vocab.txt",
                url = "https://huggingface.co/aubmindlab/bert-base-arabertv02/resolve/main/vocab.txt",
                expectedSha256 = "ccf94b477c9f7fbea1c975ef1d2c4c72940bf07fcd5b75938f0fb922568a1b12",
            ),
        ),
    ),
    CAMELBERT_SYNTAX(
        id = "camelbert-syntax",
        title = "CAMeLBERT-Mix Arabic Syntax Parser (Biaffine int8)",
        sizeDescription = "~110 MB (MIT, Quranic + MSA Biaffine dependency parser)",
        assets = listOf(
            ModelAssetSpec(
                relativePath = "camelbert-syntax/camelbert_syntax_int8.onnx",
                url = "https://github.com/m-sameer/poppy/releases/latest/download/camelbert_syntax_int8.onnx",
                expectedSha256 = "8f999ca7c26f9446d8bd3f94051d2deabd88413acbb64741b528d51a7a9ffbdb",
            ),
            ModelAssetSpec(
                relativePath = "camelbert-syntax/vocab.txt",
                url = "https://huggingface.co/CAMeL-Lab/bert-base-arabic-camelbert-mix/resolve/main/vocab.txt",
                expectedSha256 = "1df5f8da6ad6c56153c7a974c0b149bb7a0a6e332bcfa795c99deee6c1136ce2",
            ),
            ModelAssetSpec(
                relativePath = "camelbert-syntax/labels.json",
                url = "https://github.com/m-sameer/poppy/releases/latest/download/camelbert_syntax_labels.json",
                expectedSha256 = "619961224f9a857897a1dfd51f68bb6f83ecabd959e86d5ebe193f529f810d35",
            ),
        ),
    ),
    CONTEXT_MEANING(
        id = "context-meaning",
        title = "On-Device Context Meaning (E5-Small int8)",
        sizeDescription = "~129 MB (multilingual-e5-small int8 ONNX, AR/DE/FA)",
        assets = listOf(
            ModelAssetSpec(
                relativePath = "context-meaning/model_quantized.onnx",
                url = "https://huggingface.co/Xenova/multilingual-e5-small/resolve/main/onnx/model_quantized.onnx",
                expectedSha256 = "f80102d3f2a1229f387d3c81909990d8945513e347b0eab049f7de3c6f98c193",
            ),
            ModelAssetSpec(
                relativePath = "context-meaning/tokenizer.json",
                url = "https://huggingface.co/Xenova/multilingual-e5-small/resolve/main/tokenizer.json",
                expectedSha256 = "0b44a9d7b51c3c62626640cda0e2c2f70fdacdc25bbbd68038369d14ebdf4c39",
            ),
        ),
    ),
    LOCAL_SLM(
        id = "local-slm",
        title = "On-Device Grounded SLM (Qwen2.5-1.5B)",
        sizeDescription = "~1.6 GB (Apache-2.0, 100% offline generative explanations)",
        assets = listOf(
            ModelAssetSpec(
                relativePath = "local-slm/qwen2.5-1.5b-instruct-q8.task",
                url = "https://huggingface.co/litert-community/Qwen2.5-1.5B-Instruct/resolve/main/Qwen2.5-1.5B-Instruct_multi-prefill-seq_q8_ekv1280.task",
                expectedSha256 = "8d867a7c93a6acf2892f08e0174e2f6f351ad256b7e3cfb6d6cd9c89794b42e0",
            ),
        ),
    ),
}

/**
 * Manages on-demand HTTPS download, SHA-256 verification, and local cache lookup for optional ONNX models.
 * Checks both internal `filesDir/models/` and `externalFilesDir/models/` (for adb-staged installs).
 */
class ModelDownloadManager(context: Context) {
    private val appContext = context.applicationContext
    val internalModelsRoot: File = File(appContext.filesDir, "models").apply { mkdirs() }
    private val externalModelsRoot: File? = appContext.getExternalFilesDir(null)?.let { File(it, "models") }

    fun resolveFile(relativePath: String): File {
        val internal = File(internalModelsRoot, relativePath)
        if (internal.exists()) return internal
        val external = externalModelsRoot?.let { File(it, relativePath) }
        if (external != null && external.exists()) return external
        return internal
    }

    fun isInstalled(bundle: AndroidModelBundle): Boolean =
        bundle.assets.all { resolveFile(it.relativePath).exists() }

    suspend fun download(
        bundle: AndroidModelBundle,
        onStatus: (String) -> Unit,
    ) = withContext(Dispatchers.IO) {
        for ((idx, asset) in bundle.assets.withIndex()) {
            val dest = File(internalModelsRoot, asset.relativePath)
            if (dest.exists() || resolveFile(asset.relativePath).exists()) continue
            dest.parentFile?.mkdirs()
            val name = dest.name
            onStatus("Downloading $name (${idx + 1}/${bundle.assets.size})…")

            val tmp = File(dest.parentFile, "$name.part")
            val conn = (URL(asset.url).openConnection() as HttpURLConnection).apply {
                instanceFollowRedirects = true
                connectTimeout = 20_000
                readTimeout = 60_000
                requestMethod = "GET"
            }
            try {
                val code = conn.responseCode
                if (code !in 200..299) {
                    throw IllegalStateException("HTTP $code downloading $name")
                }
                val digest = MessageDigest.getInstance("SHA-256")
                conn.inputStream.use { input ->
                    FileOutputStream(tmp).use { output ->
                        val buf = ByteArray(64 * 1024)
                        while (true) {
                            val n = input.read(buf)
                            if (n <= 0) break
                            output.write(buf, 0, n)
                            digest.update(buf, 0, n)
                        }
                    }
                }
                asset.expectedSha256?.let { expected ->
                    val actual = digest.digest().joinToString("") { "%02x".format(Locale.US, it) }
                    if (!actual.equals(expected, ignoreCase = true)) {
                        tmp.delete()
                        throw IllegalStateException("SHA-256 mismatch for $name")
                    }
                }
                if (dest.exists()) dest.delete()
                if (!tmp.renameTo(dest)) {
                    tmp.copyTo(dest, overwrite = true)
                    tmp.delete()
                }
            } finally {
                conn.disconnect()
            }
        }
    }

    fun delete(bundle: AndroidModelBundle) {
        for (asset in bundle.assets) {
            File(internalModelsRoot, asset.relativePath).delete()
            externalModelsRoot?.let { File(it, asset.relativePath).delete() }
        }
    }
}
