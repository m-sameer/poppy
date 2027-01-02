import Foundation
@preconcurrency import PoppyBridge
#if canImport(FoundationModels)
    import FoundationModels
#endif

/// 100% offline grounded Small Language Model service on macOS.
///
/// 1. Uses Apple's built-in on-device `FoundationModels` (`LanguageModelSession`, macOS 26+, 0 MB download)
///    when available and selected (`apple-foundation-model`).
/// 2. Or runs `Qwen2.5-1.5B-Instruct` GGUF (`qwen2.5-1.5b-instruct-q4_k_m.gguf`, Apache-2.0, downloaded on demand)
///    via local `llama-cli` (`/opt/homebrew/bin/llama-cli` or `/usr/local/bin/llama-cli`).
public final class OnDeviceSlmService: Sendable {
    public static let shared = OnDeviceSlmService()
    private init() {}

    public func explainInContext(
        word: String,
        sentence: String,
        language: Language,
        parses: [CandidateParse],
        selectedModel: String,
        modelsRoot: URL
    ) async throws -> ByokMeaningResult {
        let langName = switch language {
        case .ar: "Arabic"
        case .de: "German"
        case .fa: "Persian"
        }

        let candidateSummary = parses.prefix(5).enumerated().map { idx, p in
            let rootStr = p.root.map { " [root \($0)]" } ?? ""
            return "\(idx + 1). \(p.vocalized ?? p.lemma) (\(p.pos))\(rootStr): \(p.gloss)"
        }.joined(separator: "\n")

        let instructions = """
        You are an expert philologist in \(langName). Given a target word, its surrounding sentence, and offline morphological parses, explain the exact context-specific meaning of the word in THIS sentence.
        Respond strictly as compact JSON with keys:
        {"context_meaning": "concise English meaning in this sentence (<= 15 words)", "recommended_reading": "the best matching vocalized/lemma reading from the candidates", "explanation": "1-2 sentences explaining how grammar/context selects this sense."}
        """
        let userPrompt = """
        Word: \(word)
        Sentence: \(sentence.isEmpty ? word : sentence)
        Offline parses:
        \(candidateSummary.isEmpty ? "(no dictionary entry)" : candidateSummary)
        """

        // 1. Apple on-device FoundationModels (macOS 26+, 0 MB download)
        #if canImport(FoundationModels)
            if #available(macOS 26.0, *), selectedModel != "qwen2.5-1.5b-instruct-q4_k_m.gguf" {
                let model = SystemLanguageModel.default
                if case .available = model.availability {
                    let session = LanguageModelSession(instructions: instructions)
                    let response = try await session.respond(to: userPrompt)
                    return parseJsonReply(response.content, providerLabel: "On-Device SLM · Apple Foundation Model")
                }
            }
        #endif

        // 2. Local Qwen2.5-1.5B-Instruct GGUF via llama-cli
        let ggufPath = modelsRoot.appendingPathComponent("local-slm/qwen2.5-1.5b-instruct-q4_k_m.gguf")
        guard FileManager.default.fileExists(atPath: ggufPath.path) else {
            throw NSError(
                domain: "PoppyOnDeviceSLM",
                code: 404,
                userInfo: [NSLocalizedDescriptionKey: "Download the On-Device Grounded SLM (Qwen2.5-1.5B, ~1.1 GB) in Settings → On-Device Models (or enable Apple Intelligence in macOS System Settings)."]
            )
        }
        let llamaCandidates = ["/opt/homebrew/bin/llama-cli", "/usr/local/bin/llama-cli"]
        guard let llamaBin = llamaCandidates.first(where: { FileManager.default.isExecutableFile(atPath: $0) }) else {
            throw NSError(
                domain: "PoppyOnDeviceSLM",
                code: 404,
                userInfo: [NSLocalizedDescriptionKey: "Install llama.cpp (`brew install llama.cpp`) to run Qwen2.5-1.5B GGUF locally, or select Apple Foundation Model."]
            )
        }

        let chatPrompt = "<|im_start|>system\n\(instructions)<|im_end|>\n<|im_start|>user\n\(userPrompt)<|im_end|>\n<|im_start|>assistant\n"
        let raw = try await Task.detached(priority: .userInitiated) {
            let proc = Process()
            proc.executableURL = URL(fileURLWithPath: llamaBin)
            proc.arguments = [
                "-m", ggufPath.path,
                "-p", chatPrompt,
                "-n", "220",
                "--temp", "0.1",
                "--no-display-prompt",
            ]
            let outPipe = Pipe()
            proc.standardOutput = outPipe
            proc.standardError = Pipe()
            try proc.run()
            proc.waitUntilExit()
            let data = outPipe.fileHandleForReading.readDataToEndOfFile()
            return String(data: data, encoding: .utf8) ?? ""
        }.value

        return parseJsonReply(raw, providerLabel: "On-Device SLM · Qwen2.5-1.5B (GGUF)")
    }

    private func parseJsonReply(_ raw: String, providerLabel: String) -> ByokMeaningResult {
        var cleaned = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        if let start = cleaned.firstIndex(of: "{"), let end = cleaned.lastIndex(of: "}") {
            cleaned = String(cleaned[start...end])
        }
        if let data = cleaned.data(using: .utf8),
           let obj = try? JSONSerialization.jsonObject(with: data) as? [String: Any]
        {
            return ByokMeaningResult(
                contextMeaning: (obj["context_meaning"] as? String) ?? cleaned,
                recommendedReading: obj["recommended_reading"] as? String,
                explanation: (obj["explanation"] as? String) ?? "",
                providerLabel: providerLabel
            )
        }
        return ByokMeaningResult(
            contextMeaning: cleaned.isEmpty ? "No response generated." : cleaned,
            recommendedReading: nil,
            explanation: "",
            providerLabel: providerLabel
        )
    }
}
