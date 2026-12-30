import Foundation
import PoppyBridge
import Security

public enum ByokProvider: String, CaseIterable, Identifiable, Codable, Sendable {
    case onDeviceSlm = "on-device-slm"
    case openai = "openai"
    case anthropic = "anthropic"
    case gemini = "gemini"
    case custom = "custom"

    public var id: String { rawValue }

    public var displayName: String {
        switch self {
        case .onDeviceSlm: return "On-Device SLM (Offline)"
        case .openai: return "OpenAI"
        case .anthropic: return "Anthropic"
        case .gemini: return "Google Gemini"
        case .custom: return "Custom (OpenAI-compatible)"
        }
    }

    public var availableModels: [String] {
        switch self {
        case .onDeviceSlm:
            return ["apple-foundation-model", "qwen2.5-1.5b-instruct-q4_k_m.gguf"]
        case .openai:
            return ["gpt-4o-mini", "gpt-4.1-mini", "gpt-4.1-nano", "gpt-4o", "o4-mini"]
        case .anthropic:
            return ["claude-3-5-haiku-latest", "claude-haiku-4-5", "claude-sonnet-4-5", "claude-3-7-sonnet-latest"]
        case .gemini:
            return ["gemini-2.5-flash", "gemini-2.5-flash-lite", "gemini-2.5-pro", "gemini-3.5-flash-lite", "gemini-2.0-flash"]
        case .custom:
            return ["gemma3:4b", "qwen3:4b", "llama3.2", "gpt-4o-mini"]
        }
    }

    public var defaultModel: String {
        availableModels.first ?? "gpt-4o-mini"
    }

    public var defaultEndpoint: String {
        switch self {
        case .onDeviceSlm: return ""
        case .openai: return "https://api.openai.com/v1/chat/completions"
        case .anthropic: return "https://api.anthropic.com/v1/messages"
        case .gemini: return "https://generativelanguage.googleapis.com/v1beta/models"
        case .custom: return "http://localhost:11434/v1/chat/completions"
        }
    }
}

public struct ByokMeaningResult: Equatable, Sendable {
    public let contextMeaning: String
    public let recommendedReading: String?
    public let explanation: String
    public let providerLabel: String
}

/// Secure macOS Keychain storage for BYOK API keys (never stored in plaintext UserDefaults).
public enum ByokKeychain {
    private static let service = "org.poppy.macos.byok"

    public static func saveKey(_ apiKey: String, for provider: ByokProvider) {
        let account = provider.rawValue
        let query: [String: Any] = [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: service,
            kSecAttrAccount as String: account,
        ]
        SecItemDelete(query as CFDictionary)
        let trimmed = apiKey.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty, let data = trimmed.data(using: .utf8) else { return }
        var add = query
        add[kSecValueData as String] = data
        SecItemAdd(add as CFDictionary, nil)
    }

    public static func loadKey(for provider: ByokProvider) -> String {
        let query: [String: Any] = [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: service,
            kSecAttrAccount as String: provider.rawValue,
            kSecReturnData as String: true,
            kSecMatchLimit as String: kSecMatchLimitOne,
        ]
        var result: AnyObject?
        guard SecItemCopyMatching(query as CFDictionary, &result) == errSecSuccess,
              let data = result as? Data,
              let key = String(data: data, encoding: .utf8)
        else { return "" }
        return key
    }
}

/// BYOK (Bring Your Own Key) context-aware word meaning service.
/// Runs strictly in the native macOS shell — `morph-core` remains 100% zero-network (`AGENTS.md §4.3`).
public final class ByokMeaningService: Sendable {
    public static let shared = ByokMeaningService()
    private init() {}

    public func explainInContext(
        word: String,
        sentence: String,
        language: Language,
        parses: [CandidateParse],
        provider: ByokProvider,
        model: String,
        customEndpoint: String,
        apiKey: String
    ) async throws -> ByokMeaningResult {
        let key = apiKey.trimmingCharacters(in: .whitespacesAndNewlines)
        if key.isEmpty && provider != .custom {
            throw NSError(
                domain: "PoppyBYOK",
                code: 401,
                userInfo: [NSLocalizedDescriptionKey: "Add your \(provider.displayName) API key in Settings → AI Context Meaning."]
            )
        }

        let langName: String = switch language {
        case .ar: "Arabic"
        case .de: "German"
        case .fa: "Persian"
        }

        let candidateSummary = parses.prefix(5).enumerated().map { idx, p in
            let rootStr = p.root.map { " [root \($0)]" } ?? ""
            return "\(idx + 1). \(p.vocalized ?? p.lemma) (\(p.pos))\(rootStr): \(p.gloss)"
        }.joined(separator: "\n")

        let systemPrompt = """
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

        let activeModel = model.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
            ? provider.defaultModel
            : model.trimmingCharacters(in: .whitespacesAndNewlines)

        let rawText: String
        switch provider {
        case .onDeviceSlm:
            throw NSError(domain: "PoppyBYOK", code: -1, userInfo: [NSLocalizedDescriptionKey: "Use OnDeviceSlmService for on-device SLM."])
        case .openai, .custom:
            let endpointStr = provider == .custom && !customEndpoint.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
                ? customEndpoint.trimmingCharacters(in: .whitespacesAndNewlines)
                : provider.defaultEndpoint
            rawText = try await callOpenAICompatible(
                endpoint: endpointStr, apiKey: key, model: activeModel,
                system: systemPrompt, user: userPrompt
            )
        case .anthropic:
            rawText = try await callAnthropic(
                apiKey: key, model: activeModel, system: systemPrompt, user: userPrompt
            )
        case .gemini:
            rawText = try await callGemini(
                apiKey: key, model: activeModel, system: systemPrompt, user: userPrompt
            )
        }

        return parseJsonReply(rawText, providerLabel: "\(provider.displayName) · \(activeModel)")
    }

    private func callOpenAICompatible(
        endpoint: String, apiKey: String, model: String, system: String, user: String
    ) async throws -> String {
        guard let url = URL(string: endpoint) else {
            throw NSError(domain: "PoppyBYOK", code: -1, userInfo: [NSLocalizedDescriptionKey: "Invalid endpoint URL"])
        }
        var req = URLRequest(url: url)
        req.httpMethod = "POST"
        req.setValue("application/json", forHTTPHeaderField: "Content-Type")
        if !apiKey.isEmpty {
            req.setValue("Bearer \(apiKey)", forHTTPHeaderField: "Authorization")
        }
        let payload: [String: Any] = [
            "model": model,
            "temperature": 0.1,
            "messages": [
                ["role": "system", "content": system],
                ["role": "user", "content": user],
            ],
        ]
        req.httpBody = try JSONSerialization.data(withJSONObject: payload)
        let (data, resp) = try await URLSession.shared.data(for: req)
        try ensureHttpOk(resp, data: data)
        let json = try JSONSerialization.jsonObject(with: data) as? [String: Any]
        let choices = json?["choices"] as? [[String: Any]]
        let msg = choices?.first?["message"] as? [String: Any]
        return (msg?["content"] as? String) ?? ""
    }

    private func callAnthropic(apiKey: String, model: String, system: String, user: String) async throws -> String {
        var req = URLRequest(url: URL(string: ByokProvider.anthropic.defaultEndpoint)!)
        req.httpMethod = "POST"
        req.setValue("application/json", forHTTPHeaderField: "Content-Type")
        req.setValue(apiKey, forHTTPHeaderField: "x-api-key")
        req.setValue("2023-06-01", forHTTPHeaderField: "anthropic-version")
        let payload: [String: Any] = [
            "model": model,
            "max_tokens": 300,
            "system": system,
            "messages": [["role": "user", "content": user]],
        ]
        req.httpBody = try JSONSerialization.data(withJSONObject: payload)
        let (data, resp) = try await URLSession.shared.data(for: req)
        try ensureHttpOk(resp, data: data)
        let json = try JSONSerialization.jsonObject(with: data) as? [String: Any]
        let content = json?["content"] as? [[String: Any]]
        return (content?.first?["text"] as? String) ?? ""
    }

    private func callGemini(apiKey: String, model: String, system: String, user: String) async throws -> String {
        let endpoint = "\(ByokProvider.gemini.defaultEndpoint)/\(model):generateContent?key=\(apiKey)"
        guard let url = URL(string: endpoint) else {
            throw NSError(domain: "PoppyBYOK", code: -1, userInfo: [NSLocalizedDescriptionKey: "Invalid Gemini URL"])
        }
        var req = URLRequest(url: url)
        req.httpMethod = "POST"
        req.setValue("application/json", forHTTPHeaderField: "Content-Type")
        let payload: [String: Any] = [
            "systemInstruction": ["parts": [["text": system]]],
            "contents": [["role": "user", "parts": [["text": user]]]],
            "generationConfig": ["temperature": 0.1, "responseMimeType": "application/json"],
        ]
        req.httpBody = try JSONSerialization.data(withJSONObject: payload)
        let (data, resp) = try await URLSession.shared.data(for: req)
        try ensureHttpOk(resp, data: data)
        let json = try JSONSerialization.jsonObject(with: data) as? [String: Any]
        let candidates = json?["candidates"] as? [[String: Any]]
        let content = candidates?.first?["content"] as? [String: Any]
        let parts = content?["parts"] as? [[String: Any]]
        return (parts?.first?["text"] as? String) ?? ""
    }

    private func ensureHttpOk(_ response: URLResponse, data: Data) throws {
        if let http = response as? HTTPURLResponse, !(200...299).contains(http.statusCode) {
            let body = String(data: data, encoding: .utf8) ?? ""
            throw NSError(
                domain: "PoppyBYOK",
                code: http.statusCode,
                userInfo: [NSLocalizedDescriptionKey: "API HTTP \(http.statusCode): \(body.prefix(180))"]
            )
        }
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
            contextMeaning: cleaned,
            recommendedReading: nil,
            explanation: "",
            providerLabel: providerLabel
        )
    }
}
