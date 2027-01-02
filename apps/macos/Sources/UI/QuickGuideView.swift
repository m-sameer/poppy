import SwiftUI

/// The Quick Guide window.
public struct QuickGuideView: View {
    public let hotkeyDisplay: String

    public init(hotkeyDisplay: String = "⌘⇧D") {
        self.hotkeyDisplay = hotkeyDisplay
    }

    public var body: some View {
        ScrollView {
            ReadingGuide(
                steps: [
                    "In any app, select a word or a sentence.",
                    "Press \(hotkeyDisplay).",
                    "Pin the popup to keep it open, or press Esc to close it.",
                ],
                otherReadings: "Click the one that fits, or step through them with ← and →."
            )
        }
        .background(ReadingColor.page)
        .tint(ReadingColor.link)
        .frame(width: 480, height: 540)
    }
}
