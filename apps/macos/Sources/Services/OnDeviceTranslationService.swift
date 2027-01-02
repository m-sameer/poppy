import Foundation
import PoppyBridge
#if canImport(Translation)
    import Translation
#endif

public struct SentenceTranslationResult: Equatable, Sendable {
    public let text: String
    public let engineLabel: String
}

/// On-device sentence translation for macOS:
/// - **Arabic (`ar → en`) & German (`de → en`)**: Apple's native on-device `Translation` framework
///   (`TranslationSession`, macOS 15+).
/// - **Persian (`fa → en`)** (and offline fallback if an Apple system pack is unavailable):
///   Quantized `Xenova/opus-mt-mul-en` MarianMT ONNX encoder/decoder running locally via `OnnxSession`.
public final class OnDeviceTranslationService: @unchecked Sendable {
    public static let shared = OnDeviceTranslationService()

    private let lock = NSLock()
    private var encoder: OnnxSession?
    private var decoder: OnnxSession?
    private var spmVocab: [(piece: String, score: Float)]?
    private var pieceToId: [String: Int64]?
    private var cachedAppleSessions: [Language: Any] = [:]

    private init() {}

    #if canImport(Translation)
        @available(macOS 26.0, *)
        private func cachedAppleSession(for language: Language) -> TranslationSession? {
            lock.lock()
            defer { lock.unlock() }
            return cachedAppleSessions[language] as? TranslationSession
        }

        @available(macOS 26.0, *)
        private func storeAppleSession(_ session: TranslationSession, for language: Language) {
            lock.lock()
            defer { lock.unlock() }
            cachedAppleSessions[language] = session
        }
    #endif

    public func translate(
        sentence: String,
        sourceLanguage: Language,
        modelsRoot: URL
    ) async throws -> SentenceTranslationResult {
        let trimmed = sentence.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else {
            return SentenceTranslationResult(text: "", engineLabel: "On-device")
        }

        // 1. Try Apple Translation framework for German & Arabic on macOS 26+ (cached per language pair)
        #if canImport(Translation)
            if #available(macOS 26.0, *), sourceLanguage == .de || sourceLanguage == .ar {
                if let session = cachedAppleSession(for: sourceLanguage) {
                    let response = try await session.translate(trimmed)
                    return SentenceTranslationResult(
                        text: response.targetText,
                        engineLabel: "Apple On-Device Translation"
                    )
                }
                let src = Locale.Language(identifier: sourceLanguage == .de ? "de" : "ar")
                let dst = Locale.Language(identifier: "en")
                let availability = LanguageAvailability()
                let status = await availability.status(from: src, to: dst)
                if status == .installed {
                    let session = TranslationSession(installedSource: src, target: dst)
                    storeAppleSession(session, for: sourceLanguage)
                    let response = try await session.translate(trimmed)
                    return SentenceTranslationResult(
                        text: response.targetText,
                        engineLabel: "Apple On-Device Translation"
                    )
                }
            }
        #endif

        // 2. Persian (`fa → en`) or offline fallback via quantized `Xenova/opus-mt-mul-en` ONNX
        let dir = modelsRoot.appendingPathComponent("persian-mt")
        let encPath = dir.appendingPathComponent("encoder_model_quantized.onnx")
        let decPath = dir.appendingPathComponent("decoder_model_quantized.onnx")
        let tokPath = dir.appendingPathComponent("tokenizer.json")
        guard FileManager.default.fileExists(atPath: encPath.path),
              FileManager.default.fileExists(atPath: decPath.path),
              FileManager.default.fileExists(atPath: tokPath.path)
        else {
            if sourceLanguage == .fa {
                throw NSError(
                    domain: "PoppyTranslation",
                    code: 404,
                    userInfo: [NSLocalizedDescriptionKey: "Download the on-device Persian Translator (~107 MB) in Settings → On-Device Models."]
                )
            }
            throw NSError(
                domain: "PoppyTranslation",
                code: 404,
                userInfo: [NSLocalizedDescriptionKey: "Install Apple's offline \(sourceLanguage == .de ? "German" : "Arabic") translation pack in macOS System Settings → General → Language & Region → Translation Languages (or download the Opus-MT ONNX model in Poppy Settings)."]
            )
        }

        let translated = try translateWithMarianOnnx(
            text: trimmed,
            encPath: encPath.path,
            decPath: decPath.path,
            tokPath: tokPath.path
        )
        return SentenceTranslationResult(
            text: translated,
            engineLabel: "On-Device Opus-MT (ONNX)"
        )
    }

    private func translateWithMarianOnnx(
        text: String,
        encPath: String,
        decPath: String,
        tokPath: String
    ) throws -> String {
        let (enc, dec, vocab, lookup) = try loadMarian(encPath: encPath, decPath: decPath, tokPath: tokPath)
        var inputIds = encodeUnigram(text, vocab: vocab, lookup: lookup)
        inputIds.append(0) // </s> EOS
        if inputIds.count > 192 {
            inputIds = Array(inputIds.prefix(191)) + [0]
        }
        let seqLen = Int64(inputIds.count)
        let attnMask = Array(repeating: Int64(1), count: inputIds.count)

        let encOuts = try enc.runFloatOutputs(
            inputs: [
                ("input_ids", .int64(data: inputIds, shape: [1, seqLen])),
                ("attention_mask", .int64(data: attnMask, shape: [1, seqLen])),
            ],
            outputNames: ["last_hidden_state"]
        )
        guard let hidden = encOuts["last_hidden_state"] else {
            throw OnnxRuntimeError.missingOutput("last_hidden_state")
        }

        // Greedy decoding (decoder_start_token_id = 64171, eos_token_id = 0)
        var decIds: [Int64] = [64171]
        var emitted: [Int] = []
        let maxSteps = min(96, max(24, inputIds.count * 2 + 12))

        for _ in 0..<maxSteps {
            let curLen = Int64(decIds.count)
            let decOuts = try dec.runFloatOutputs(
                inputs: [
                    ("input_ids", .int64(data: decIds, shape: [1, curLen])),
                    ("encoder_hidden_states", .float32(data: hidden.data, shape: hidden.shape)),
                    ("encoder_attention_mask", .int64(data: attnMask, shape: [1, seqLen])),
                ],
                outputNames: ["logits"]
            )
            guard let logits = decOuts["logits"] else { break }
            let vocabSize = Int(logits.shape.last ?? 64172)
            let rowStart = (decIds.count - 1) * vocabSize
            var bestId = 0
            var bestScore = -Float.infinity
            for id in 0..<vocabSize where id != 64171 && rowStart + id < logits.data.count {
                let s = logits.data[rowStart + id]
                if s > bestScore {
                    bestScore = s
                    bestId = id
                }
            }
            if bestId == 0 { break }
            emitted.append(bestId)
            decIds.append(Int64(bestId))
        }

        let joined = emitted.compactMap { idx -> String? in
            guard idx >= 0 && idx < vocab.count else { return nil }
            let piece = vocab[idx].piece
            if piece == "</s>" || piece == "<pad>" || piece == "<unk>" { return nil }
            return piece
        }.joined()

        return joined
            .replacingOccurrences(of: "\u{2581}", with: " ")
            .trimmingCharacters(in: .whitespacesAndNewlines)
    }

    private func loadMarian(
        encPath: String, decPath: String, tokPath: String
    ) throws -> (OnnxSession, OnnxSession, [(piece: String, score: Float)], [String: Int64]) {
        lock.lock()
        defer { lock.unlock() }
        if let e = encoder, let d = decoder, let v = spmVocab, let l = pieceToId {
            return (e, d, v, l)
        }
        let data = try Data(contentsOf: URL(fileURLWithPath: tokPath))
        let json = try JSONSerialization.jsonObject(with: data) as? [String: Any]
        let model = json?["model"] as? [String: Any]
        let rawVocab = model?["vocab"] as? [[Any]] ?? []
        var vocab: [(String, Float)] = []
        var lookup: [String: Int64] = [:]
        vocab.reserveCapacity(rawVocab.count)
        for (idx, entry) in rawVocab.enumerated() {
            let piece = (entry.first as? String) ?? ""
            let score = (entry.count > 1 ? (entry[1] as? NSNumber)?.floatValue : nil) ?? -10.0
            vocab.append((piece, score))
            lookup[piece] = Int64(idx)
        }
        let e = try OnnxSession(modelPath: encPath, intraOpThreads: 3)
        let d = try OnnxSession(modelPath: decPath, intraOpThreads: 3)
        encoder = e
        decoder = d
        spmVocab = vocab
        pieceToId = lookup
        return (e, d, vocab, lookup)
    }

    /// SentencePiece Unigram Viterbi encoder (`\u{2581}` metaspace prefix).
    private func encodeUnigram(
        _ text: String,
        vocab: [(piece: String, score: Float)],
        lookup: [String: Int64]
    ) -> [Int64] {
        let unkId: Int64 = lookup["<unk>"] ?? 1
        var out: [Int64] = []
        for word in text.split(whereSeparator: \.isWhitespace) {
            let chars = Array("\u{2581}\(word)")
            let n = chars.count
            var best = Array(repeating: -Float.infinity, count: n + 1)
            var backIdx = Array(repeating: 0, count: n + 1)
            var backId = Array(repeating: unkId, count: n + 1)
            best[0] = 0
            for i in 0..<n {
                guard best[i].isFinite else { continue }
                var matchedAny = false
                let maxLen = min(n - i, 24)
                for len in 1...maxLen {
                    let sub = String(chars[i..<(i + len)])
                    if let id = lookup[sub] {
                        let cand = best[i] + vocab[Int(id)].score
                        if cand > best[i + len] {
                            best[i + len] = cand
                            backIdx[i + len] = i
                            backId[i + len] = id
                        }
                        matchedAny = true
                    }
                }
                if !matchedAny {
                    let cand = best[i] - 25.0
                    if cand > best[i + 1] {
                        best[i + 1] = cand
                        backIdx[i + 1] = i
                        backId[i + 1] = unkId
                    }
                }
            }
            var pieces: [Int64] = []
            var pos = n
            while pos > 0 {
                pieces.append(backId[pos])
                pos = backIdx[pos]
            }
            out.append(contentsOf: pieces.reversed())
        }
        return out
    }
}
