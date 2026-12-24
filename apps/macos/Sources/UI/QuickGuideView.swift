import SwiftUI

/// The Quick Guide window.
public struct QuickGuideView: View {
    public let hotkeyDisplay: String

    public init(hotkeyDisplay: String = "⌘⇧D") {
        self.hotkeyDisplay = hotkeyDisplay
    }

    public var body: some View {
        ScrollView {
            ReadingGuide(lookUp: [
                "Select a word or a sentence in any app and press \(hotkeyDisplay).",
                "Use the pin to keep the popup open. Press Esc to close it.",
                "Click the popup, then use ← and → to go through the readings, or ⌘1 to ⌘9 to pick one.",
            ])
        }
        .background(ReadingColor.page)
        .frame(width: 480, height: 540)
    }
}
