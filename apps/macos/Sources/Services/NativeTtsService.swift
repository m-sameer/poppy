import AVFoundation
import Foundation
import PoppyBridge

/// Offline system TTS (`AVSpeechSynthesizer`) for German (`de-DE`) and Persian (`fa-IR`)
/// so German and Persian have audio pronunciation parity with Arabic's Bayan TTS.
public final class NativeTtsService: NSObject, @unchecked Sendable, AVSpeechSynthesizerDelegate {
    public static let shared = NativeTtsService()

    private let synth = AVSpeechSynthesizer()
    private let lock = NSLock()
    private var onFinish: (@Sendable () -> Void)?

    private override init() {
        super.init()
        synth.delegate = self
    }

    public func speak(text: String, language: Language, onComplete: @escaping @Sendable () -> Void) {
        let trimmed = text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else {
            onComplete()
            return
        }
        stop()
        lock.lock()
        onFinish = onComplete
        lock.unlock()

        let utterance = AVSpeechUtterance(string: trimmed)
        let bcp47: String = switch language {
        case .de: "de-DE"
        case .fa: "fa-IR"
        case .ar: "ar-SA"
        }
        utterance.voice = AVSpeechSynthesisVoice(language: bcp47)
        utterance.rate = AVSpeechUtteranceDefaultSpeechRate * 0.92
        synth.speak(utterance)
    }

    public func stop() {
        if synth.isSpeaking {
            synth.stopSpeaking(at: .immediate)
        }
        lock.lock()
        let cb = onFinish
        onFinish = nil
        lock.unlock()
        cb?()
    }

    public func speechSynthesizer(_ synthesizer: AVSpeechSynthesizer, didFinish utterance: AVSpeechUtterance) {
        lock.lock()
        let cb = onFinish
        onFinish = nil
        lock.unlock()
        cb?()
    }

    public func speechSynthesizer(_ synthesizer: AVSpeechSynthesizer, didCancel utterance: AVSpeechUtterance) {
        lock.lock()
        let cb = onFinish
        onFinish = nil
        lock.unlock()
        cb?()
    }
}
