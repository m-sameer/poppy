import CryptoKit
import Foundation

public struct ModelAssetSpec: Sendable, Hashable {
    public let relativePath: String
    public let url: URL
    public let expectedBytes: Int64?
    public let expectedSha256: String?

    public init(relativePath: String, url: URL, expectedBytes: Int64? = nil, expectedSha256: String? = nil) {
        self.relativePath = relativePath
        self.url = url
        self.expectedBytes = expectedBytes
        self.expectedSha256 = expectedSha256
    }
}

public enum ModelBundleKind: String, CaseIterable, Identifiable, Sendable {
    case bayanTts = "bayan-tts"
    case arabertDp = "arabert-dp"
    case camelbertSyntax = "camelbert-syntax"
    case contextMeaning = "context-meaning"
    case localSlm = "local-slm"
    case persianMt = "persian-mt"

    public var id: String { rawValue }

    public var title: String {
        switch self {
        case .bayanTts: return "Bayan Arabic TTS (4-ONNX Ensemble)"
        case .arabertDp: return "AraBERTv02 Arabic DP Ambiguity (arXiv:2610.02529)"
        case .camelbertSyntax: return "CAMeLBERT-Mix Arabic Syntax Parser (Biaffine int8)"
        case .contextMeaning: return "On-Device Context Meaning (E5-Small int8)"
        case .localSlm: return "On-Device Grounded SLM (Qwen2.5-1.5B GGUF)"
        case .persianMt: return "Persian → English On-Device Translator (Opus-MT)"
        }
    }

    public var sizeDescription: String {
        switch self {
        case .bayanTts: return "~212 MB (CATT-EO, CATT-ED, Rawi, Tiny-Voca)"
        case .arabertDp: return "~130 MB (int8 quantized AraBERTv02)"
        case .camelbertSyntax: return "~112 MB (MIT, Quranic + MSA Biaffine dependency parser)"
        case .contextMeaning: return "~129 MB (multilingual-e5-small int8 ONNX, AR/DE/FA)"
        case .localSlm: return "~1.1 GB (Apache-2.0, Q4_K_M GGUF for offline explanations)"
        case .persianMt: return "~107 MB (quantized Marian encoder + decoder)"
        }
    }

    public var assets: [ModelAssetSpec] {
        switch self {
        case .bayanTts:
            let catt = "https://huggingface.co/OpenVoiceOS-Model-Exports/catt-diacritizer/resolve/8ad763613cce96511c099e9943820be7cc80fbc2"
            let rawi = "https://huggingface.co/TigreGotico/rawi-ensemble/resolve/de3fca3a2f24cf7315a955ba09f73def025209d8"
            let voca = "https://huggingface.co/oddadmix/tiny-voca-arabic-v2.1/resolve/4f367b2eaa60e9c6670cbd808b931d793bbcc983"
            return [
                ModelAssetSpec(
                    relativePath: "bayan/catt_eo.onnx",
                    url: URL(string: "\(catt)/catt_eo.onnx")!,
                    expectedBytes: 78_308_696,
                    expectedSha256: "0f4040ae643c2a5aa40221bb845e146d8826690a95501c9250f72dbc5a12479c"
                ),
                ModelAssetSpec(
                    relativePath: "bayan/catt_ed_encoder.onnx",
                    url: URL(string: "\(catt)/catt_ed_encoder.onnx")!,
                    expectedBytes: 40_235_317,
                    expectedSha256: "3ec637243feb55f3b83b35264a5daa9c23e1261097ce42ecc85163fba5e1d962"
                ),
                ModelAssetSpec(
                    relativePath: "bayan/catt_ed_decoder.onnx",
                    url: URL(string: "\(catt)/catt_ed_decoder.onnx")!,
                    expectedBytes: 52_991_044,
                    expectedSha256: "14b5580ecb33f8687cdccb14edb120afa2a2cfbf7caf4444fa4a2a86548c375c"
                ),
                ModelAssetSpec(
                    relativePath: "bayan/rawi_ensemble.onnx",
                    url: URL(string: "\(rawi)/rawi_ensemble.onnx")!,
                    expectedBytes: 19_501_886,
                    expectedSha256: "3add2657fd5aa9bd0cda9943fef7f3f74a29324f3e7f07ad353f01d6d0e56dfc"
                ),
                ModelAssetSpec(
                    relativePath: "bayan/rawi_vocab.json",
                    url: URL(string: "\(rawi)/vocab.json")!,
                    expectedBytes: 3_334,
                    expectedSha256: "5a8972bc1c5985092973d543d8b04f4c9317b2d11625c242420baf69bb4bf037"
                ),
                ModelAssetSpec(
                    relativePath: "bayan/tiny-voca.onnx",
                    url: URL(string: "\(voca)/onnx/model.onnx")!,
                    expectedBytes: 21_374_796,
                    expectedSha256: "5e4d26c9188345142080dd84f1382678e8ec066798bdf36607a42ad23ab2d1ca"
                ),
            ]
        case .arabertDp:
            let base = "https://github.com/m-sameer/poppy/releases/latest/download"
            return [
                ModelAssetSpec(
                    relativePath: "arabert-dp/arabert_dp_int8.onnx",
                    url: URL(string: "\(base)/arabert_dp_int8.onnx")!,
                    expectedBytes: 136_046_184,
                    expectedSha256: "506d61e3360c243700e51835e05625ef3a26c40d499f50c96595c9e4f50f5908"
                ),
                ModelAssetSpec(
                    relativePath: "arabert-dp/arabert_vocab.txt",
                    url: URL(string: "https://huggingface.co/aubmindlab/bert-base-arabertv02/resolve/main/vocab.txt")!,
                    expectedBytes: 824_793,
                    expectedSha256: "ccf94b477c9f7fbea1c975ef1d2c4c72940bf07fcd5b75938f0fb922568a1b12"
                ),
            ]
        case .camelbertSyntax:
            let base = "https://github.com/m-sameer/poppy/releases/latest/download"
            return [
                ModelAssetSpec(
                    relativePath: "camelbert-syntax/camelbert_syntax_int8.onnx",
                    url: URL(string: "\(base)/camelbert_syntax_int8.onnx")!,
                    expectedBytes: 110_027_755,
                    expectedSha256: "8f999ca7c26f9446d8bd3f94051d2deabd88413acbb64741b528d51a7a9ffbdb"
                ),
                ModelAssetSpec(
                    relativePath: "camelbert-syntax/vocab.txt",
                    url: URL(string: "https://huggingface.co/CAMeL-Lab/bert-base-arabic-camelbert-mix/resolve/main/vocab.txt")!,
                    expectedBytes: 304_561,
                    expectedSha256: "1df5f8da6ad6c56153c7a974c0b149bb7a0a6e332bcfa795c99deee6c1136ce2"
                ),
                ModelAssetSpec(
                    relativePath: "camelbert-syntax/labels.json",
                    url: URL(string: "\(base)/camelbert_syntax_labels.json")!,
                    expectedBytes: 409,
                    expectedSha256: "619961224f9a857897a1dfd51f68bb6f83ecabd959e86d5ebe193f529f810d35"
                ),
            ]
        case .contextMeaning:
            let base = "https://huggingface.co/Xenova/multilingual-e5-small/resolve/main"
            return [
                ModelAssetSpec(
                    relativePath: "context-meaning/model_quantized.onnx",
                    url: URL(string: "\(base)/onnx/model_quantized.onnx")!,
                    expectedBytes: 118_308_185,
                    expectedSha256: "f80102d3f2a1229f387d3c81909990d8945513e347b0eab049f7de3c6f98c193"
                ),
                ModelAssetSpec(
                    relativePath: "context-meaning/tokenizer.json",
                    url: URL(string: "\(base)/tokenizer.json")!,
                    expectedBytes: 17_082_730,
                    expectedSha256: "0b44a9d7b51c3c62626640cda0e2c2f70fdacdc25bbbd68038369d14ebdf4c39"
                ),
            ]
        case .localSlm:
            return [
                ModelAssetSpec(
                    relativePath: "local-slm/qwen2.5-1.5b-instruct-q4_k_m.gguf",
                    url: URL(string: "https://huggingface.co/Qwen/Qwen2.5-1.5B-Instruct-GGUF/resolve/main/qwen2.5-1.5b-instruct-q4_k_m.gguf")!,
                    expectedBytes: 1_117_320_736,
                    expectedSha256: "6a1a2eb6d15622bf3c96857206351ba97e1af16c30d7a74ee38970e434e9407e"
                ),
            ]
        case .persianMt:
            let base = "https://huggingface.co/Xenova/opus-mt-mul-en/resolve/main"
            return [
                ModelAssetSpec(
                    relativePath: "persian-mt/encoder_model_quantized.onnx",
                    url: URL(string: "\(base)/onnx/encoder_model_quantized.onnx")!
                ),
                ModelAssetSpec(
                    relativePath: "persian-mt/decoder_model_quantized.onnx",
                    url: URL(string: "\(base)/onnx/decoder_model_quantized.onnx")!
                ),
                ModelAssetSpec(
                    relativePath: "persian-mt/tokenizer.json",
                    url: URL(string: "\(base)/tokenizer.json")!
                ),
            ]
        }
    }
}

/// Manages on-demand HTTPS download, SHA-256 verification, and local cache lookup for optional ONNX models.
@MainActor
public final class ModelDownloadManager: ObservableObject {
    public static let shared = ModelDownloadManager()

    @Published public private(set) var activeDownloads: [ModelBundleKind: String] = [:]
    @Published public private(set) var lastErrors: [ModelBundleKind: String] = [:]
    @Published public private(set) var installedRevision: Int = 0

    public let modelsRoot: URL

    public init() {
        let appSupport = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask).first
            ?? URL(fileURLWithPath: NSTemporaryDirectory())
        self.modelsRoot = appSupport.appendingPathComponent("Poppy/models", isDirectory: true)
        try? FileManager.default.createDirectory(at: modelsRoot, withIntermediateDirectories: true)
    }

    public func fileURL(for relativePath: String) -> URL {
        let primary = modelsRoot.appendingPathComponent(relativePath)
        if FileManager.default.fileExists(atPath: primary.path) {
            return primary
        }
        // Check workspace dist/models fallback when running locally from source
        let devRoot = URL(fileURLWithPath: #filePath)
            .deletingLastPathComponent()
            .deletingLastPathComponent()
            .deletingLastPathComponent()
            .deletingLastPathComponent()
            .deletingLastPathComponent()
            .appendingPathComponent("dist/models")
            .appendingPathComponent(relativePath)
        if FileManager.default.fileExists(atPath: devRoot.path) {
            return devRoot
        }
        return primary
    }

    public func isInstalled(_ bundle: ModelBundleKind) -> Bool {
        bundle.assets.allSatisfy { asset in
            FileManager.default.fileExists(atPath: fileURL(for: asset.relativePath).path)
        }
    }

    public func download(_ bundle: ModelBundleKind) async {
        guard activeDownloads[bundle] == nil else { return }
        lastErrors[bundle] = nil
        activeDownloads[bundle] = "Starting…"

        do {
            let assets = bundle.assets
            for (idx, asset) in assets.enumerated() {
                let dest = modelsRoot.appendingPathComponent(asset.relativePath)
                if FileManager.default.fileExists(atPath: dest.path) {
                    continue
                }
                let name = (asset.relativePath as NSString).lastPathComponent
                activeDownloads[bundle] = "Downloading \(name) (\(idx + 1)/\(assets.count))…"
                try FileManager.default.createDirectory(
                    at: dest.deletingLastPathComponent(),
                    withIntermediateDirectories: true
                )
                let (tempURL, response) = try await URLSession.shared.download(from: asset.url)
                if let http = response as? HTTPURLResponse, !(200...299).contains(http.statusCode) {
                    throw NSError(
                        domain: "PoppyModelDownload",
                        code: http.statusCode,
                        userInfo: [NSLocalizedDescriptionKey: "HTTP \(http.statusCode) downloading \(name)"]
                    )
                }
                if let expectedSha = asset.expectedSha256 {
                    activeDownloads[bundle] = "Verifying SHA-256 of \(name)…"
                    let actualSha = try Self.sha256File(tempURL)
                    if actualSha.lowercased() != expectedSha.lowercased() {
                        try? FileManager.default.removeItem(at: tempURL)
                        throw NSError(
                            domain: "PoppyModelDownload",
                            code: -2,
                            userInfo: [NSLocalizedDescriptionKey: "SHA-256 mismatch for \(name)"]
                        )
                    }
                }
                if FileManager.default.fileExists(atPath: dest.path) {
                    try FileManager.default.removeItem(at: dest)
                }
                try FileManager.default.moveItem(at: tempURL, to: dest)
            }
            activeDownloads[bundle] = nil
            installedRevision += 1
        } catch {
            activeDownloads[bundle] = nil
            lastErrors[bundle] = error.localizedDescription
        }
    }

    public func delete(_ bundle: ModelBundleKind) {
        for asset in bundle.assets {
            let dest = modelsRoot.appendingPathComponent(asset.relativePath)
            try? FileManager.default.removeItem(at: dest)
        }
        installedRevision += 1
    }

    private static func sha256File(_ url: URL) throws -> String {
        let handle = try FileHandle(forReadingFrom: url)
        defer { try? handle.close() }
        var hasher = SHA256()
        while true {
            let chunk = handle.readData(ofLength: 1024 * 1024)
            if chunk.isEmpty { break }
            hasher.update(data: chunk)
        }
        return hasher.finalize().map { String(format: "%02x", $0) }.joined()
    }
}
