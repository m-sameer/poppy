import Foundation
@preconcurrency import PoppyBridge

/// High-accuracy Arabic dependency parser powered by `CAMeLBERT-Mix` + Biaffine head (int8 ONNX, MIT).
///
/// Runs asynchronously on Arabic sentences to upgrade the fast baseline `syntax.bin` tree
/// before `ArabertDpService` applies DP ambiguity refinements.
public final class CamelBertSyntaxService: @unchecked Sendable {
    public static let shared = CamelBertSyntaxService()

    private let lock = NSLock()
    private var session: OnnxSession?
    private var vocab: [String: Int64]?
    private var labels: [String]?

    private init() {}

    public struct RawSentenceScores: Sendable {
        public let mappedTokenIndices: [Int]
        public let width: Int
        public let numLabels: Int
        public let arcLogits: [Float]
        public let relLogits: [Float]
        public let labels: [String]
        /// Optional multi-task word-final iʿrāb logits `[W, 14]` (3rd ONNX output when present).
        public let irabLogits: [Float]?
        public let numIrabClasses: Int
    }

    /// Runs `CAMeLBERT-Mix` Biaffine ONNX on one sentence's token indices and returns raw
    /// `arc_logits [W, W]` and `rel_logits [W, W, L]` for joint neuro-symbolic MST decoding.
    public func scoreSentence(
        tokens: [TokenAnalysis],
        sentenceTokenIndices: [Int],
        modelPath: URL,
        vocabPath: URL,
        labelsPath: URL
    ) -> RawSentenceScores? {
        guard sentenceTokenIndices.count >= 2,
              let (sess, voc, labelTable) = try? loadIfPresent(
                  modelPath: modelPath, vocabPath: vocabPath, labelsPath: labelsPath
              )
        else { return nil }

        let wordCount = min(sentenceTokenIndices.count, 95)
        let clsId = voc["[CLS]"] ?? 2
        let sepId = voc["[SEP]"] ?? 3
        let unkId = voc["[UNK]"] ?? 1

        var inputIds: [Int64] = [clsId]
        var wordStarts: [Int64] = [0]
        var mappedIdxs: [Int] = []

        for k in 0..<wordCount {
            let ti = sentenceTokenIndices[k]
            let surf = tokens[ti].surface.replacingOccurrences(of: "ٱ", with: "ا")
            let subs = wordPieceEncode(surf, vocab: voc, unkId: unkId)
            if inputIds.count + subs.count + 1 > 256 { break }
            wordStarts.append(Int64(inputIds.count))
            inputIds.append(contentsOf: subs)
            mappedIdxs.append(ti)
        }
        inputIds.append(sepId)
        guard mappedIdxs.count >= 2 else { return nil }

        let sLen = Int64(inputIds.count)
        let wLen = Int64(wordStarts.count)
        let mask = Array(repeating: Int64(1), count: inputIds.count)

        guard let outs = try? sess.runFloatOutputsPositional(
            inputs: [
                ("input_ids", .int64(data: inputIds, shape: [1, sLen])),
                ("attention_mask", .int64(data: mask, shape: [1, sLen])),
                ("word_starts", .int64(data: wordStarts, shape: [1, wLen])),
            ]
        ), outs.count >= 2 else { return nil }

        let lCount = Int(outs[1].shape.last ?? Int64(labelTable.count))
        let irabData: [Float]? = outs.count >= 3 ? outs[2].data : nil
        let irabClasses: Int = outs.count >= 3 ? Int(outs[2].shape.last ?? 14) : 0
        return RawSentenceScores(
            mappedTokenIndices: mappedIdxs,
            width: Int(wLen),
            numLabels: lCount,
            arcLogits: outs[0].data,
            relLogits: outs[1].data,
            labels: labelTable,
            irabLogits: irabData,
            numIrabClasses: irabClasses
        )
    }

    /// Parses Arabic sentences with `CAMeLBERT-Mix` Biaffine int8 ONNX if the model is installed.
    /// Returns `nil` when the model is not installed or input is empty.
    public func parse(
        tokens: [TokenAnalysis],
        sentences: [SentenceSplit],
        modelPath: URL,
        vocabPath: URL,
        labelsPath: URL
    ) -> ([TokenAnalysis], [DependencyArc])? {
        guard !tokens.isEmpty,
              let (sess, voc, labelTable) = try? loadIfPresent(
                  modelPath: modelPath, vocabPath: vocabPath, labelsPath: labelsPath
              )
        else { return nil }

        var updatedTokens = tokens
        var anyParsed = false

        for sent in sentences {
            let start = Int(sent.span.utf16Start)
            let end = Int(sent.span.utf16End)
            let idxs = updatedTokens.indices.filter { i in
                let t = Int(updatedTokens[i].span.utf16Start)
                return t >= start && t < end
            }
            guard idxs.count >= 2 else { continue }
            let wordCount = min(idxs.count, 95)

            let clsId = voc["[CLS]"] ?? 2
            let sepId = voc["[SEP]"] ?? 3
            let unkId = voc["[UNK]"] ?? 1

            var inputIds: [Int64] = [clsId]
            var wordStarts: [Int64] = [0]
            var mappedIdxs: [Int] = []

            for k in 0..<wordCount {
                let ti = idxs[k]
                let surf = updatedTokens[ti].surface.replacingOccurrences(of: "ٱ", with: "ا")
                let subs = wordPieceEncode(surf, vocab: voc, unkId: unkId)
                if inputIds.count + subs.count + 1 > 256 { break }
                wordStarts.append(Int64(inputIds.count))
                inputIds.append(contentsOf: subs)
                mappedIdxs.append(ti)
            }
            inputIds.append(sepId)
            guard mappedIdxs.count >= 2 else { continue }

            let sLen = Int64(inputIds.count)
            let wLen = Int64(wordStarts.count)
            let mask = Array(repeating: Int64(1), count: inputIds.count)

            guard let outs = try? sess.runFloatOutputsPositional(
                inputs: [
                    ("input_ids", .int64(data: inputIds, shape: [1, sLen])),
                    ("attention_mask", .int64(data: mask, shape: [1, sLen])),
                    ("word_starts", .int64(data: wordStarts, shape: [1, wLen])),
                ]
            ), outs.count >= 2 else { continue }

            let arcLogits = outs[0].data
            let relLogits = outs[1].data
            let w = Int(wLen)
            let lCount = Int(outs[1].shape.last ?? Int64(labelTable.count))

            // Decode best head (0 = root, 1..w-1 = local word h-1) + softmax confidence
            var predHead = Array(repeating: 0, count: w)
            var predConf = Array(repeating: Float(1.0), count: w)

            for i in 1..<w {
                let rowBase = i * w
                var maxVal = -Float.infinity
                var bestH = 0
                for h in 0..<w where h != i {
                    let v = arcLogits[rowBase + h]
                    if v > maxVal {
                        maxVal = v
                        bestH = h
                    }
                }
                var sumExp: Float = 0
                for h in 0..<w where h != i {
                    sumExp += exp(arcLogits[rowBase + h] - maxVal)
                }
                predHead[i] = bestH
                predConf[i] = 1.0 / max(sumExp, 1e-9)
            }

            // Break any cycles deterministically on the lowest-confidence node.
            for startNode in 1..<w {
                var visited: [Int: Int] = [:]
                var chain: [Int] = []
                var cur = startNode
                while cur != 0 && visited[cur] == nil {
                    visited[cur] = chain.count
                    chain.append(cur)
                    cur = predHead[cur]
                }
                if cur != 0, let loopStart = visited[cur] {
                    let cycle = chain[loopStart...]
                    if let weakest = cycle.min(by: { predConf[$0] < predConf[$1] }) {
                        predHead[weakest] = 0
                    }
                }
            }

            for k in 0..<mappedIdxs.count {
                let ti = mappedIdxs[k]
                let i = k + 1
                let h = predHead[i]
                let localHead = (h == 0) ? k : (h - 1)
                let relBase = (i * w + h) * lCount
                var bestRel = 0
                var bestRelVal = -Float.infinity
                for r in 0..<lCount where relBase + r < relLogits.count {
                    let v = relLogits[relBase + r]
                    if v > bestRelVal {
                        bestRelVal = v
                        bestRel = r
                    }
                }
                let relName = (h == 0)
                    ? "root"
                    : (bestRel < labelTable.count ? labelTable[bestRel] : "irab:other")
                let conf = predConf[i]
                let existing = updatedTokens[ti].syntax
                let pos = existing?.pos ?? updatedTokens[ti].parses.first?.pos ?? .noun
                let posScore = existing?.posScore ?? 1.0
                let shortLabel = relName.hasPrefix("irab:")
                    ? String(relName.dropFirst(5))
                    : relName

                updatedTokens[ti].syntax = TokenSyntax(
                    head: UInt32(localHead),
                    relation: relName,
                    pos: pos,
                    posScore: posScore,
                    confidence: conf,
                    uncertain: conf < 0.7,
                    shortLabel: shortLabel,
                    source: "CAMeLBERT-Mix Biaffine (int8 ONNX · \(Int((conf * 100).rounded()))%)"
                )
            }
            anyParsed = true
        }

        guard anyParsed else { return nil }
        let arcs = DependencyArcs.build(tokens: updatedTokens, sentences: sentences)
        return (updatedTokens, arcs)
    }

    private func loadIfPresent(
        modelPath: URL,
        vocabPath: URL,
        labelsPath: URL
    ) throws -> (OnnxSession, [String: Int64], [String])? {
        guard FileManager.default.fileExists(atPath: modelPath.path),
              FileManager.default.fileExists(atPath: vocabPath.path),
              FileManager.default.fileExists(atPath: labelsPath.path)
        else { return nil }
        lock.lock()
        defer { lock.unlock() }
        if let s = session, let v = vocab, let l = labels {
            return (s, v, l)
        }
        let s = try OnnxSession(modelPath: modelPath.path, intraOpThreads: 3)
        let vocabLines = try String(contentsOf: vocabPath, encoding: .utf8)
            .split(separator: "\n", omittingEmptySubsequences: false)
        var vMap: [String: Int64] = [:]
        vMap.reserveCapacity(vocabLines.count)
        for (idx, line) in vocabLines.enumerated() {
            let tok = line.trimmingCharacters(in: .whitespacesAndNewlines)
            if !tok.isEmpty { vMap[tok] = Int64(idx) }
        }
        let labelData = try Data(contentsOf: labelsPath)
        let lArr = try JSONDecoder().decode([String].self, from: labelData)
        session = s
        vocab = vMap
        labels = lArr
        return (s, vMap, lArr)
    }

    private func wordPieceEncode(_ word: String, vocab: [String: Int64], unkId: Int64) -> [Int64] {
        let chars = Array(word)
        guard !chars.isEmpty else { return [unkId] }
        var out: [Int64] = []
        var start = 0
        while start < chars.count {
            var end = chars.count
            var matched: Int64?
            while start < end {
                var sub = String(chars[start..<end])
                if start > 0 { sub = "##" + sub }
                if let id = vocab[sub] {
                    matched = id
                    break
                }
                end -= 1
            }
            if let id = matched {
                out.append(id)
                start = end
            } else {
                return [unkId]
            }
        }
        return out
    }
}
