import AppKit
import Carbon
import Foundation

/// Saves and restores `NSPasteboard.general` around a synthetic `⌘C` (`CGEvent`) copy
/// when the focused application does not expose `kAXSelectedTextAttribute` (`SPEC.md §8.1`).
public final class PasteboardFallback {
    public struct PasteboardSnapshot {
        public let items: [[NSPasteboard.PasteboardType: Data]]
    }

    private let timeoutMs: Int
    private let pollIntervalMs: Int

    public init(timeoutMs: Int = 80, pollIntervalMs: Int = 5) {
        self.timeoutMs = timeoutMs
        self.pollIntervalMs = pollIntervalMs
    }

    /// Captures all representations of every item currently on the pasteboard.
    public static func snapshot(_ pasteboard: NSPasteboard = .general) -> PasteboardSnapshot {
        guard let pbItems = pasteboard.pasteboardItems else {
            return PasteboardSnapshot(items: [])
        }
        let captured: [[NSPasteboard.PasteboardType: Data]] = pbItems.map { item in
            var dict: [NSPasteboard.PasteboardType: Data] = [:]
            for type in item.types {
                if let data = item.data(forType: type) {
                    dict[type] = data
                }
            }
            return dict
        }
        return PasteboardSnapshot(items: captured)
    }

    /// Restores a previously captured snapshot to the pasteboard.
    public static func restore(_ snapshot: PasteboardSnapshot, to pasteboard: NSPasteboard = .general) {
        pasteboard.clearContents()
        guard !snapshot.items.isEmpty else { return }

        let restoredItems: [NSPasteboardItem] = snapshot.items.compactMap { representations in
            guard !representations.isEmpty else { return nil }
            let item = NSPasteboardItem()
            for (type, data) in representations {
                item.setData(data, forType: type)
            }
            return item
        }
        if !restoredItems.isEmpty {
            pasteboard.writeObjects(restoredItems)
        }
    }

    /// Snapshots `NSPasteboard.general`, synthesizes `⌘C`, waits up to `timeoutMs` for
    /// `changeCount` to increment, reads the string, and restores the original pasteboard.
    public func captureViaCopy() -> String? {
        let pasteboard = NSPasteboard.general
        let saved = Self.snapshot(pasteboard)
        let initialChangeCount = pasteboard.changeCount

        Self.synthesizeCommandC()

        let deadline = DispatchTime.now().uptimeNanoseconds + UInt64(timeoutMs) * 1_000_000
        var copiedText: String?

        while DispatchTime.now().uptimeNanoseconds < deadline {
            if pasteboard.changeCount != initialChangeCount {
                copiedText = pasteboard.string(forType: .string)
                break
            }
            usleep(useconds_t(pollIntervalMs * 1000))
        }

        // Always restore the user's original clipboard contents.
        Self.restore(saved, to: pasteboard)
        return copiedText
    }

    private static func synthesizeCommandC() {
        guard let source = CGEventSource(stateID: .combinedSessionState) else { return }
        let cKeyCode = CGKeyCode(kVK_ANSI_C)

        guard let keyDown = CGEvent(keyboardEventSource: source, virtualKey: cKeyCode, keyDown: true),
              let keyUp = CGEvent(keyboardEventSource: source, virtualKey: cKeyCode, keyDown: false)
        else {
            return
        }

        keyDown.flags = .maskCommand
        keyUp.flags = .maskCommand

        keyDown.post(tap: .cghidEventTap)
        keyUp.post(tap: .cghidEventTap)
    }
}
