import AppKit
import ApplicationServices
import Foundation

/// Result of capturing selected text and optional sentence context from the focused macOS app.
public struct CapturedSelection: Equatable, Sendable {
    public let surface: String
    public let contextSentence: String?
    public let cursorUtf16Offset: UInt32?
    /// Selection bounding rectangle in AppKit global screen coordinates (origin bottom-left).
    public let anchorRect: CGRect
    public let source: CaptureSource

    public init(
        surface: String,
        contextSentence: String?,
        cursorUtf16Offset: UInt32?,
        anchorRect: CGRect,
        source: CaptureSource
    ) {
        self.surface = surface
        self.contextSentence = contextSentence
        self.cursorUtf16Offset = cursorUtf16Offset
        self.anchorRect = anchorRect
        self.source = source
    }
}

public enum CaptureSource: String, Equatable, Sendable {
    case accessibility
    case pasteboardFallback
}

/// Interpretation of a captured selection for the lookup pipeline.
/// A multi-word selection is a set of individual lookups, not one word:
/// the popup analyzes the first word, uses the selection as context, and
/// lists every selected word (via the sentence ribbon) so each can be
/// opened individually.
public struct LookupTarget: Equatable, Sendable {
    public let surface: String
    public let contextSentence: String?
    public let cursorUtf16Offset: UInt32?
    public let multiWordSelection: Bool
}

public enum CaptureError: Error, Equatable, LocalizedError {
    case accessibilityNotTrusted
    case secureFieldBlocked
    case emptySelection

    public var errorDescription: String? {
        switch self {
        case .accessibilityNotTrusted:
            return "Accessibility permission is required to capture selected text."
        case .secureFieldBlocked:
            return "Capture is disabled inside password fields."
        case .emptySelection:
            return "No text is currently selected."
        }
    }
}

/// Captures selected text, surrounding sentence context, and screen bounds via `AXUIElement`,
/// falling back to `PasteboardFallback` when an app does not expose `AXSelectedText`.
/// Strictly refuses to capture from `kAXSecureTextFieldSubrole` password fields (`SPEC.md §8.1`).
public final class AccessibilityCapture {
    private let pasteboardFallback: PasteboardFallback

    public init(pasteboardFallback: PasteboardFallback = PasteboardFallback()) {
        self.pasteboardFallback = pasteboardFallback
    }

    public static func isAccessibilityTrusted(prompt: Bool = false) -> Bool {
        let key = kAXTrustedCheckOptionPrompt.takeUnretainedValue() as String
        let options = [key: prompt] as CFDictionary
        return AXIsProcessTrustedWithOptions(options)
    }

    public static func openAccessibilitySettings() {
        if let url = URL(string: "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility") {
            NSWorkspace.shared.open(url)
        }
    }

    /// Captures the current selection synchronously (called off-main or with brief pasteboard wait).
    public func captureSelection() -> Result<CapturedSelection, CaptureError> {
        guard Self.isAccessibilityTrusted(prompt: false) else {
            return .failure(.accessibilityNotTrusted)
        }

        let fallbackAnchor = Self.mouseAnchorRect()
        let systemWide = AXUIElementCreateSystemWide()
        var focusedObj: CFTypeRef?
        let focusStatus = AXUIElementCopyAttributeValue(
            systemWide,
            kAXFocusedUIElementAttribute as CFString,
            &focusedObj
        )

        if focusStatus == .success, let focused = focusedObj {
            // CFGetTypeID check ensures safe downcast to AXUIElement.
            if CFGetTypeID(focused) == AXUIElementGetTypeID() {
                let element = focused as! AXUIElement

                if Self.isSecureTextField(element) {
                    return .failure(.secureFieldBlocked)
                }

                if let axSelection = Self.readAXSelection(from: element, fallbackAnchor: fallbackAnchor) {
                    return .success(axSelection)
                }
            }
        }

        // Fallback: synthesize Cmd+C with full NSPasteboard save/restore.
        if let copied = pasteboardFallback.captureViaCopy(),
           let cleaned = Self.sanitizeSelectedToken(copied)
        {
            return .success(
                CapturedSelection(
                    surface: cleaned,
                    contextSentence: nil,
                    cursorUtf16Offset: nil,
                    anchorRect: fallbackAnchor,
                    source: .pasteboardFallback
                )
            )
        }

        return .failure(.emptySelection)
    }

    // MARK: - Accessibility Helpers

    private static func isSecureTextField(_ element: AXUIElement) -> Bool {
        var subroleObj: CFTypeRef?
        let status = AXUIElementCopyAttributeValue(
            element,
            kAXSubroleAttribute as CFString,
            &subroleObj
        )
        guard status == .success, let subrole = subroleObj as? String else {
            return false
        }
        return subrole == (kAXSecureTextFieldSubrole as String)
    }

    private static func readAXSelection(
        from element: AXUIElement,
        fallbackAnchor: CGRect
    ) -> CapturedSelection? {
        var selectedTextObj: CFTypeRef?
        let textStatus = AXUIElementCopyAttributeValue(
            element,
            kAXSelectedTextAttribute as CFString,
            &selectedTextObj
        )
        guard textStatus == .success,
              let rawSelected = selectedTextObj as? String,
              let surface = sanitizeSelectedToken(rawSelected)
        else {
            return nil
        }

        var contextSentence: String?
        var cursorOffset: UInt32?
        var anchorRect = fallbackAnchor

        var rangeObj: CFTypeRef?
        let rangeStatus = AXUIElementCopyAttributeValue(
            element,
            kAXSelectedTextRangeAttribute as CFString,
            &rangeObj
        )

        if rangeStatus == .success,
           let rangeVal = rangeObj,
           CFGetTypeID(rangeVal) == AXValueGetTypeID()
        {
            let axRange = rangeVal as! AXValue
            var cfRange = CFRange(location: 0, length: 0)
            if AXValueGetValue(axRange, .cfRange, &cfRange) {
                // Attempt to read surrounding sentence from kAXValueAttribute.
                var valueObj: CFTypeRef?
                if AXUIElementCopyAttributeValue(element, kAXValueAttribute as CFString, &valueObj) == .success,
                   let fullText = valueObj as? String
                {
                    let extracted = extractSentenceContext(
                        from: fullText,
                        selectedRange: NSRange(location: cfRange.location, length: cfRange.length)
                    )
                    contextSentence = extracted?.sentence
                    cursorOffset = extracted?.cursorUtf16Offset
                }

                // Attempt to read selection screen bounds via kAXBoundsForRangeParameterizedAttribute.
                if let bounds = readBoundsForRange(element: element, rangeValue: axRange) {
                    anchorRect = bounds
                }
            }
        }

        return CapturedSelection(
            surface: surface,
            contextSentence: contextSentence,
            cursorUtf16Offset: cursorOffset,
            anchorRect: anchorRect,
            source: .accessibility
        )
    }

    private static func readBoundsForRange(element: AXUIElement, rangeValue: AXValue) -> CGRect? {
        var boundsObj: CFTypeRef?
        let status = AXUIElementCopyParameterizedAttributeValue(
            element,
            kAXBoundsForRangeParameterizedAttribute as CFString,
            rangeValue,
            &boundsObj
        )
        guard status == .success,
              let boundsVal = boundsObj,
              CFGetTypeID(boundsVal) == AXValueGetTypeID()
        else {
            return nil
        }
        var axRect = CGRect.zero
        guard AXValueGetValue(boundsVal as! AXValue, .cgRect, &axRect),
              axRect.width > 0 || axRect.height > 0
        else {
            return nil
        }

        // Primary display height is used to convert AX top-left coordinates to AppKit bottom-left.
        let primaryHeight = NSScreen.screens.first?.frame.height ?? NSScreen.main?.frame.height ?? 900
        return axRectToAppKitRect(axRect, primaryScreenHeight: primaryHeight)
    }

    private static func mouseAnchorRect() -> CGRect {
        let loc = NSEvent.mouseLocation
        return CGRect(x: loc.x, y: loc.y, width: 1, height: 1)
    }

    // MARK: - Pure Testable Helpers

    /// Trims surrounding whitespace and common punctuation from a captured selection.
    public static func sanitizeSelectedToken(_ raw: String) -> String? {
        let trimSet = CharacterSet.whitespacesAndNewlines
            .union(CharacterSet(charactersIn: ".,;:!?\"'()[]{}<>«»„“”‚‘’؟،؛—–"))
        let trimmed = raw.trimmingCharacters(in: trimSet)
        guard !trimmed.isEmpty else { return nil }
        return trimmed
    }

    /// Interprets a captured selection for the lookup pipeline.
    /// - Single word: returned unchanged.
    /// - Multi-word: the lookup surface becomes the **first word**; the
    ///   extracted surrounding sentence (which always contains the full
    ///   selection) stays the context, with its offset pointing at the
    ///   selection's start. When no surrounding sentence was available
    ///   (e.g. pasteboard fallback), the selection itself becomes the
    ///   context anchored at offset 0.
    public static func lookupTarget(from selection: CapturedSelection) -> LookupTarget {
        let words = selection.surface.split(whereSeparator: \.isWhitespace)
        guard words.count >= 2 else {
            return LookupTarget(
                surface: selection.surface,
                contextSentence: selection.contextSentence,
                cursorUtf16Offset: selection.cursorUtf16Offset,
                multiWordSelection: false
            )
        }
        let firstWord = String(words[0])
        if let context = selection.contextSentence, !context.isEmpty {
            return LookupTarget(
                surface: firstWord,
                contextSentence: context,
                cursorUtf16Offset: selection.cursorUtf16Offset,
                multiWordSelection: true
            )
        }
        return LookupTarget(
            surface: firstWord,
            contextSentence: selection.surface,
            cursorUtf16Offset: 0,
            multiWordSelection: true
        )
    }

    /// Converts an Accessibility `CGRect` (origin top-left of primary display) into AppKit
    /// global screen coordinates (origin bottom-left of primary display).
    public static func axRectToAppKitRect(_ axRect: CGRect, primaryScreenHeight: CGFloat) -> CGRect {
        let appKitY = primaryScreenHeight - axRect.origin.y - axRect.height
        return CGRect(x: axRect.origin.x, y: appKitY, width: axRect.width, height: axRect.height)
    }

    /// Extracts the surrounding sentence (±`maxRadius` UTF-16 code units, bounded by `. ! ? ؟ \n`)
    /// and computes the selection's `cursorUtf16Offset` within that extracted sentence (`SPEC.md §8.1`).
    public static func extractSentenceContext(
        from fullText: String,
        selectedRange: NSRange,
        maxRadius: Int = 120
    ) -> (sentence: String, cursorUtf16Offset: UInt32)? {
        let ns = fullText as NSString
        let totalLen = ns.length
        guard totalLen > 0,
              selectedRange.location >= 0,
              selectedRange.location <= totalLen
        else {
            return nil
        }

        let selStart = selectedRange.location
        let selEnd = min(totalLen, selectedRange.location + max(0, selectedRange.length))
        let boundaryChars: Set<unichar> = [
            0x002E, // .
            0x0021, // !
            0x003F, // ?
            0x061F, // ؟ (Arabic question mark)
            0x000A, // \n
            0x000D, // \r
        ]

        // Scan backward up to maxRadius UTF-16 code units.
        let lowerBound = max(0, selStart - maxRadius)
        var start = selStart
        while start > lowerBound {
            let ch = ns.character(at: start - 1)
            if boundaryChars.contains(ch) {
                break
            }
            start -= 1
        }

        // Trim leading whitespace after a sentence boundary while keeping offset accurate.
        while start < selStart {
            let ch = ns.character(at: start)
            if ch == 0x0020 || ch == 0x0009 {
                start += 1
            } else {
                break
            }
        }

        // Scan forward up to maxRadius UTF-16 code units (include trailing sentence terminator).
        let upperBound = min(totalLen, selEnd + maxRadius)
        var end = selEnd
        while end < upperBound {
            let ch = ns.character(at: end)
            end += 1
            if boundaryChars.contains(ch) {
                if ch == 0x000A || ch == 0x000D {
                    end -= 1
                }
                break
            }
        }

        guard end > start else { return nil }
        let slice = ns.substring(with: NSRange(location: start, length: end - start))
        let offset = UInt32(max(0, selStart - start))
        return (sentence: slice, cursorUtf16Offset: offset)
    }
}
