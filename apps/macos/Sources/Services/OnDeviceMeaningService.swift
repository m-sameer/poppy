import Foundation
@preconcurrency import PoppyBridge

public struct ScoredContextSense: Equatable, Sendable {
    public let gloss: String
    public let reading: String
    public let pos: String
    public let probability: Float
    public let cosineScore: Float
}

public struct OnDeviceMeaningResult: Equatable, Sendable {
    public let bestSense: String
    public let recommendedReading: String
    public let confidence: Float
    public let rankedSenses: [ScoredContextSense]
    public let engineLabel: String
}

/// On-device context-aware word sense disambiguation (`ar`, `de`, `fa`) powered by
/// `Xenova/multilingual-e5-small` (int8 ONNX, MIT license).
///
/// Zero hallucination: ranks Poppy's own offline `morph-core` parses and individual
/// dictionary glosses against the surrounding sentence using E5 bi-encoder cosine similarity.
public final class OnDeviceMeaningService: @unchecked Sendable {
    public static let shared = OnDeviceMeaningService()

    private let lock = NSLock()
    private var session: OnnxSession?
    private var vocab: [(piece: String, score: Float)]?
    private var pieceToId: [String: Int64]?

    private init() {}

    public func disambiguate(
        word: String,
        sentence: String,
        parses: [CandidateParse],
        modelsRoot: URL
    ) throws -> OnDeviceMeaningResult {
        let dir = modelsRoot.appendingPathComponent("context-meaning")
        let modelPath = dir.appendingPathComponent("model_quantized.onnx")
        let tokPath = dir.appendingPathComponent("tokenizer.json")
        guard FileManager.default.fileExists(atPath: modelPath.path),
              FileManager.default.fileExists(atPath: tokPath.path)
        else {
            throw NSError(
                domain: "PoppyOnDeviceMeaning",
                code: 404,
                userInfo: [NSLocalizedDescriptionKey: "Download the On-Device Context Meaning model (~129 MB) to rank senses offline."]
            )
        }

        // Expand top parses into distinct (reading, pos, individual gloss) sense candidates.
        var candidates: [(reading: String, pos: String, gloss: String)] = []
        var seen = Set<String>()
        for parse in parses.prefix(6) {
            let reading = parse.vocalized ?? parse.lemma
            let pos = "\(parse.pos)"
            let parts = parse.gloss
                .split(separator: ";")
                .map { $0.trimmingCharacters(in: .whitespacesAndNewlines) }
                .filter { !$0.isEmpty }
            let senses = parts.isEmpty ? [parse.gloss] : parts
            for sense in senses.prefix(4) {
                let key = "\(reading)|\(sense.lowercased())"
                if seen.insert(key).inserted {
                    candidates.append((reading, pos, sense))
                }
                if candidates.count >= 12 { break }
            }
            if candidates.count >= 12 { break }
        }

        guard !candidates.isEmpty else {
            throw NSError(
                domain: "PoppyOnDeviceMeaning",
                code: 400,
                userInfo: [NSLocalizedDescriptionKey: "No offline dictionary senses available for this word."]
            )
        }

        if candidates.count == 1 {
            let only = candidates[0]
            let scored = ScoredContextSense(
                gloss: only.gloss,
                reading: only.reading,
                pos: only.pos,
                probability: 1.0,
                cosineScore: 1.0
            )
            return OnDeviceMeaningResult(
                bestSense: only.gloss,
                recommendedReading: only.reading,
                confidence: 1.0,
                rankedSenses: [scored],
                engineLabel: "On-Device E5-Small (int8 ONNX)"
            )
        }

        let (sess, voc, lookup) = try loadModel(modelPath: modelPath.path, tokPath: tokPath.path)

        let ctx = sentence.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty ? word : sentence
        let markedCtx = ctx.replacingOccurrences(of: word, with: "[\(word)]")
        let queryVec = try embed("query: \(word) in context: \(markedCtx)", sess: sess, vocab: voc, lookup: lookup)

        var rawCos: [Float] = []
        rawCos.reserveCapacity(candidates.count)
        for cand in candidates {
            let passage = "passage: \(cand.reading) (\(cand.pos)): \(cand.gloss)"
            let pVec = try embed(passage, sess: sess, vocab: voc, lookup: lookup)
            var dot: Float = 0
            for i in 0..<min(queryVec.count, pVec.count) {
                dot += queryVec[i] * pVec[i]
            }
            rawCos.append(dot)
        }

        // Temperature-scaled softmax (T = 0.05 is standard for multilingual-e5 cosine range)
        let temp: Float = 0.05
        let maxLogit = (rawCos.max() ?? 0) / temp
        let exps = rawCos.map { exp($0 / temp - maxLogit) }
        let sumExp = max(exps.reduce(0, +), 1e-9)

        let ranked = zip(candidates.indices, candidates).map { idx, cand in
            ScoredContextSense(
                gloss: cand.gloss,
                reading: cand.reading,
                pos: cand.pos,
                probability: exps[idx] / sumExp,
                cosineScore: rawCos[idx]
            )
        }.sorted { $0.probability > $1.probability }

        let top = ranked[0]
        return OnDeviceMeaningResult(
            bestSense: top.gloss,
            recommendedReading: top.reading,
            confidence: top.probability,
            rankedSenses: Array(ranked.prefix(4)),
            engineLabel: "On-Device E5-Small (int8 ONNX)"
        )
    }

    private func embed(
        _ text: String,
        sess: OnnxSession,
        vocab: [(piece: String, score: Float)],
        lookup: [String: Int64]
    ) throws -> [Float] {
        let bos = lookup["<s>"] ?? 0
        let eos = lookup["</s>"] ?? 2
        var ids = [bos] + encodeUnigram(text, vocab: vocab, lookup: lookup)
        if ids.count > 127 {
            ids = Array(ids.prefix(127))
        }
        ids.append(eos)
        let n = Int64(ids.count)
        let mask = Array(repeating: Int64(1), count: ids.count)
        let types = Array(repeating: Int64(0), count: ids.count)

        let outs = try sess.runFloatOutputsPositional(
            inputs: [
                ("input_ids", .int64(data: ids, shape: [1, n])),
                ("attention_mask", .int64(data: mask, shape: [1, n])),
                ("token_type_ids", .int64(data: types, shape: [1, n])),
            ]
        )
        guard let hidden = outs.first else {
            throw OnnxRuntimeError.missingOutput("last_hidden_state")
        }
        let dim = Int(hidden.shape.last ?? 384)
        let seq = ids.count
        var mean = Array(repeating: Float(0), count: dim)
        for t in 0..<seq {
            let base = t * dim
            for d in 0..<dim where base + d < hidden.data.count {
                mean[d] += hidden.data[base + d]
            }
        }
        let invSeq = 1.0 / Float(max(1, seq))
        var normSq: Float = 0
        for d in 0..<dim {
            mean[d] *= invSeq
            normSq += mean[d] * mean[d]
        }
        let invNorm = 1.0 / max(sqrt(normSq), 1e-9)
        for d in 0..<dim {
            mean[d] *= invNorm
        }
        return mean
    }

    private func loadModel(
        modelPath: String,
        tokPath: String
    ) throws -> (OnnxSession, [(piece: String, score: Float)], [String: Int64]) {
        lock.lock()
        defer { lock.unlock() }
        if let s = session, let v = vocab, let l = pieceToId {
            return (s, v, l)
        }
        let data = try Data(contentsOf: URL(fileURLWithPath: tokPath))
        let json = try JSONSerialization.jsonObject(with: data) as? [String: Any]
        let model = json?["model"] as? [String: Any]
        let rawVocab = model?["vocab"] as? [[Any]] ?? []
        var voc: [(String, Float)] = []
        var lookup: [String: Int64] = [:]
        voc.reserveCapacity(rawVocab.count)
        for (idx, entry) in rawVocab.enumerated() {
            let piece = (entry.first as? String) ?? ""
            let score = (entry.count > 1 ? (entry[1] as? NSNumber)?.floatValue : nil) ?? -10.0
            voc.append((piece, score))
            lookup[piece] = Int64(idx)
        }
        let s = try OnnxSession(modelPath: modelPath, intraOpThreads: 3)
        session = s
        vocab = voc
        pieceToId = lookup
        return (s, voc, lookup)
    }

    private func encodeUnigram(
        _ text: String,
        vocab: [(piece: String, score: Float)],
        lookup: [String: Int64]
    ) -> [Int64] {
        let unkId: Int64 = lookup["<unk>"] ?? 3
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
                var matched = false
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
                        matched = true
                    }
                }
                if !matched {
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
