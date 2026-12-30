import AVFoundation
import Foundation
import PoppyBridge

/// Full 4-ONNX Bayan Arabic TTS pipeline on macOS (`https://github.com/Amawawdeh/bayan-arabic-tts`).
///
/// Runs:
/// 1. `catt_eo.onnx` (line + split-clause passes)
/// 2. `catt_ed_encoder.onnx` + `catt_ed_decoder.onnx` (greedy autoregressive encoder-decoder)
/// 3. `rawi_ensemble.onnx` (NFD character gating)
/// 4. Pure-Rust phonetic consensus voting, MSA grammar/pausal/wasl rules, and Tiny-Voca phonemizer
/// 5. `tiny-voca.onnx` (24 kHz PM2/SM3 neural acoustic vocoder) + RIFF WAV normalization & playback
public final class BayanTtsService: NSObject, @unchecked Sendable {
    public static let shared = BayanTtsService()

    private let lock = NSLock()
    private var cattEo: OnnxSession?
    private var cattEdEnc: OnnxSession?
    private var cattEdDec: OnnxSession?
    private var rawi: OnnxSession?
    private var rawiVocabJson: String?
    private var tinyVoca: OnnxSession?
    private var player: AVAudioPlayer?

    private override init() {
        super.init()
    }

    public func stop() {
        lock.lock()
        let p = player
        player = nil
        lock.unlock()
        p?.stop()
    }

    /// Fast neural Arabic diacritization (~25–35 ms) using Bayan's `catt_eo.onnx` alone,
    /// without loading or running the acoustic vocoder. Returns `nil` if `catt_eo.onnx` is not installed.
    public func diacritizeFast(text: String, modelsRoot: URL) -> String? {
        guard !text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty,
              let eo = loadCattEoIfPresent(modelsRoot: modelsRoot)
        else { return nil }
        return try? runCattEo(eo, text: text)
    }

    private func loadCattEoIfPresent(modelsRoot: URL) -> OnnxSession? {
        lock.lock()
        defer { lock.unlock() }
        if let eo = cattEo { return eo }
        let path = modelsRoot.appendingPathComponent("bayan/catt_eo.onnx").path
        guard FileManager.default.fileExists(atPath: path) else { return nil }
        guard let eo = try? OnnxSession(modelPath: path, intraOpThreads: 3) else { return nil }
        self.cattEo = eo
        return eo
    }

    /// Synthesize and play an Arabic sentence/word using the full 4-ONNX Bayan pipeline.
    /// Returns the fused diacritized Arabic reading that was spoken.
    public func speak(
        text: String,
        poppyVocalized: String?,
        voice: String = "pm2",
        modelsRoot: URL
    ) throws -> String {
        let sessions = try loadSessions(modelsRoot: modelsRoot)
        let expanded = bayanExpandNumbers(text: text)
        let sentences = splitSentences(expanded)
        guard !sentences.isEmpty else {
            throw OnnxRuntimeError.runtimeError("Nothing to pronounce")
        }

        var vowelledLines: [String] = []
        var waveforms: [[Float]] = []

        for line in sentences {
            // 1. CATT-EO baseline
            let eoReading = try runCattEo(sessions.cattEo, text: line)
            // 2. CATT-EO clause-split variant (`split`)
            let splitReading = try runCattEoSplit(sessions.cattEo, text: line)
            // 3. CATT-ED autoregressive encoder-decoder (`ed`)
            let edReading = try runCattEd(enc: sessions.cattEdEnc, dec: sessions.cattEdDec, text: line)
            // 4. Rawi Ensemble (`rawi`)
            let rawiReading = try runRawi(sessions.rawi, vocabJson: sessions.rawiVocab, text: line)

            // 5. Fuse all specialist readings + Poppy's own vocalizer via morph-core Bayan engine
            let fused = bayanFuseReadings(
                originalLine: line,
                specialistCandidates: [eoReading, edReading, rawiReading, splitReading],
                poppyVocalized: sentences.count == 1 ? poppyVocalized : nil
            )
            vowelledLines.append(fused)

            // 6. Phonemize + synthesize via Tiny-Voca 24 kHz ONNX (`PM2` / `SM3`)
            let packet = try bayanPhonemizePhrase(vowelledSentence: fused, voice: voice)
            let audio = try runTinyVoca(sessions.tinyVoca, packet: packet)
            waveforms.append(audio)
        }

        let wavData = try bayanRenderWav(phraseWaveforms: waveforms)
        let audioPlayer = try AVAudioPlayer(data: wavData)
        audioPlayer.prepareToPlay()
        lock.lock()
        self.player?.stop()
        self.player = audioPlayer
        lock.unlock()
        audioPlayer.play()

        return vowelledLines.joined(separator: " ")
    }

    private struct Sessions {
        let cattEo: OnnxSession
        let cattEdEnc: OnnxSession
        let cattEdDec: OnnxSession
        let rawi: OnnxSession
        let rawiVocab: String
        let tinyVoca: OnnxSession
    }

    private func loadSessions(modelsRoot: URL) throws -> Sessions {
        lock.lock()
        defer { lock.unlock() }
        if let eo = cattEo, let edE = cattEdEnc, let edD = cattEdDec,
           let rw = rawi, let rv = rawiVocabJson, let tv = tinyVoca
        {
            return Sessions(cattEo: eo, cattEdEnc: edE, cattEdDec: edD, rawi: rw, rawiVocab: rv, tinyVoca: tv)
        }
        let dir = modelsRoot.appendingPathComponent("bayan")
        let eo = try OnnxSession(modelPath: dir.appendingPathComponent("catt_eo.onnx").path, intraOpThreads: 3)
        let edE = try OnnxSession(modelPath: dir.appendingPathComponent("catt_ed_encoder.onnx").path, intraOpThreads: 3)
        let edD = try OnnxSession(modelPath: dir.appendingPathComponent("catt_ed_decoder.onnx").path, intraOpThreads: 3)
        let rw = try OnnxSession(modelPath: dir.appendingPathComponent("rawi_ensemble.onnx").path, intraOpThreads: 1)
        let rv = try String(contentsOf: dir.appendingPathComponent("rawi_vocab.json"), encoding: .utf8)
        let tv = try OnnxSession(modelPath: dir.appendingPathComponent("tiny-voca.onnx").path, intraOpThreads: 4)

        self.cattEo = eo
        self.cattEdEnc = edE
        self.cattEdDec = edD
        self.rawi = rw
        self.rawiVocabJson = rv
        self.tinyVoca = tv
        return Sessions(cattEo: eo, cattEdEnc: edE, cattEdDec: edD, rawi: rw, rawiVocab: rv, tinyVoca: tv)
    }

    private func runCattEo(_ sess: OnnxSession, text: String) throws -> String {
        let ids = bayanCattEoEncode(text: text)
        guard !ids.isEmpty else { return text }
        let n = Int64(ids.count)
        let mask = Array(repeating: true, count: ids.count * ids.count)
        let outs = try sess.runFloatOutputsPositional(
            inputs: [
                ("src", .int64(data: ids, shape: [1, n])),
                ("src_mask", .bool(data: mask, shape: [1, 1, n, n])),
            ]
        )
        guard let logits = outs.first else { return text }
        let classes = Int(logits.shape.last ?? 18)
        var tags: [Int64] = []
        tags.reserveCapacity(ids.count)
        for i in 0..<ids.count {
            let base = i * classes
            var bestIdx = 0
            var bestVal = -Float.infinity
            for c in 0..<classes where base + c < logits.data.count {
                let v = logits.data[base + c]
                if v > bestVal {
                    bestVal = v
                    bestIdx = c
                }
            }
            tags.append(Int64(bestIdx))
        }
        return bayanCattEoDecode(text: text, tagIds: tags)
    }

    private func runCattEoSplit(_ sess: OnnxSession, text: String) throws -> String {
        let parts = text.split(whereSeparator: { ".!؟،,".contains($0) })
        if parts.count <= 1 { return try runCattEo(sess, text: text) }
        var out = text
        for part in parts {
            let sub = String(part)
            let pred = try runCattEo(sess, text: sub)
            if let range = out.range(of: sub) {
                out.replaceSubrange(range, with: pred)
            }
        }
        return out
    }

    private func runCattEd(enc: OnnxSession, dec: OnnxSession, text: String) throws -> String {
        let chunks = bayanCattEdChunks(text: text)
        guard !chunks.isEmpty else { return text }
        var allChunkTags: [[Int64]] = []
        for chunk in chunks {
            let src: [Int64] = [1] + chunk.tokenIds + [2]
            let size = src.count
            let fullMask = Array(repeating: true, count: size * size)
            let encOut = try enc.runFloatOutputsPositional(
                inputs: [
                    ("src", .int64(data: src, shape: [1, Int64(size)])),
                    ("src_mask", .bool(data: fullMask, shape: [1, 1, Int64(size), Int64(size)])),
                ]
            )
            guard let memory = encOut.first else {
                allChunkTags.append(Array(repeating: 3, count: chunk.tokenIds.count))
                continue
            }

            var trg: [Int64] = [1]
            var predicted: [Int64] = []
            predicted.reserveCapacity(chunk.tokenIds.count)

            for (idx, tok) in chunk.tokenIds.enumerated() {
                let step = idx + 1
                if tok == 3 {
                    trg.append(3)
                    predicted.append(3)
                    continue
                }
                var causal = Array(repeating: false, count: step * step)
                for r in 0..<step {
                    for c in 0...r {
                        causal[r * step + c] = true
                    }
                }
                let srcTrgMask = Array(repeating: true, count: step * size)
                let decOut = try dec.runFloatOutputsPositional(
                    inputs: [
                        ("trg", .int64(data: trg, shape: [1, Int64(step)])),
                        ("enc_src", .float32(data: memory.data, shape: memory.shape)),
                        ("trg_mask", .bool(data: causal, shape: [1, 1, Int64(step), Int64(step)])),
                        ("src_trg_mask", .bool(data: srcTrgMask, shape: [1, 1, Int64(step), Int64(size)])),
                    ]
                )
                guard let scores = decOut.first else {
                    trg.append(3)
                    predicted.append(3)
                    continue
                }
                let classes = Int(scores.shape.last ?? 18)
                let rowStart = (step - 1) * classes
                var bestOffset = 0
                var bestVal = -Float.infinity
                for c in 3..<classes where rowStart + c < scores.data.count {
                    let v = scores.data[rowStart + c]
                    if v > bestVal {
                        bestVal = v
                        bestOffset = c - 3
                    }
                }
                let tag = Int64(3 + bestOffset)
                trg.append(tag)
                predicted.append(tag)
            }
            allChunkTags.append(predicted)
        }
        return bayanCattEdDecode(text: text, chunks: chunks, chunkTags: allChunkTags)
    }

    private func runRawi(_ sess: OnnxSession, vocabJson: String, text: String) throws -> String {
        let prompt = try bayanRawiEncode(text: text, vocabJson: vocabJson)
        guard !prompt.inputIds.isEmpty else { return text }
        let out = try sess.runInt64Outputs(
            inputs: [("input", .int64(data: prompt.inputIds, shape: [1, Int64(prompt.inputIds.count)]))],
            outputNames: ["gated_cls"]
        )
        guard let cls = out["gated_cls"] else { return text }
        return try bayanRawiDecode(
            text: text,
            vocabJson: vocabJson,
            charOffsets: prompt.charOffsets,
            gatedCls: cls.data
        )
    }

    private func runTinyVoca(_ sess: OnnxSession, packet: BayanSynthPacket) throws -> [Float] {
        let attempts: [([Int64], [Int64], [UInt32])] = packet.addedCueIndices.isEmpty
            ? [(packet.tokensNoCues, packet.stressNoCues, [])]
            : [
                (packet.tokensWithCues, packet.stressWithCues, packet.addedCueIndices),
                (packet.tokensNoCues, packet.stressNoCues, []),
            ]

        var lastAudio: [Float] = []
        for (tokens, stress, added) in attempts {
            let n = Int64(tokens.count)
            let outs = try sess.runFloatOutputsPositional(
                inputs: [
                    ("tokens", .int64(data: tokens, shape: [1, n])),
                    ("stress", .int64(data: stress, shape: [1, n])),
                    ("voice", .int64(data: [packet.speakerId], shape: [1])),
                    ("speed", .float32(data: [packet.speed], shape: [1])),
                    ("pitch_shift", .float32(data: [0.0], shape: [1])),
                    ("pitch_range", .float32(data: [1.12], shape: [1])),
                ]
            )
            let audio = outs.first?.data ?? []
            lastAudio = audio
            if added.isEmpty {
                return audio
            }
            if outs.count > 1 {
                let durs = outs[1].data
                let allZero = added.allSatisfy { idx in
                    Int(idx) < durs.count && durs[Int(idx)] == 0
                }
                if allZero {
                    return audio
                }
            }
        }
        return lastAudio
    }

    private func splitSentences(_ text: String) -> [String] {
        var out: [String] = []
        for raw in text.components(separatedBy: CharacterSet(charactersIn: "\n.!?؟")) {
            let s = raw.trimmingCharacters(in: .whitespacesAndNewlines)
            guard !s.isEmpty else { continue }
            if s.count <= 200 {
                out.append(s)
            } else {
                for clause in s.components(separatedBy: CharacterSet(charactersIn: "،,:؛")) {
                    let c = clause.trimmingCharacters(in: .whitespacesAndNewlines)
                    if !c.isEmpty { out.append(c) }
                }
            }
        }
        return out
    }
}
